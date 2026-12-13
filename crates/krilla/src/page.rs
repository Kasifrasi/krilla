//! Working with pages of a PDF document.

use std::cell::OnceCell;
use std::num::NonZeroU32;
use std::ops::DerefMut;

use pdf_writer::types::TabOrder;
use pdf_writer::writers::NumberTree;
use pdf_writer::{Chunk, Finish, Name, Ref, TextStr};

use crate::action::{Action, JavaScriptAction};
use crate::annotation::AnnotationType;
use crate::chunk_container::ChunkContainer;
use crate::configure::validate::VersionedFeature;
use crate::configure::{Accessibility, ValidationError};
use crate::content::ContentBuilder;
use crate::error::KrillaResult;
use crate::form::FormField;
use crate::geom::{Rect, Size, Transform};
use crate::interactive::annotation::Annotation;
use crate::interchange::tagging::{Identifier, PageTagIdentifier};
use crate::resource::ResourceDictionary;
use crate::serialize::{PageInfo, SerializeContext};
use crate::stream::{FilterStreamBuilder, Stream};
use crate::surface::Surface;
use crate::tagging::AnnotationIdentifier;
use crate::util::Deferred;

/// A page event in the page's additional-actions dictionary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageEvent {
    /// The page is opened, after the document opening action.
    Open,
    /// The page is closed, before the next page is opened.
    Close,
}

#[derive(Clone, Debug)]
/// The settings of a page.
pub struct PageSettings {
    /// The media box of the page, which defines the visible area of the surface.
    media_box: Rect,
    /// The page label of the page.
    page_label: PageLabel,
    /// The crop box of the page
    crop_box: Option<Rect>,
    /// The bleed box of the page
    bleed_box: Option<Rect>,
    /// The trim box of the page
    trim_box: Option<Rect>,
    /// The actual content boundaries
    art_box: Option<Rect>,
    open_action: Option<Action>,
    close_action: Option<Action>,
}

impl PageSettings {
    /// Create new page settings with the given media box.
    ///
    /// The media box defines the visible area of the page in the coordinate system
    /// of its surface. In the majority of cases, you want it to be aligned at the
    /// origin of the coordinate system, which is what [`PageSettings::from_wh`] does.
    pub fn new(media_box: Rect) -> Self {
        Self {
            media_box,
            ..Default::default()
        }
    }

    /// Try to create new page settings with the specified width and height and a
    /// media box that is aligned at the origin.
    ///
    /// Returns `None` if either the width or the height is not > 0.
    pub fn from_wh(width: f32, height: f32) -> Option<Self> {
        let size = Size::from_wh(width, height)?;
        Some(Self::new(Rect::from_xywh(
            0.0,
            0.0,
            size.width(),
            size.height(),
        )?))
    }

    /// Change the page label.
    pub fn with_page_label(mut self, page_label: PageLabel) -> PageSettings {
        self.page_label = page_label;
        self
    }

    /// The current media box.
    pub(crate) fn media_box(&self) -> Rect {
        self.media_box
    }

    /// The height that is used to convert from surface coordinates to PDF coordinates.
    pub(crate) fn surface_height(&self) -> f32 {
        self.media_box.height()
    }

    /// The current page label.
    pub(crate) fn page_label(&self) -> &PageLabel {
        &self.page_label
    }

    /// Change the crop box.
    ///
    /// The crop box defines the region to which the page contents are to be clipped
    /// when displayed or printed. Default is the media box.
    ///
    /// If `None`, no /CropBox attribute will be written to the page.
    pub fn with_crop_box(mut self, crop_box: Option<Rect>) -> PageSettings {
        self.crop_box = crop_box;
        self
    }

    /// The current crop box.
    pub(crate) fn crop_box(&self) -> Option<Rect> {
        self.crop_box
    }

