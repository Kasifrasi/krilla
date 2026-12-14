//! PDF actions, allowing you to add interactivity to the document.
//!
//! Form scripts are stored as supplied. Krilla never executes JavaScript.

mod document;
mod fields;

use pdf_writer::types::{ActionType, FormActionFlags};
use pdf_writer::{Chunk, Finish, Name, Ref, Str, TextStr};

use crate::configure::ValidationError;
use crate::error::{KrillaError, KrillaResult};
use crate::interactive::destination::Destination;
use crate::serialize::SerializeContext;
use crate::stream::FilterStreamBuilder;
use crate::surface::Location;
use crate::util::NameExt;

/// A JavaScript action for a document, field or widget event.
///
/// Only embed trusted source code. Keep user input in field values.
/// Readers may disable scripting, so supply initial values and appearances.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct JavaScriptAction {
    script: Script,
    // Preserve typed field operands for checking after the tree is complete.
    pub(crate) operands: Box<[String]>,
    pub(crate) operand_kind: OperandKind,
}

#[derive(Debug, Clone, Copy, Default, Hash, Eq, PartialEq)]
pub(crate) enum OperandKind {
    #[default]
    Any,
    Terminal,
    Choice,
    Selection {
        last: usize,
        multiple: bool,
    },
}

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
enum Script {
    Inline(String),
    Stream(Vec<u8>),
    // Expand groups when the full set of qualified names is known.
    ResetFields,
}

pub(crate) enum ScriptPayload<'a> {
    Inline(&'a str),
    Stream(Ref),
}

impl JavaScriptAction {
    /// Create a script. Up to 32,767 encoded bytes are written inline.
    /// Longer scripts use a compressed UTF-16BE stream with a byte order mark.
    pub fn new(source: impl Into<String>) -> KrillaResult<Self> {
        let source = source.into();
        // Match pdf_writer::TextStr for inline scripts.
        let ascii = source.bytes().all(|b| matches!(b, 32..=126));
        if (ascii && source.len() <= 32767) || (!ascii && source.encode_utf16().count() <= 16382) {
            return Ok(Self {
                script: Script::Inline(source),
                operands: Box::default(),
                operand_kind: OperandKind::Any,
            });
        }
        let length = 2 + 2 * source.encode_utf16().count();
        if length > i32::MAX as usize {
            return Err(KrillaError::ScriptTooLong(length));
        }
        let mut bytes = Vec::with_capacity(length);
        bytes.extend(
            std::iter::once(0xfeff)
                .chain(source.encode_utf16())
                .flat_map(u16::to_be_bytes),
        );
        Ok(Self {
            script: Script::Stream(bytes),
            operands: Box::default(),
            operand_kind: OperandKind::Any,
        })
    }

    // Catalog objects are numbered directly. Field and widget chunks use
    // temporary references that will be renumbered during assembly.
    pub(crate) fn prepare(
        &self,
        settings: &crate::SerializeSettings,
        chunk: &mut Chunk,
        allocate: impl FnOnce() -> Ref,
    ) -> ScriptPayload<'_> {
        match &self.script {
            Script::ResetFields => {
                unreachable!("resolve typed actions before encoding")
            }
            Script::Inline(text) => ScriptPayload::Inline(text),
            Script::Stream(bytes) => {
                let id = allocate();
                let data = FilterStreamBuilder::binary_text(bytes, settings);
                data.write_filters(chunk.stream(id, data.encoded_data()));
                ScriptPayload::Stream(id)
            }
        }
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        chunk: &mut Chunk,
        action: pdf_writer::writers::Action,
    ) -> KrillaResult<()> {
        self.resolve(sc)?
            .as_ref()
            .unwrap_or(self)
            .prepare(&sc.serialize_settings(), chunk, || sc.new_ref())
            .serialize(action);
        Ok(())
    }
}

impl ScriptPayload<'_> {
    pub(crate) fn serialize(self, mut action: pdf_writer::writers::Action) {
        self.write(&mut action);
    }

    fn write(self, action: &mut pdf_writer::writers::Action<'_>) {
        action.action_type(ActionType::JavaScript);
        match self {
            Self::Inline(text) => action.js_string(TextStr(text)),
            Self::Stream(id) => action.js_stream(id),
        };
    }
}

