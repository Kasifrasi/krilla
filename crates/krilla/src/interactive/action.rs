//! PDF actions, allowing you to add interactivity to the document.
//!
//! Form scripts are stored as supplied. Krilla never executes JavaScript.

mod document;
mod fields;

use crate::stream::FilterStreamBuilder;
use pdf_writer::types::{ActionType, FormActionFlags};
use pdf_writer::{Chunk, Finish, Name, Ref, Str, TextStr};

use crate::configure::ValidationError;
use crate::error::{KrillaError, KrillaResult};
use crate::interactive::destination::Destination;
use crate::serialize::SerializeContext;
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
    /// Change the visibility of named fields' widgets.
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
            Self::SubmitForm(submit) => {
                submit.fields.validate(sc)?;
                submit.serialize(action);
            }
            Self::Hide(hide) => {
                sc.validate_action_fields(&hide.fields)?;
                hide.serialize(action);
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

/// A native hide or show action affecting every widget of each named field.
/// The field names must be fully qualified and are checked at document export.
/// The action changes the Hidden flag, leaving other visibility flags intact.
/// PDF/A prohibits both hiding and showing fields with this action.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct HideAction {
    fields: Vec<String>,
    hide: bool,
}

impl HideAction {
    /// Hide a field if `hide` is true, or show it otherwise.
    pub fn new(field: String, hide: bool) -> Self {
        Self {
            fields: vec![field],
            hide,
        }
    }

    /// Target another field with the same action.
    pub fn with_field(mut self, field: String) -> Self {
        self.fields.push(field);
        self
    }

    fn serialize(&self, action: &mut pdf_writer::writers::Action<'_>) {
        // ISO 32000-1, Table 210. pdf-writer has no Hide action type.
        action.pair(Name(b"S"), Name(b"Hide"));
        if let [only] = self.fields.as_slice() {
            action.pair(Name(b"T"), TextStr(only));
        } else {
            action
                .insert(Name(b"T"))
                .array()
                .items(self.fields.iter().map(|name| TextStr(name)));
        }
        action.pair(Name(b"H"), self.hide);
    }
}

impl From<HideAction> for Action {
    fn from(value: HideAction) -> Self {
        Self::Hide(value)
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
    pub fn new(uri: String) -> Self {
        Self { uri }
    }
}

impl LinkAction {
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
    /// The URL to submit the form to.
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
    fn serialize(&self, action: &mut pdf_writer::writers::Action) {
        action.action_type(ActionType::SubmitForm);
        action
            .file_spec()
            .file_system("URL".to_pdf_name())
            .path(Str(self.url.as_bytes()))
            .finish();
        let mut flags = self.fields.serialize(action);
        flags |= self.format.serialize();
        if self.format == SubmissionFormat::Fdf {
            flags |= FormActionFlags::EXCLUDE_F_KEY;
        }
        if !flags.is_empty() {
            action.form_flags(flags);
        }
    }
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
    /// Target all fields in the document. Convenience variant for an empty [`ActionFieldFilter::Exclude`] variant.
    #[default]
    All,
    /// Target only the fields with the given fully qualified names.
    /// An empty list selects no fields.
    Include(Vec<String>),
    /// Target all fields in the document except the ones with the given fully qualified names.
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
    /// application/fdf
    ///
    /// Compatibility: All readers that support submission can submit in this format. Only Acrobat
    /// Reader, Pdfium, and Foxit reader support submission. Pdfium does not set a `Content-Type` header.
    /// Foxit Reader incorrectly sets a `Content-Type: application/x-www-form-urlencoded` header.
    #[default]
    Fdf,
    /// application/xfdf
    ///
    /// Compatibility: Of the tested PDF Readers, only Adobe Acrobat and Foxit Reader support this
    /// format.
    Xfdf,
    /// application/pdf
    ///
    /// Compatibility: Of the tested PDF Readers, only Adobe Acrobat and Foxit Reader support this
    /// format. Foxit Reader incorrectly sets a `Content-Type: application/x-www-form-urlencoded`
    /// header.
    Pdf,
}

impl SubmissionFormat {
    fn serialize(self) -> FormActionFlags {
        match self {
            Self::UrlEncoded(http_method) => match http_method {
                HttpMethod::Get => FormActionFlags::EXPORT_FORMAT | FormActionFlags::GET_METHOD,
                HttpMethod::Post => FormActionFlags::EXPORT_FORMAT,
            },
            Self::Fdf => FormActionFlags::empty(),
            Self::Xfdf => FormActionFlags::XFDF,
            Self::Pdf => FormActionFlags::SUBMIT_PDF,
        }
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