    /// Change the bleed box.
    ///
    /// The bleed box defines the region to which the page contents needs to be clipped
    /// when output in a production environment. It includes any extra bleed area needed
    /// for printing.
    ///
    /// If `None`, no /BleedBox attribute will be written to the page.
    pub fn with_bleed_box(mut self, bleed_box: Option<Rect>) -> PageSettings {
        self.bleed_box = bleed_box;
        self
    }

    /// The current bleed box.
    pub(crate) fn bleed_box(&self) -> Option<Rect> {
        self.bleed_box
    }

    /// Change the trim box.
    ///
    /// The trim box defines the intended dimensions of the finished page after trimming.
    /// It may be smaller than the media box and bleed box to accommodate bleed for printing.
    ///
    /// If `None`, no /TrimBox attribute will be written to the page.
    pub fn with_trim_box(mut self, trim_box: Option<Rect>) -> PageSettings {
        self.trim_box = trim_box;
        self
    }

    /// The current trim box.
    pub(crate) fn trim_box(&self) -> Option<Rect> {
        self.trim_box
    }

    /// Change the art box.
    ///
    /// The art box defines the extent of the page's meaningful content (including
    /// potential white space) as intended by the page's creator.
    ///
    /// If `None`, no /ArtBox attribute will be written to the page.
    pub fn with_art_box(mut self, art_box: Option<Rect>) -> PageSettings {
        self.art_box = art_box;
        self
    }

    /// The current art box.
    pub(crate) fn art_box(&self) -> Option<Rect> {
        self.art_box
    }
}

impl Default for PageSettings {
    fn default() -> Self {
        // Default for A4.
        let width = 595.0;
        let height = 842.0;

        Self {
            media_box: Rect::from_xywh(0.0, 0.0, width, height).unwrap(),
            page_label: PageLabel::default(),
            crop_box: None,
            bleed_box: None,
            trim_box: None,
            art_box: None,
            open_action: None,
            close_action: None,
        }
    }
}

// A template can own widgets but never consumes a page index or a tag-tree key.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum PageTarget {
    Visible(usize),
    Template(Ref),
}