/// A type of action.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum Action {
    /// A link action.
    Link(LinkAction),
    /// A go-to action.
    Goto(Destination),
    /// A reset form action.
    ResetForm(ResetFormAction),
    /// A submit form action.
    SubmitForm(SubmitFormAction),
    /// Ask the reader to import field values from an FDF file.
    ImportData(ImportDataAction),
    /// Change the visibility of whole fields or individual widgets.
    Hide(HideAction),
    /// JavaScript supplied by the caller.
    Script(JavaScriptAction),
    /// Actions in execution order. Construct with [Self::then].
    Sequence(ActionSequence),
}

/// A flat, ordered sequence of two or more actions. See [Action::then].
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct ActionSequence(Vec<Action>);

impl From<JavaScriptAction> for Action {
    fn from(value: JavaScriptAction) -> Self {
        Self::Script(value)
    }
}

impl Action {
    /// Perform another action after this one via `/Next` (PDF 1.2+).
    ///
    /// Sequences on either side are flattened in execution order. A reader
    /// might stop early, e.g. if a preceding action closes the document.
    pub fn then(self, next: impl Into<Action>) -> Self {
        let mut actions = match self {
            Self::Sequence(sequence) => sequence.0,
            first => vec![first],
        };
        match next.into() {
            Self::Sequence(sequence) => actions.extend(sequence.0),
            last => actions.push(last),
        }
        Self::Sequence(ActionSequence(actions))
    }

    pub(crate) fn contains_script(&self) -> bool {
        match self {
            Self::Sequence(sequence) => sequence.0.iter().any(Self::contains_script),
            Self::Script(_) => true,
            _ => false,
        }
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        scripts: &mut Chunk,
        mut action: pdf_writer::writers::Action,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        // ISO 32000-1, Table 193. Write one dictionary or an ordered array
        // without nesting a linear sequence in a recursive chain.
        let Self::Sequence(sequence) = self else {
            return self.write(sc, scripts, &mut action, location);
        };
        let (first, rest) = sequence.0.split_first().unwrap();
        first.write(sc, scripts, &mut action, location)?;
        let next = action.insert(Name(b"Next"));
        if let [only] = rest {
            only.write(sc, scripts, &mut next.start(), location)?;
        } else {
            let mut array = next.array();
            for entry in rest {
                entry.write(sc, scripts, &mut array.push().start(), location)?;
            }
        }
        Ok(())
    }

    fn write(
        &self,
        sc: &mut SerializeContext,
        scripts: &mut Chunk,
        action: &mut pdf_writer::writers::Action<'_>,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        match self {
            Self::Link(link) => link.serialize(action),
            Self::Goto(dest) => {
                let dest_entry = action.action_type(ActionType::GoTo).insert(Name(b"D"));
                dest.serialize(sc, dest_entry)?;
            }
            Self::ResetForm(reset) => {
                reset.fields.validate(sc)?;
                reset.serialize(action);
                sc.register_validation_error(ValidationError::ContainsMutatingAction(location));
            }
            Self::ImportData(import) => {
                // PDF 1.7 Table 44 adds /UF to file specifications.
                let unicode =
                    sc.serialize_settings().pdf_version() >= crate::configure::PdfVersion::Pdf17;
                if !unicode && !import.path.is_ascii() {
                    return Err(KrillaError::InvalidImportData(
                        "Unicode paths require PDF 1.7",
                    ));
                }
                let mut file = action.action_type(ActionType::ImportData).file_spec();
                file.path(Str(import.path.as_bytes()));
                if unicode {
                    file.unic_file(TextStr(&import.path));
                }
                sc.register_validation_error(ValidationError::ContainsMutatingAction(location));
            }
            Self::SubmitForm(submit) => {
                submit.fields.validate(sc)?;
                submit.serialize(action, sc.serialize_settings().pdf_version())?;
            }
            Self::Hide(hide) => {
                hide.serialize(sc, action)?;
                sc.register_validation_error(ValidationError::ContainsMutatingAction(location));
            }
            Self::Script(script) => {
                script
                    .resolve(sc)?
                    .as_ref()
                    .unwrap_or(script)
                    .prepare(&sc.serialize_settings(), scripts, || sc.new_ref())
                    .write(action);
            }
            Self::Sequence(_) => unreachable!("Action::then flattens sequences"),
        }
        Ok(())
    }
}

