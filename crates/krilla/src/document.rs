//! Creating new PDF documents.
//!
//! When using krilla, the starting point is always the creation of a [`Document`]. A document
//! represents _one_ PDF document, to which you can add pages or configure them in any
//! other way you want.
//!
//! Unfortunately, creating PDFs always requires some kind of global state to keep track
//! of different aspects in the creation process, meaning that it is not possible to
//! generate multiple pages at the same time. Instead, you need to add pages separately
//! by calling the [`Document::start_page`] method, which returns a new [`Page`] object that mutably
//! borrows the global state from the document. Once the page is dropped, the global
//! state is passed back to the original document, which you can then use to add even
//! more pages.
//!
//! [`Page`]: Page

mod extensions;

use crate::action::JavaScriptAction;
use crate::chunk_container::ChunkContainer;
use crate::configure::{PdfVersion, ValidationReport};
use crate::destination::NamedDestination;
use crate::error::KrillaResult;
use crate::form::FieldTree;
use crate::interchange::embed::EmbeddedFile;
use crate::interchange::metadata::Metadata;
use crate::interchange::outline::Outline;
use crate::interchange::tagging::TagTree;
use crate::page::{Page, PageSettings, PageTarget};
#[cfg(feature = "pdf")]
use crate::pdf::PdfDocument;
use crate::serialize::{SerializeContext, SerializeSettings};
use crate::surface::Location;

pub use extensions::RequirementExtension;

/// A document-level additional action (PDF 1.4, ISO 32000-1, Table 197).
///
/// Use [`Document::set_open_action`] for the separate catalog opening action.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DocumentEvent {
    /// Before closing the document.
    BeforeClose,
    /// Before saving the document.
    BeforeSave,
    /// After saving the document.
    AfterSave,
    /// Before printing the document.
    BeforePrint,
    /// After printing the document.
    AfterPrint,
}

/// Reader capabilities that can be declared with [`Document::set_requirement`].
/// See ISO 32000-1, section 12.10 and ISO 32000-2, section 12.11.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DocumentRequirement {
    /// The document relies on JavaScript execution (PDF 1.7+).
    EnableJavaScripts,
    /// The document relies on interactive form support (PDF 2.0).
    AcroFormInteract,
}

/// Optional entries for a PDF 2.0 requirement (ISO 32000-2, Table 273).
/// The default omits all entries and is also valid for PDF 1.7.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequirementOptions {
    /// PDF version for this capability (`/V`, name form). This does not
    /// change the version of the output file. For the dictionary form, call
    /// [`Document::set_requirement_extensions`] after setting these options.
    pub version: Option<PdfVersion>,
    /// Penalty when this capability is unavailable, from 0 to 100 (default 100).
    pub penalty: Option<u8>,
    /// Fallback handlers in declaration order. An empty list omits `/RH`.
    pub handlers: Vec<RequirementHandler>,
}

/// A PDF 2.0 requirement handler (ISO 32000-2, Table 276).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequirementHandler {
    /// Allow a reader to ignore an unrecognized requirement.
    NoOp,
    /// Name of a script registered with [`Document::register_document_javascript`].
    /// A reader that can verify the requirement itself can suppress this
    /// script. It cannot be relied on to detect disabled JavaScript.
    JavaScript(String),
}

// Use identical bytes in name trees and in references to their entries.
pub(crate) fn name_tree_key(name: &str) -> Option<Vec<u8>> {
    if name.is_empty() {
        return None;
    }
    // PDF text strings outside printable ASCII need a UTF-16BE BOM.
    let key = if name.bytes().all(|b| matches!(b, 32..=126)) {
        name.as_bytes().to_vec()
    } else {
        std::iter::once(0xfeff)
            .chain(name.encode_utf16())
            .flat_map(u16::to_be_bytes)
            .collect()
    };
    (key.len() <= 32767).then_some(key)
}

/// A PDF document.
pub struct Document {
    pub(crate) serializer_context: SerializeContext,
    pub(crate) chunk_container: ChunkContainer,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// Create a new document with default serialize settings.
    pub fn new() -> Self {
        let serializer_context = SerializeContext::new(SerializeSettings::default());
        let chunk_container = ChunkContainer::new(&serializer_context);

        Self {
            serializer_context,
            chunk_container,
        }
    }

    /// Create a new document with custom serialize settings.
    pub fn new_with(serialize_settings: SerializeSettings) -> Self {
        let serializer_context = SerializeContext::new(serialize_settings);
        let chunk_container = ChunkContainer::new(&serializer_context);

        Self {
            serializer_context,
            chunk_container,
        }
    }