impl PageTarget {
    fn index(self) -> Option<usize> {
        match self {
            Self::Visible(index) => Some(index),
            Self::Template(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) struct WidgetId(pub PageTarget, pub usize);

impl WidgetId {
    pub(crate) fn tag(self) -> Option<AnnotationIdentifier> {
        self.0
            .index()
            .map(|page| AnnotationIdentifier::new(page, self.1))
    }
}

/// A single page.
///
/// You cannot create an instance of this type yourself. Instead, you should use the
/// [`Document::start_page`] (or a related method) to add a new page to a document. In most cases, all
/// you need to do is to call the [`Page::surface`] method, so you can start drawing on the page.
/// However, there are a few other operations you can perform, such as adding annotations
/// to a page.
///
/// [`Document::start_page`]: crate::Document::start_page
pub struct Page<'a> {
    sc: &'a mut SerializeContext,
    chunk_container: &'a mut ChunkContainer,
    page_settings: PageSettings,
    target: PageTarget,
    page_stream: Stream,
    num_mcids: i32,
    annotations: Vec<Annotation>,
}

impl<'a> Page<'a> {
    pub(crate) fn new(
        sc: &'a mut SerializeContext,
        chunk_container: &'a mut ChunkContainer,
        target: PageTarget,
        page_settings: PageSettings,
    ) -> Self {
        Self {
            sc,
            chunk_container,
            page_settings,
            target,
            num_mcids: 0,
            page_stream: Stream::empty(),
            annotations: vec![],
        }
    }

    pub(crate) fn root_transform(&self) -> Transform {
        page_root_transform(self.page_settings.surface_height())
    }

    /// Set or clear a page action, including a sequence built with [`Action::then`].
    /// Page actions are prohibited in all supported PDF/A profiles.
    pub fn set_event_action(&mut self, event: PageEvent, action: Option<Action>) {
        match event {
            PageEvent::Open => self.page_settings.open_action = action,
            PageEvent::Close => self.page_settings.close_action = action,
        }
    }

    /// Set or clear the script for opening this page (`/AA/O`).
    ///
    /// A supporting reader runs this after the document opening action.
    /// No supported PDF/A profile permits page-open actions.
    pub fn set_open_action(&mut self, action: Option<JavaScriptAction>) {
        self.set_event_action(PageEvent::Open, action.map(Action::from));
    }

    /// Set or clear the script for leaving this page (`/AA/C`).
    ///
    /// A supporting reader runs this before opening the next page.
    /// No supported PDF/A profile permits page-close actions.
    pub fn set_close_action(&mut self, action: Option<JavaScriptAction>) {
        self.set_event_action(PageEvent::Close, action.map(Action::from));
    }

    /// Add an annotation to the page.
    pub fn add_annotation(&mut self, annotation: Annotation) {
        self.annotations.push(annotation);
    }

    /// Add a tagged annotation to the page.
    /// On a hidden template this adds an untagged annotation and returns a dummy identifier.
    pub fn add_tagged_annotation(&mut self, mut annotation: Annotation) -> Identifier {
        let annot_index = self.annotations.len();
        let Some(page_index) = self.target.index() else {
            self.add_annotation(annotation);
            return Identifier::dummy();
        };
        let ai = AnnotationIdentifier::new(page_index, annot_index);
        let struct_parent = self.sc.register_annotation_parent(ai);
        annotation.struct_parent = struct_parent;
        self.add_annotation(annotation);

        match struct_parent {
            None => Identifier::dummy(),
            Some(_) => Identifier::new_annotation(ai.page_index, ai.annot_index),
        }
    }

    /// Add a widget annotation to the page.
    ///
    /// For PDF/UA-1, put the returned identifier in its own [Form](crate::tagging::Tag::Form)
    /// tag group, even when multiple widgets share a field.
    ///
    /// In PDF/UA-2 a widget with both dimensions zero, or a print-only
    /// widget without ToggleNoView, is an artifact. Its identifier is
    /// ignored by the tag tree. Omit the enclosing Form tag in this case.
    ///
    /// Hidden templates share the document field tree but have no structure
    /// identifiers. Their widgets return a dummy identifier.
    ///
    /// Include the field in this document's field tree before finishing the document.
    /// Use the field that created the widget. A different field or a non-widget
    /// annotation returns a dummy identifier and causes
    /// [document export](crate::Document::finish) to fail with
    /// [InvalidWidget](crate::error::KrillaError::InvalidWidget).
    pub fn add_widget_annotation<FT>(
        &mut self,
        field: &mut FormField<FT>,
        mut annotation: Annotation,
    ) -> Identifier {
        let AnnotationType::Widget(widget) = &mut annotation.annotation_type else {
            self.sc.global_objects.forms.registration_error = Some("expected a widget annotation");
            return Identifier::dummy();
        };
        if !field.owns(widget) {
            self.sc.global_objects.forms.registration_error =
                Some("register the widget with the field that created it");
            return Identifier::dummy();
        }

        let parent_ref = match field.identifier {
            Some(ref_) => ref_,
            None => {
                let ref_ = self.sc.new_ref();
                field.identifier = Some(ref_);
                ref_
            }
        };

        widget.set_parent(parent_ref);

        let annot_index = self.annotations.len();
        let id = WidgetId(self.target, annot_index);
        field.annotations.push(id);
        let Some(ai) = id.tag() else {
            self.add_annotation(annotation);
            return Identifier::dummy();
        };
        if self.sc.accessibility() == Some(Accessibility::UA2) && widget.requires_ua2_artifact() {
            // Keep the widget in /Annots and the field tree. Artifact
            // annotations are excluded from the logical structure.
            self.add_annotation(annotation);
            return Identifier::dummy();
        }
        if let Some(profile) = self.sc.accessibility() {
            // PDF/UA-1 §7.18 exempts hidden widgets and those outside the
            // effective crop box. Print-only widgets are not hidden.
            let media = self.page_settings.media_box();
            let crop = self.page_settings.crop_box().unwrap_or(media);
            let visible = widget.style().visibility != crate::annotation::Visibility::Hidden
                && media
                    .to_tsp()
                    .intersect(&crop.to_tsp())
                    .and_then(|area| area.intersect(&widget.rect().to_tsp()))
                    .is_some();
            self.sc.validation_store().widgets.insert(
                ai,
                crate::configure::validate::WidgetValidation {
                    visible,
                    location: annotation.location,
                    has_alt: false,
                    contents: annotation
                        .alt
                        .as_deref()
                        .filter(|_| profile == Accessibility::UA2)
                        .map(Box::from),
                    has_additional_actions: widget.has_additional_actions(),
                },
            );
        }
        let struct_parent = self.sc.register_annotation_parent(ai);
        annotation.struct_parent = struct_parent;
        self.add_annotation(annotation);

        match struct_parent {
            None => Identifier::dummy(),
            Some(_) => Identifier::new_annotation(ai.page_index, ai.annot_index),
        }
    }

    /// Get the surface of the page to draw on. Calling this multiple times
    /// on the same page will reset any previous drawings.
    pub fn surface(&mut self) -> Surface<'_> {
        let root_builder = ContentBuilder::new(self.root_transform(), false, self.sc);

        let finish_fn = Box::new(|stream, num_mcids| {
            self.page_stream = stream;
            self.num_mcids = num_mcids;
        });

        let page_identifier = if self.sc.serialize_settings().enable_tagging {
            self.target.index().map(|i| PageTagIdentifier::new(i, 0))
        } else {
            None
        };

        Surface::new(
            self.sc,
            self.chunk_container,
            root_builder,
            Transform::identity(),
            page_identifier,
            finish_fn,
        )
    }

    /// A shorthand for `std::mem::drop`.
    pub fn finish(self) {}
}

pub(crate) fn page_root_transform(height: f32) -> Transform {
    Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, height)
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        // Since we cannot take ownership in `drop`, just make use `mem::take` to pick
        // what we need.
        let annotations = std::mem::take(&mut self.annotations);
        let page_settings = std::mem::take(&mut self.page_settings);