/// A native hide or show action targeting whole fields or individual widgets.
/// Targets are resolved at document export, so forward references are allowed.
/// The action changes the Hidden flag, leaving other visibility flags intact.
/// PDF/A prohibits both hiding and showing fields with this action.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct HideAction {
    targets: Vec<HideTarget>,
    hide: bool,
}

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
enum HideTarget {
    Field(String),
    Widget { page_index: usize, name: String },
}

impl HideTarget {
    fn write(&self, sc: &SerializeContext, obj: pdf_writer::Obj<'_>) -> KrillaResult<()> {
        match self {
            Self::Field(name) => {
                sc.validate_action_fields(std::slice::from_ref(name))?;
                obj.primitive(TextStr(name));
            }
            Self::Widget { page_index, name } => {
                obj.primitive(
                    sc.named_widget_ref(crate::page::PageTarget::Visible(*page_index), name)?,
                );
            }
        }
        Ok(())
    }
}

impl HideAction {
    /// Hide all widgets of the fully qualified field if `hide` is true, or show them otherwise.
    pub fn new(field: String, hide: bool) -> Self {
        Self {
            targets: vec![HideTarget::Field(field)],
            hide,
        }
    }

    /// Hide or show one widget on a zero-based page. Supply its
    /// [annotation name](crate::annotation::WidgetAnnotation::with_annotation_name),
    /// even if the widget shares a field with other placements.
    pub fn widget(page_index: usize, name: String, hide: bool) -> Self {
        Self {
            targets: vec![HideTarget::Widget { page_index, name }],
            hide,
        }
    }

    /// Also target all widgets of a fully qualified field.
    pub fn with_field(mut self, field: String) -> Self {
        self.targets.push(HideTarget::Field(field));
        self
    }

    /// Also target one placement, identified as in [Self::widget].
    pub fn with_widget(mut self, page_index: usize, name: String) -> Self {
        self.targets.push(HideTarget::Widget { page_index, name });
        self
    }

    fn serialize(
        &self,
        sc: &SerializeContext,
        action: &mut pdf_writer::writers::Action<'_>,
    ) -> KrillaResult<()> {
        // ISO 32000-1, Table 210. Only field names are text strings.
        // Individual placements use indirect references, including in arrays.
        action.pair(Name(b"S"), Name(b"Hide"));
        let target = action.insert(Name(b"T"));
        if let [only] = self.targets.as_slice() {
            only.write(sc, target)?;
        } else {
            let mut array = target.array();
            for entry in &self.targets {
                entry.write(sc, array.push())?;
            }
        }
        action.pair(Name(b"H"), self.hide);
        Ok(())
    }
}

impl From<HideAction> for Action {
    fn from(value: HideAction) -> Self {
        Self::Hide(value)
    }
}

/// A native import-data instruction (ISO 32000-1, Table 240).
///
/// Krilla only records the file specification. It never opens the file.
/// A reader may decline the import. PDF/A prohibits this action.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct ImportDataAction {
    path: String,
}

impl ImportDataAction {
    /// Specify the FDF path in PDF notation, using `/` as the directory separator.
    /// Non-ASCII paths require PDF 1.7 or later for the Unicode file name.
    pub fn new(path: impl Into<String>) -> KrillaResult<Self> {
        let path = path.into();
        if path.is_empty() || path.contains(char::is_control) {
            return Err(KrillaError::InvalidImportData(
                "expected a nonempty file path without control characters",
            ));
        }
        Ok(Self { path })
    }
}

impl From<ImportDataAction> for Action {
    fn from(value: ImportDataAction) -> Self {
        Self::ImportData(value)
    }
}