    /// Start a new page with default settings.
    pub fn start_page(&mut self) -> Page<'_> {
        let page_index = self.serializer_context.page_infos().iter().len();
        Page::new(
            &mut self.serializer_context,
            &mut self.chunk_container,
            PageTarget::Visible(page_index),
            PageSettings::default(),
        )
    }

    /// Start a new page with specific page settings.
    pub fn start_page_with(&mut self, page_settings: PageSettings) -> Page<'_> {
        let page_index = self.serializer_context.page_infos().iter().len();
        Page::new(
            &mut self.serializer_context,
            &mut self.chunk_container,
            PageTarget::Visible(page_index),
            page_settings,
        )
    }

    /// Name a visible page for use by interactive forms (ISO 32000-1, 12.7.6).
    ///
    /// The zero-based index must refer to an already finished page. Returns
    /// `None` for an invalid index or an empty, oversized or already registered
    /// page or template name. Named destinations have a separate namespace.
    #[must_use]
    pub fn register_named_page(&mut self, name: &str, page_index: usize) -> Option<()> {
        let key = self.available_page_name(name)?;
        let page = self.serializer_context.page_infos().get(page_index)?;
        self.chunk_container.named_pages.insert(key, page.ref_());
        Some(())
    }

    /// Draw an invisible page template for use by interactive forms.
    ///
    /// The surface uses ordinary page coordinates. This creates static artwork
    /// without widgets, page actions or structure tags. The template occupies
    /// no page index. Instantiating it is left to the reader.
    /// See [Self::register_interactive_page_template] for widgets and page events.
    ///
    /// Returns `None` without invoking `draw` for an empty, oversized or
    /// already registered page or template name.
    #[must_use]
    pub fn register_page_template(
        &mut self,
        name: &str,
        size: crate::geom::Size,
        draw: impl FnOnce(&mut crate::surface::Surface<'_>),
    ) -> Option<()> {
        self.register_interactive_page_template(name, size, |page| draw(&mut page.surface()))
    }

    /// Register a hidden form page with artwork, widgets and optional page actions.
    ///
    /// Add the widgets' fields to the document field tree exactly as for visible
    /// pages. A field may have placements on both kinds of page. Templates do
    /// not occupy a page index or participate in the visible structure tree.
    /// A reader instantiates the template and handles any field renaming.
    ///
    /// Returns `None` without invoking `build` for invalid or duplicate names.
    #[must_use]
    pub fn register_interactive_page_template(
        &mut self,
        name: &str,
        size: crate::geom::Size,
        build: impl FnOnce(&mut Page<'_>),
    ) -> Option<()> {
        let key = self.available_page_name(name)?;
        let settings = PageSettings::from_wh(size.width(), size.height())?;
        let id = self.serializer_context.new_ref();
        let mut page = Page::new(
            &mut self.serializer_context,
            &mut self.chunk_container,
            PageTarget::Template(id),
            settings,
        );
        build(&mut page);
        page.finish();
        self.chunk_container.page_templates.insert(key, id);
        Some(())
    }

    /// Embed the pages (0-indexed) from the given
    /// PDF document.
    #[cfg(feature = "pdf")]
    pub fn embed_pdf_pages(&mut self, pdf: &PdfDocument, page_indices: &[usize]) {
        self.serializer_context.embed_pdf_pages(pdf, page_indices);
    }

    /// Set the location that should be assumed for subsequent operations.
    pub fn set_location(&mut self, location: Location) {
        self.serializer_context.set_location(location);
    }

    /// Reset the location that should be assumed for subsequent operations.
    pub fn reset_location(&mut self) {
        self.serializer_context.reset_location();
    }

    /// Set the outline of the document.
    pub fn set_outline(&mut self, outline: Outline) {
        self.serializer_context.set_outline(outline);
    }

    /// Set the metadata of the document.
    pub fn set_metadata(&mut self, metadata: Metadata) {
        self.chunk_container.metadata = Some(metadata);
    }

    /// Choose the default representation of fields with a single widget.
    /// Defaults to [crate::form::WidgetLayout::MergeSingle]. Individual fields
    /// can override this with [crate::form::FormField::with_widget_layout].
    pub fn set_widget_layout(&mut self, layout: crate::form::WidgetLayout) {
        self.serializer_context.global_objects.forms.widget_layout = layout;
    }

    /// Set the fallback fonts used to draw automatic form appearances.
    ///
    /// The primary drawing font is tried first. If it lacks a character,
    /// Krilla tries the supplied fonts in order for the entire grapheme.
    /// Fallback is disabled by default. Supply fonts suitable for embedding.
    /// Restricted and bitmap-only fallback fonts are skipped.
    ///
    /// Only the initial drawing uses this list. The editing font in the
    /// field's default appearance stays unchanged. Readers may choose their
    /// own fonts when updating the field, and [strict appearance checks](Self::set_strict_form_appearances)
    /// still require an embedded editing font to cover the stored values.
    #[cfg(feature = "simple-text")]
    pub fn set_form_fallback_fonts(&mut self, fonts: Vec<crate::text::Font>) {
        self.serializer_context.global_objects.forms.fallback_fonts = fonts;
    }

    /// Reject overflow in automatically drawn form text at export.
    ///
    /// By default, text is clipped and the entire field value is retained.
    /// Enable this check to catch line and glyph bounds outside a widget's
    /// content area, including overlong comb cells and multiline text that
    /// cannot fit at the minimum automatic size. Each placement is checked
    /// separately. Fixed font sizes are never reduced to make a field pass.
    ///
    /// List boxes may scroll, so only rows in the viewport are checked.
    /// Visible glyphs without verifiable outline metrics (including color
    /// artwork) and intersecting ink boxes on different lines are rejected.
    /// This can conservatively reject outlines whose boxes intersect even
    /// when their painted shapes do not. Overlap within one shaped line is
    /// allowed for joining and combining marks. Future edits and custom
    /// streams are outside this check. See [Self::set_strict_form_values].
    #[cfg(feature = "simple-text")]
    pub fn set_strict_form_text_fit(&mut self, strict: bool) {
        self.serializer_context.global_objects.forms.strict_text_fit = strict;
    }

    /// Require normal widget appearances to agree with the final field value.
    ///
    /// Enable before drawing custom widgets. The default is off. At export
    /// Krilla checks each placement after inheritance and option sorting.
    /// Text display overrides must equal the resolved text. Combo boxes use
    /// the option label or the custom input. Use automatically drawn widgets
    /// for list boxes, comb fields, checkboxes and radio buttons.
    /// This check rejects rich text widgets because it cannot verify their styles.
    ///
    /// A custom text or combo appearance may draw a background first. Use
    /// [StreamBuilder::surface_with_bbox](crate::stream::StreamBuilder::surface_with_bbox)
    /// and finish with one [variable section](crate::surface::Surface::start_variable_text)
    /// containing one untransformed, opaque, filled
    /// [draw_text](crate::surface::Surface::draw_text) call (or no text for
    /// an empty value). Krilla checks its source text and glyph bounds.
    /// Unverifiable drawings and text painted over later are rejected.
    ///
    /// This checks the initial value and its drawing commands. It cannot
    /// interpret pictures, verify contrast or predict changes by a viewer.
    /// Pushbuttons and unsigned signatures have no displayed field value.
    /// For automatic layout also enable [Self::set_strict_form_text_fit].
    #[cfg(feature = "simple-text")]
    pub fn set_strict_form_values(&mut self, strict: bool) {
        self.serializer_context.global_objects.forms.strict_values = strict;
    }

    /// Enable additional checks for interactive form appearances at export.
    ///
    /// By default these are disabled. The checks reject missing glyphs in
    /// automatically drawn text, missing character mappings in an embedded
    /// editing font (values, defaults and option labels), and normal
    /// appearances of variable fields that draw text without any completed
    /// [variable text section](crate::surface::Surface::start_variable_text).
    /// Graphics-only backgrounds are allowed. Use an empty section if all
    /// existing text is static and a reader should append the field value.
    ///
    /// This is a conservative authoring check. A reader may substitute a
    /// font or shape a sequence without individual character mappings.
    /// Standard viewer fonts, future input and nested artwork are not checked.
    pub fn set_strict_form_appearances(&mut self, strict: bool) {
        self.serializer_context
            .global_objects
            .forms
            .strict_appearances = strict;
    }

    /// Declare or remove a reader capability in the catalog's `/Requirements`.
    ///
    /// Declarations are opt-in. They neither enable scripting nor change
    /// form behavior. No supported PDF/A profile permits these declarations.
    pub fn set_requirement(&mut self, requirement: DocumentRequirement, required: bool) {
        if required {
            self.chunk_container
                .requirements
                .entry(requirement)
                .or_default();
        } else {
            self.chunk_container.requirements.remove(&requirement);
        }
    }

    /// Declare a capability and replace its options, clearing any previous
    /// [extension requirements](Self::set_requirement_extensions). Calling
    /// [`Self::set_requirement`] with `true` preserves these options.
    ///
    /// At export, non-default options require PDF 2.0, penalties must be
    /// at most 100, and each referenced script must have been registered.
    pub fn set_requirement_options(
        &mut self,
        requirement: DocumentRequirement,
        options: RequirementOptions,
    ) {
        self.chunk_container
            .requirements
            .insert(requirement, (options, Vec::new()));
    }

    /// Set the interactive form's field tree of the document.
    pub fn set_field_tree(&mut self, root: FieldTree) {
        self.serializer_context.set_field_tree(root);
    }

    /// Set the calculation order using case-sensitive, fully qualified field names.
    ///
    /// Include each text field, combo box or list box with a calculation
    /// action exactly once, e.g. `vec!["costs.subtotal".into(), "total".into()]`.
    /// The order is checked at export. Krilla does not infer dependencies
    /// or evaluate scripts.
    pub fn set_calculation_order(&mut self, names: Vec<String>) {
        self.serializer_context.set_calculation_order(names);
    }

    /// Set the tag tree of the document.
    pub fn set_tag_tree(&mut self, tag_tree: TagTree) {
        self.serializer_context.set_tag_tree(tag_tree);
    }

    /// Embed a new file in the PDF document.
    ///
    /// Returns `None` if the file couldn't be embedded because a file
    /// with the same name has already been embedded.
    pub fn embed_file(&mut self, file: EmbeddedFile) -> Option<()> {
        self.serializer_context
            .embed_file(&mut self.chunk_container, file)
    }

    /// Register trusted document-level JavaScript, for example shared form functions.
    ///
    /// Readers that support scripting can initialize these scripts when opening
    /// the document. Names are sorted by encoded bytes. Use numbered ASCII
    /// prefixes for dependencies. Provide initial appearances independently.
    ///
    /// Returns `None` for empty, oversized or duplicate names without replacing
    /// an existing script. PDF/A-1 through PDF/A-3 prohibit JavaScript.
    #[must_use]
    pub fn register_document_javascript(
        &mut self,
        name: &str,
        action: JavaScriptAction,
    ) -> Option<()> {
        use std::collections::btree_map::Entry;
        let key = name_tree_key(name)?;
        match self.chunk_container.document_scripts.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(action);
                Some(())
            }
            Entry::Occupied(_) => None,
        }
    }

    /// Set or clear the JavaScript opening action on the document catalog.
    ///
    /// Readers may require user consent or disable scripting. Do not rely on
    /// this action to establish initial field values. PDF/A-1 through PDF/A-3
    /// prohibit JavaScript.
    pub fn set_open_action(&mut self, action: Option<JavaScriptAction>) {
        self.chunk_container.open_action = action;
    }

    /// Set, replace or clear the JavaScript action for a document event.
    ///
    /// The reader decides whether to execute scripts. No supported PDF/A
    /// profile permits these triggers in the catalog's `/AA` dictionary.
    pub fn set_event_action(&mut self, event: DocumentEvent, action: Option<JavaScriptAction>) {
        if let Some(action) = action {
            self.chunk_container.document_actions.insert(event, action);
        } else {
            self.chunk_container.document_actions.remove(&event);
        }
    }

    /// Manually register a global named destination.
    ///
    /// Named destinations used in link annotations are automatically registered, so you don't need
    /// to call this function for them.
    ///
    /// Returns `None` if a named destination with the same name and a different destination has
    /// already been registered, and therefore could not be registered again.
    #[must_use]
    pub fn register_named_destination(&mut self, dest: NamedDestination) -> Option<()> {
        self.serializer_context
            .register_named_destination(dest)
            .map(|_| ())
    }

    /// Attempt to export the document to a PDF file.
    pub fn finish(self) -> KrillaResult<Vec<u8>> {
        self.finish_inner(false).map(|(pdf, _)| pdf)
    }

    /// Attempt to export the document to a PDF file, even if it violates the configured
    /// validators.
    ///
    /// Validation errors are returned alongside the PDF instead of preventing export,
    /// and conformance metadata is omitted for validators that failed.
    ///
    /// All other errors still cause export to fail, including [`KrillaError::Limit`],
    /// which can occur with PDF 1.4 (and therefore PDF/A-1).
    ///
    /// [`KrillaError::Limit`]: crate::error::KrillaError::Limit
    pub fn finish_relaxed(self) -> KrillaResult<(Vec<u8>, ValidationReport)> {
        self.finish_inner(true)
    }

    fn finish_inner(mut self, relaxed: bool) -> KrillaResult<(Vec<u8>, ValidationReport)> {
        // Write empty page if none has been created yet.
        if self.serializer_context.page_infos().is_empty() {
            self.start_page();
        }

        let Self {
            serializer_context,
            chunk_container,
        } = self;

        let (pdf, validation_errors) = serializer_context.finish(chunk_container, relaxed)?;
        Ok((pdf.finish(), validation_errors))
    }

    fn available_page_name(&self, name: &str) -> Option<Vec<u8>> {
        let key = name_tree_key(name)?;
        if self.chunk_container.named_pages.contains_key(&key)
            || self.chunk_container.page_templates.contains_key(&key)
        {
            return None;
        }
        Some(key)
    }
}