        let struct_parent = self
            .target
            .index()
            .and_then(|i| self.sc.register_page_struct_parent(i, self.num_mcids));

        let stream = std::mem::replace(&mut self.page_stream, Stream::empty());
        let page = InternalPage::new(
            stream,
            self.sc,
            annotations,
            struct_parent,
            page_settings,
            self.target,
        );
        self.sc.register_page(page);
    }
}

/// The numbering style of a page label.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum NumberingStyle {
    /// Arabic numerals.
    Arabic,
    /// Lowercase Roman numerals.
    LowerRoman,
    /// Uppercase Roman numerals.
    UpperRoman,
    /// Lowercase letters (a-z, then aa-zz, ...).
    LowerAlpha,
    /// Uppercase letters (A-Z, then AA-ZZ, ...).
    UpperAlpha,
}

impl NumberingStyle {
    fn to_pdf(self) -> pdf_writer::types::NumberingStyle {
        match self {
            NumberingStyle::Arabic => pdf_writer::types::NumberingStyle::Arabic,
            NumberingStyle::LowerRoman => pdf_writer::types::NumberingStyle::LowerRoman,
            NumberingStyle::UpperRoman => pdf_writer::types::NumberingStyle::UpperRoman,
            NumberingStyle::LowerAlpha => pdf_writer::types::NumberingStyle::LowerAlpha,
            NumberingStyle::UpperAlpha => pdf_writer::types::NumberingStyle::UpperAlpha,
        }
    }
}

pub(crate) struct InternalPage {
    pub stream_ref: Ref,
    pub stream_resources: ResourceDictionary,
    pub stream_chunk: Deferred<Chunk>,
    pub page_settings: PageSettings,
    pub target: PageTarget,
    pub struct_parent: Option<i32>,
    pub annotations: Vec<Annotation>,
}