/// A link action. Will open a link when clicked.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct LinkAction {
    uri: String,
}

impl From<LinkAction> for Action {
    fn from(value: LinkAction) -> Self {
        Action::Link(value)
    }
}

impl LinkAction {
    /// Create a new link action that will open a URI when clicked.
    ///
    /// Absolute and relative references are accepted. Supply an ASCII host
    /// and escape reserved delimiters used as data. Krilla preserves existing
    /// escapes and percent-encodes spaces, control bytes and non-ASCII UTF-8 bytes.
    pub fn new(uri: String) -> Self {
        // ISO 32000-1, Table 206 requires 7-bit ASCII. A URI action can
        // also be a relative reference, unlike a SubmitForm URL file spec.
        if uri.bytes().all(|b| b.is_ascii_graphic()) {
            return Self { uri };
        }
        let mut encoded = String::with_capacity(uri.len());
        for b in uri.bytes() {
            if b.is_ascii_graphic() {
                encoded.push(b as char);
            } else {
                push_percent_encoded(&mut encoded, b);
            }
        }
        Self { uri: encoded }
    }

    fn serialize(&self, action: &mut pdf_writer::writers::Action) {
        action
            .action_type(ActionType::Uri)
            .uri(Str(self.uri.as_bytes()));
    }
}

/// A reset form action. Will reset the given form fields when triggered.
#[derive(Debug, Clone, Default, Hash, Eq, PartialEq)]
pub struct ResetFormAction {
    /// Which fields to reset.
    pub fields: ActionFieldFilter,
}

impl ResetFormAction {
    /// Create a new reset action that targets the given fields.
    pub fn new(fields: ActionFieldFilter) -> Self {
        Self { fields }
    }
}

impl ResetFormAction {
    fn serialize(&self, action: &mut pdf_writer::writers::Action) {
        action.action_type(ActionType::ResetForm);
        let flags = self.fields.serialize(action);
        if !flags.is_empty() {
            action.form_flags(flags);
        }
    }
}

impl From<ResetFormAction> for Action {
    fn from(value: ResetFormAction) -> Self {
        Action::ResetForm(value)
    }
}

/// A submit form action. Will submit the given form fields when triggered.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct SubmitFormAction {
    /// Absolute URL for the reader. Supply an ASCII host and escape reserved
    /// delimiters within data. Export preserves existing percent escapes and
    /// encodes spaces and non-ASCII path and query text as UTF-8 bytes.
    /// Fragments and bracketed IP literals in submission URLs require PDF
    /// 2.0. Use %23 for a literal number sign in data in any PDF version.
    pub url: String,
    /// Which fields to submit.
    pub fields: ActionFieldFilter,
    /// The format to submit the form in.
    pub format: SubmissionFormat,
}

impl SubmitFormAction {
    /// Create a new submit action with the given URL.
    pub fn new(url: String) -> Self {
        Self {
            url,
            fields: ActionFieldFilter::default(),
            format: SubmissionFormat::default(),
        }
    }

    /// Set the fields to submit.
    pub fn with_fields(mut self, fields: ActionFieldFilter) -> Self {
        self.fields = fields;
        self
    }

    /// Set the format to submit in.
    pub fn with_format(mut self, format: SubmissionFormat) -> Self {
        self.format = format;
        self
    }
}

