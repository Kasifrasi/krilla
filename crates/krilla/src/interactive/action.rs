//! PDF actions, allowing you to add interactivity to the document.
//!
//! Form scripts are stored as supplied. Krilla never executes JavaScript.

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
    // Preserve typed calculation operands for checking after the tree is complete.
    pub(crate) operands: Box<[String]>,
}

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
enum Script {
    Inline(String),
    Stream(Vec<u8>),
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
            Script::Inline(text) => ScriptPayload::Inline(text),
            Script::Stream(bytes) => {
                let id = allocate();
                let data = FilterStreamBuilder::new_from_binary_data(bytes).finish(settings);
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
    ) {
        self.prepare(&sc.serialize_settings(), chunk, || sc.new_ref())
            .serialize(action);
    }
}

impl ScriptPayload<'_> {
    pub(crate) fn serialize(self, mut action: pdf_writer::writers::Action) {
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
}

impl Action {
    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        mut action: pdf_writer::writers::Action,
        location: Option<Location>,
    ) -> KrillaResult<()> {
        match self {
            Action::Link(link) => {
                link.serialize(action);

                Ok(())
            }
            Action::Goto(dest) => {
                let dest_entry = action.action_type(ActionType::GoTo).insert(Name(b"D"));
                dest.serialize(sc, dest_entry)
            }
            Action::ResetForm(reset_form) => {
                reset_form.fields.validate(sc)?;
                reset_form.serialize(action);

                sc.register_validation_error(ValidationError::ContainsMutatingAction(location));

                Ok(())
            }
            Action::SubmitForm(submit_form) => {
                submit_form.fields.validate(sc)?;
                submit_form.serialize(action);

                Ok(())
            }
        }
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
    fn serialize(&self, mut action: pdf_writer::writers::Action) {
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
    fn serialize(&self, mut action: pdf_writer::writers::Action) {
        action.action_type(ActionType::ResetForm);
        let flags = self.fields.serialize(&mut action);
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
    fn serialize(&self, mut action: pdf_writer::writers::Action) {
        action.action_type(ActionType::SubmitForm);
        action
            .file_spec()
            .file_system("URL".to_pdf_name())
            .path(Str(self.url.as_bytes()))
            .finish();
        let mut flags = self.fields.serialize(&mut action);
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