fn page_stream(
    mut stream: Stream,
    sc: &mut SerializeContext,
) -> (Ref, ResourceDictionary, Deferred<Chunk>) {
    for validation_error in stream.validation_errors {
        sc.register_validation_error(validation_error)
    }
    let stream_ref = sc.new_ref();
    let serialize_settings = sc.serialize_settings().clone();
    let stream_resources = std::mem::take(&mut stream.resource_dictionary);
    let mut chunk = sc.new_chunk();
    let stream_chunk = Deferred::new(move || {
        let page_stream =
            FilterStreamBuilder::new_from_content_stream(&stream.content, &serialize_settings)
                .finish(&serialize_settings.clone());
        let mut stream = chunk.stream(stream_ref, page_stream.encoded_data());
        page_stream.write_filters(stream.deref_mut());
        stream.finish();
        chunk
    });
    (stream_ref, stream_resources, stream_chunk)
}

// A template is a page dictionary with a different type and no parent.
// pdf-writer's Page writer always inserts /Type /Page.
impl crate::resource::ResourcesExt for pdf_writer::Dict<'_> {
    fn resources(&mut self) -> pdf_writer::writers::Resources<'_> {
        self.insert(pdf_writer::Name(b"Resources")).start()
    }

    fn set_resources(&mut self, resources_ref: Ref) {
        self.pair(pdf_writer::Name(b"Resources"), resources_ref);
    }
}

impl PageSettings {
    fn write_actions(
        &self,
        target: PageTarget,
        dict: &mut pdf_writer::Dict<'_>,
        sc: &mut SerializeContext,
        scripts: &mut Chunk,
    ) -> KrillaResult<()> {
        if self.open_action.is_none() && self.close_action.is_none() {
            return Ok(());
        }
        sc.register_validation_error(match target {
            PageTarget::Visible(i) => ValidationError::ContainsPageActions(i),
            PageTarget::Template(_) => ValidationError::ContainsTemplateActions,
        });
        let mut aa = dict
            .insert(Name(b"AA"))
            .start::<pdf_writer::writers::AdditionalActions>();
        if let Some(action) = &self.open_action {
            action.serialize(sc, scripts, aa.page_open(), sc.location)?;
        }
        if let Some(action) = &self.close_action {
            action.serialize(sc, scripts, aa.page_close(), sc.location)?;
        }
        Ok(())
    }
}

impl InternalPage {
    pub(crate) fn new(
        stream: Stream,
        sc: &mut SerializeContext,
        annotations: Vec<Annotation>,
        struct_parent: Option<i32>,
        page_settings: PageSettings,
        target: PageTarget,
    ) -> Self {
        let (stream_ref, stream_resources, stream_chunk) = page_stream(stream, sc);

        Self {
            stream_resources,
            stream_ref,
            stream_chunk,
            struct_parent,
            annotations,
            page_settings,
            target,
        }
    }