impl SubmitFormAction {
    fn serialize(
        &self,
        action: &mut pdf_writer::writers::Action,
        version: crate::configure::PdfVersion,
    ) -> KrillaResult<()> {
        use crate::configure::PdfVersion;
        use KrillaError::InvalidSubmitForm;

        let mut url = encode_url(&self.url).map_err(InvalidSubmitForm)?;
        if version < PdfVersion::Pdf20 {
            // ISO 32000-1, 7.11.5 uses RFC 1738. Escaping a fragment
            // separator or IP delimiters as data would change the target.
            // encode_url already escaped any brackets outside the authority.
            if url.contains(['#', '[', ']']) {
                return Err(InvalidSubmitForm(
                    "fragments and IP literals in submission URLs require PDF 2.0",
                ));
            }
            if url.contains('~') {
                url = url.replace('~', "%7E");
            }
        }
        let (mut flags, options) = self.format.flags();
        if flags.contains(FormActionFlags::EMBED_FORM) && version < PdfVersion::Pdf15 {
            return Err(InvalidSubmitForm("EmbedForm requires PDF 1.5"));
        }
        action.action_type(ActionType::SubmitForm);
        action
            .file_spec()
            .file_system("URL".to_pdf_name())
            .path(Str(url.as_bytes()))
            .finish();
        flags |= self.fields.serialize(action);
        flags.set(
            FormActionFlags::INCLUDE_NO_VALUE_FIELDS,
            options.include_empty,
        );
        flags.set(FormActionFlags::CANONICAL_FORMAT, options.canonical_dates);
        if let Some(charset) = options.charset {
            // ISO 32000-2, Table 239 as corrected.
            if version < PdfVersion::Pdf20 {
                return Err(InvalidSubmitForm("CharSet requires PDF 2.0"));
            }
            action.pair(Name(b"CharSet"), Str(charset.name()));
        }
        if !flags.is_empty() {
            action.form_flags(flags);
        }
        Ok(())
    }
}

// Encode generic ASCII URLs following RFC 3986. Preserve URI separators
// and existing escapes so that e.g. %2F does not turn into a path separator.
pub(crate) fn encode_url(url: &str) -> Result<String, &'static str> {
    let (scheme, rest) = url.split_once(':').ok_or("expected an absolute URL")?;
    if rest.is_empty()
        || !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
        || url.chars().any(char::is_control)
    {
        return Err("invalid URL scheme, body or control character");
    }
    let http = scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
    let mut path_start = scheme.len() + 1;
    if let Some(tail) = rest.strip_prefix("//") {
        let authority = tail.split(['/', '?', '#']).next().unwrap();
        if !valid_authority(authority, http) {
            return Err("invalid URL authority");
        }
        path_start += 2 + authority.len();
    } else if http {
        return Err("missing HTTP authority");
    }
    if rest.matches('#').count() > 1 {
        return Err("multiple URL fragment delimiters");
    }
    let mut encoded = String::with_capacity(url.len());
    for (i, c) in url.bytes().enumerate() {
        if c == b'%'
            && !url
                .as_bytes()
                .get(i + 1..i + 3)
                .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
        {
            return Err("invalid percent escape");
        }
        // Brackets delimit an IP literal only in the authority.
        if i < path_start || url_char(c) || b":/?#@%".contains(&c) {
            encoded.push(c as char);
        } else {
            push_percent_encoded(&mut encoded, c);
        }
    }
    Ok(encoded)
}

fn push_percent_encoded(encoded: &mut String, byte: u8) {
    const HEX: &[u8] = b"0123456789ABCDEF";
    encoded.push('%');
    encoded.push(HEX[(byte >> 4) as usize] as char);
    encoded.push(HEX[(byte & 15) as usize] as char);
}

// RFC 3986 §§2.2–2.3, unreserved characters and sub-delimiters.
fn url_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=".contains(&c)
}

// RFC 3986 §3.2. Percent escapes are checked once by encode_url for the
// entire URI. International domain names must already be ASCII encoded.
fn valid_authority(authority: &str, http: bool) -> bool {
    let host_port = match authority.split_once('@') {
        Some((user, rest))
            if user
                .bytes()
                .all(|c| url_char(c) || matches!(c, b'%' | b':')) =>
        {
            rest
        }
        Some(_) => return false,
        None => authority,
    };
    let (host, suffix) = if let Some(literal) = host_port.strip_prefix('[') {
        let Some((ip, suffix)) = literal.split_once(']') else {
            return false;
        };
        let future = ip
            .strip_prefix(['v', 'V'])
            .and_then(|s| s.split_once('.'))
            .is_some_and(|(version, address)| {
                !version.is_empty()
                    && version.bytes().all(|c| c.is_ascii_hexdigit())
                    && !address.is_empty()
                    && address.bytes().all(|c| url_char(c) || c == b':')
            });
        if !future && ip.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        (ip, suffix)
    } else {
        let host = host_port.split(':').next().unwrap();
        if !host.bytes().all(|c| url_char(c) || c == b'%') {
            return false;
        }
        (host, &host_port[host.len()..])
    };
    (!http || !host.is_empty())
        && (suffix.is_empty()
            || suffix
                .strip_prefix(':')
                .is_some_and(|port| port.bytes().all(|c| c.is_ascii_digit())))
}

impl From<SubmitFormAction> for Action {
    fn from(value: SubmitFormAction) -> Self {
        Action::SubmitForm(value)
    }
}

/// Define the fields targeted by a reset or submit action.
///
/// Each name must identify a field or group in the final field tree. Groups
/// include their descendants. Unknown names cause [`KrillaError::UnknownActionField`]
/// when finishing the document. [`SubmissionFormat::Pdf`] sends the entire PDF
/// regardless of this filter.
#[derive(Debug, Clone, Default, Hash, Eq, PartialEq)]
pub enum ActionFieldFilter {
    /// Omit the `/Fields` entry to target all eligible fields. For FDF submission,
    /// omitting this entry also excludes pushbuttons.
    #[default]
    All,
    /// Target only the fields with the given fully qualified names.
    /// An empty list selects no fields.
    Include(Vec<String>),
    /// Target all fields in the document except the ones with the given fully qualified names.
    /// Even an empty list writes `/Fields []`, so the FDF rule for an omitted
    /// list does not apply.
    Exclude(Vec<String>),
}

impl ActionFieldFilter {
    fn validate(&self, sc: &SerializeContext) -> KrillaResult<()> {
        if let Self::Include(names) | Self::Exclude(names) = self {
            sc.validate_action_fields(names)?;
        }
        Ok(())
    }

    fn serialize(&self, action: &mut pdf_writer::writers::Action) -> FormActionFlags {
        match self {
            Self::All => FormActionFlags::empty(),
            Self::Include(items) => {
                action
                    .fields()
                    .items(items.iter().map(|name| TextStr(name)))
                    .finish();
                FormActionFlags::empty()
            }
            Self::Exclude(items) => {
                action
                    .fields()
                    .items(items.iter().map(|name| TextStr(name)))
                    .finish();
                FormActionFlags::INCLUDE_EXCLUDE
            }
        }
    }
}

/// The format to submit the form in.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum SubmissionFormat {
    /// application/x-www-form-urlencoded as a body if method is POST or as a query string in the URL if GET.
    ///
    /// Compatibility: Of the tested PDF Readers, only Adobe Acrobat and Foxit Reader support this
    /// format. No readers properly support the GET HTTP method.
    UrlEncoded(HttpMethod),
    /// URL-encoded fields with optional mouse coordinates.
    UrlEncodedWith {
        /// HTTP method.
        method: HttpMethod,
        /// Request the click position relative to the widget.
        submit_coordinates: bool,
        /// Options for the submitted fields.
        options: SubmissionOptions,
    },
    /// application/fdf
    ///
    /// Compatibility: All readers that support submission can submit in this format. Only Acrobat
    /// Reader, Pdfium, and Foxit reader support submission. Pdfium does not set a `Content-Type` header.
    /// Foxit Reader incorrectly sets a `Content-Type: application/x-www-form-urlencoded` header.
    #[default]
    Fdf,
    /// FDF with explicit choices for annotations, revisions and the original form.
    FdfWith(FdfOptions),
    /// application/xfdf
    ///
    /// Compatibility: Of the tested PDF Readers, only Adobe Acrobat and Foxit Reader support this
    /// format.
    Xfdf,
    /// XFDF with field options.
    XfdfWith(SubmissionOptions),
    /// application/pdf
    ///
    /// Compatibility: Of the tested PDF Readers, only Adobe Acrobat and Foxit Reader support this
    /// format. Foxit Reader incorrectly sets a `Content-Type: application/x-www-form-urlencoded`
    /// header.
    Pdf,
}