    pub(crate) fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
        singles: &std::collections::HashMap<WidgetId, Ref>,
    ) -> KrillaResult<()> {
        let mut annotation_refs = vec![];

        let has_annotations = !self.annotations.is_empty();
        if has_annotations {
            for (index, annotation) in self.annotations.into_iter().enumerate() {
                let key = WidgetId(self.target, index);
                if let Some(&id) = singles.get(&key) {
                    let widget = annotation.into_merged_widget(
                        sc,
                        chunk_container,
                        root_ref,
                        self.page_settings.surface_height(),
                    )?;
                    sc.merged_widgets.insert(id, widget);
                    annotation_refs.push((id, OnceCell::new()));
                    continue;
                }
                let annot_ref = match annotation.annotation_name() {
                    Some(name) => sc.named_widget_ref(self.target, name)?,
                    None => sc.new_ref(),
                };

                annotation.serialize(
                    sc,
                    chunk_container,
                    annot_ref,
                    root_ref,
                    self.page_settings.surface_height(),
                )?;
                annotation_refs.push((annot_ref, OnceCell::new()));
            }
        }

        let chunk = &mut chunk_container.non_stream.pages;
        let PageTarget::Visible(page_index) = self.target else {
            // ISO 32000-1, 12.7.6. A hidden template has no /Parent or /B.
            let mut template = chunk.indirect(root_ref).dict();
            template.pair(Name(b"Type"), Name(b"Template"));
            template.pair(
                Name(b"MediaBox"),
                self.page_settings.media_box().to_pdf_rect(),
            );
            template.pair(Name(b"Contents"), self.stream_ref);
            self.stream_resources.to_pdf_resources(
                &mut template,
                sc,
                &mut chunk_container.non_stream.resource_dictionaries,
            );
            self.page_settings.write_actions(
                self.target,
                &mut template,
                sc,
                &mut chunk_container.streams.scripts,
            )?;
            if has_annotations {
                let refs: Vec<_> = annotation_refs.into_iter().map(|(r, _)| r).collect();
                template
                    .insert(Name(b"Annots"))
                    .array()
                    .items(refs.iter().copied());
                sc.template_annotations.insert(root_ref, refs);
            }
            chunk_container.streams.pages.push(self.stream_chunk);
            return Ok(());
        };
        let mut page = chunk.page(root_ref);
        self.stream_resources.to_pdf_resources(
            &mut page,
            sc,
            &mut chunk_container.non_stream.resource_dictionaries,
        );

        let transform_rect = |rect: Rect| {
            rect.transform(page_root_transform(self.page_settings.surface_height()))
                .unwrap()
        };

        let media_box = transform_rect(self.page_settings.media_box());
        page.media_box(media_box.to_pdf_rect());

        // the remaining type of box are not mandatory, so we only set them if they are present
        if let Some(crop_box) = self.page_settings.crop_box() {
            let crop_box = transform_rect(crop_box);
            page.crop_box(crop_box.to_pdf_rect());
        }

        if let Some(bleed_box) = self.page_settings.bleed_box() {
            let bleed_box = transform_rect(bleed_box);
            page.bleed_box(bleed_box.to_pdf_rect());
        }

        if let Some(trim_box) = self.page_settings.trim_box() {
            let trim_box = transform_rect(trim_box);
            page.trim_box(trim_box.to_pdf_rect());
        }

        if let Some(art_box) = self.page_settings.art_box() {
            let art_box = transform_rect(art_box);
            page.art_box(art_box.to_pdf_rect());
        }

        if let Some(struct_parent) = self.struct_parent {
            page.struct_parents(struct_parent);
        }

        // Only required for PDF/UA, but might as well always set it if there
        // are annotations.
        //
        // Since the navigation order of annotations only has an effect if there
        // are annotations, we usually only set the key in that case. However,
        // the accessibility audit in Adobe Acrobat always [requires the key to
        // be set][1], even if there are no annotations (perhaps the rationale
        // is that the user can add some). Hence, we check if there is an
        // accessibility validator or one requiring tags to decide whether to
        // force the key.
        //
        // Since forcing `/Tabs S` unconditionally for PDF/A and PDF/UA files
        // targeting PDF 1.4 and below would unconditionally raise a
        // `RequiresNewerPdfVersion(StructureOrderTabbing, _)` error, we also
        // check the target version.
        //
        // [1]: https://helpx.adobe.com/acrobat/using/create-verify-pdf-accessibility.html#TabOrder "Create and verify PDF accessibility (Acrobat Pro): Tab order"
        if (has_annotations
            || ((sc
                .serialize_settings()
                .validators()
                .accessibility()
                .is_some()
                || sc.serialize_settings().validators().requires_tagging())
                && sc.serialize_settings().pdf_version()
                    >= VersionedFeature::StructureOrderTabbing.minimum_pdf_version()))
            && sc.serialize_settings().enable_tagging
        {
            if sc.serialize_settings().pdf_version()
                >= VersionedFeature::StructureOrderTabbing.minimum_pdf_version()
            {
                page.tab_order(TabOrder::StructureOrder);
            } else {
                sc.register_validation_error(ValidationError::RequiresNewerPdfVersion(
                    VersionedFeature::StructureOrderTabbing,
                    sc.location,
                ));
            }
        }

        // ISO 32000-1, Table 195. Page actions predate the minimum PDF 1.4.
        self.page_settings.write_actions(
            self.target,
            &mut page,
            sc,
            &mut chunk_container.streams.scripts,
        )?;

        page.parent(sc.page_tree_ref());
        page.contents(self.stream_ref);

        if !annotation_refs.is_empty() {
            page.annotations(annotation_refs.iter().map(|(r, _)| *r));
        }

        // Populate the refs for each annotation in page infos.
        let PageInfo::Krilla { annotations, .. } = &mut sc.page_infos_mut()[page_index] else {
            unreachable!()
        };
        *annotations = annotation_refs;

        page.finish();
        chunk_container.streams.pages.push(self.stream_chunk);

        Ok(())
    }
}

/// A page label.
#[derive(Debug, Hash, Eq, PartialEq, Default, Clone)]
pub struct PageLabel {
    /// The numbering style of the page label.
    pub(crate) style: Option<NumberingStyle>,
    /// The prefix of the page label.
    pub(crate) prefix: Option<String>,
    /// The numeric value of the page label.
    pub(crate) offset: Option<NonZeroU32>,
}

impl PageLabel {
    /// Create a new page label.
    pub fn new(
        style: Option<NumberingStyle>,
        prefix: Option<String>,
        offset: Option<NonZeroU32>,
    ) -> Self {
        Self {
            style,
            prefix,
            offset,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.style.is_none() && self.prefix.is_none() && self.offset.is_none()
    }

    pub(crate) fn serialize(&self, chunk_container: &mut ChunkContainer, root_ref: Ref) {
        let chunk = &mut chunk_container.non_stream.page_labels;
        let mut label = chunk
            .indirect(root_ref)
            .start::<pdf_writer::writers::PageLabel>();

        if let Some(style) = self.style {
            label.style(style.to_pdf());
        }

        if let Some(prefix) = &self.prefix {
            label.prefix(TextStr(prefix));
        }

        if let Some(offset) = self.pdf_offset() {
            label.offset(offset);
        }

        label.finish();
    }

    fn pdf_offset(&self) -> Option<i32> {
        self.offset.and_then(|o| i32::try_from(o.get()).ok())
    }

    fn start(&self) -> u64 {
        self.pdf_offset().map_or(1, |n| n as u64)
    }

    fn continued_by(&self, next: &PageLabel, distance: usize) -> bool {
        self.style == next.style
            && self.prefix == next.prefix
            && (self.style.is_none() || self.start() + distance as u64 == next.start())
    }
}

#[derive(Hash)]
pub(crate) struct PageLabelContainer<'a> {
    labels: &'a [PageLabel],
}

impl<'a> PageLabelContainer<'a> {
    pub(crate) fn new(labels: &'a [PageLabel]) -> Option<Self> {
        if labels.iter().all(|f| f.is_empty()) {
            None
        } else {
            Some(PageLabelContainer { labels })
        }
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) {
        // Will always contain at least one entry, since we ensured that a PageLabelContainer cannot
        // be empty
        let mut ranges: Vec<(usize, &PageLabel)> = vec![];

        for (i, label) in self.labels.iter().enumerate() {
            let continues = ranges
                .last()
                .is_some_and(|&(start, first)| first.continued_by(label, i - start));

            if !continues {
                ranges.push((i, label));
            }
        }

        let mut chunk = sc.new_chunk();
        let mut num_tree = chunk.indirect(root_ref).start::<NumberTree<Ref>>();
        let mut nums = num_tree.nums();

        for (page_num, label) in ranges {
            let label_ref = sc.register_page_label(chunk_container, label.clone());
            nums.insert(page_num as i32, label_ref);
        }

        nums.finish();
        num_tree.finish();
        chunk_container.non_stream.page_label_tree = Some((root_ref, chunk));
    }
}