/// Instructions for readers submitting field values. Krilla never sends data.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub struct SubmissionOptions {
    /// Include fields without values.
    pub include_empty: bool,
    /// Request standard PDF date strings for date fields.
    pub canonical_dates: bool,
    /// Character set for the submitted data (PDF 2.0).
    pub charset: Option<SubmissionCharset>,
}

/// Character sets for a submit-form action, ISO 32000-2 Table 239.
#[derive(Debug, Copy, Clone, Hash, Eq, PartialEq)]
pub enum SubmissionCharset {
    /// Unicode UTF-8.
    Utf8,
    /// Unicode UTF-16.
    Utf16,
    /// Japanese Shift-JIS.
    ShiftJis,
    /// Traditional Chinese Big Five.
    BigFive,
    /// Simplified Chinese GBK.
    Gbk,
    /// Korean Unified Hangul Code.
    Uhc,
}

impl SubmissionCharset {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Utf8 => b"utf-8",
            Self::Utf16 => b"utf-16",
            Self::ShiftJis => b"Shift-JIS",
            Self::BigFive => b"BigFive",
            Self::Gbk => b"GBK",
            Self::Uhc => b"UHC",
        }
    }
}

/// Instructions for the reader creating an FDF submission. By default it
/// omits the original file reference, annotations and revision history.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub struct FdfOptions {
    /// Options for the submitted fields.
    pub fields: SubmissionOptions,
    /// Include incremental updates to the PDF.
    pub include_append_saves: bool,
    /// Which markup annotations to include.
    pub annotations: FdfAnnotations,
    /// Whether to identify or embed the original form.
    pub form: FdfForm,
}

/// Markup annotations to include in FDF data.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum FdfAnnotations {
    /// Omit annotations.
    #[default]
    None,
    /// Include all markup annotations.
    All,
    /// Include only the current user's markup annotations.
    CurrentUser,
}

/// Representation of the original form in the FDF file's `/F` entry.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum FdfForm {
    /// Omit the file reference.
    #[default]
    Omit,
    /// Retain the file reference.
    Reference,
    /// Embed the original PDF (PDF 1.5+).
    Embed,
}

impl SubmissionFormat {
    // ISO 32000-1 Table 237. Keep format-specific flags on their own variants.
    fn flags(self) -> (FormActionFlags, SubmissionOptions) {
        use FormActionFlags as Flags;
        let mut flags = Flags::empty();
        let mut options = SubmissionOptions::default();
        match self {
            Self::UrlEncoded(method) | Self::UrlEncodedWith { method, .. } => {
                flags |= Flags::EXPORT_FORMAT;
                flags.set(Flags::GET_METHOD, method == HttpMethod::Get);
                if let Self::UrlEncodedWith {
                    submit_coordinates,
                    options: fields,
                    ..
                } = self
                {
                    flags.set(Flags::SUBMIT_COORDINATES, submit_coordinates);
                    options = fields;
                }
            }
            Self::Fdf => flags |= Flags::EXCLUDE_F_KEY,
            Self::FdfWith(fdf) => {
                options = fdf.fields;
                flags.set(Flags::INCLUDE_APPEND_SAVES, fdf.include_append_saves);
                flags.set(
                    Flags::INCLUDE_ANNOTATIONS,
                    fdf.annotations != FdfAnnotations::None,
                );
                flags.set(
                    Flags::EXCLUDE_NON_USER_ANNOTS,
                    fdf.annotations == FdfAnnotations::CurrentUser,
                );
                flags.set(Flags::EXCLUDE_F_KEY, fdf.form == FdfForm::Omit);
                flags.set(Flags::EMBED_FORM, fdf.form == FdfForm::Embed);
            }
            Self::Xfdf => flags |= Flags::XFDF,
            Self::XfdfWith(fields) => {
                options = fields;
                flags |= Flags::XFDF;
            }
            Self::Pdf => flags |= Flags::SUBMIT_PDF,
        }
        (flags, options)
    }
}

/// The HTTP method to send the request in.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum HttpMethod {
    /// GET
    Get,
    /// POST
    #[default]
    Post,
}
