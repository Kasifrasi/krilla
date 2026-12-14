//! PDF annotations, allowing you to add extra "content" to specific pages.
//!
//! PDF has the concept of annotations, which allow you to associate certain regions of
//! a page with an "annotation". The PDF reference defines many different actions, however,
//! krilla does not and never will expose all of them. As of right now, the only annotations
//! that are supported are "link annotations", which allow you associate a certain region of
//! the page with a link, and "widget annotations", which are part of interactive forms.

mod events;
mod icons;
mod layers;
mod options;
mod style;

use pdf_writer::types::{AnnotationFlags, HighlightEffect};
use pdf_writer::{Finish, Name, Ref, TextStr};

use crate::chunk_container::ChunkContainer;
use crate::color::Color;
use crate::configure::{PdfVersion, ValidationError};
use crate::error::KrillaResult;
use crate::geom::{Quadrilateral, Rect};
use crate::interactive::action::{Action, JavaScriptAction};
use crate::interactive::destination::Destination;
use crate::page::page_root_transform;
use crate::serialize::{Cacheable, SerializeContext};
use crate::stream::Stream;
use crate::surface::Location;
use crate::xobject::XObject;
use options::WidgetOptions;

pub use events::{WidgetAction, WidgetActions};
pub use icons::{ButtonIcons, ButtonTextPosition, IconScale, IconScaleType};
pub(crate) use layers::WidgetLayers;
pub use layers::{LayerPolicy, WidgetLayer};
pub use options::WidgetHighlight;
pub use style::{BorderStyle, Visibility, WidgetBorder, WidgetRotation, WidgetStyle};

/// An annotation.
pub struct Annotation {
    pub(crate) annotation_type: AnnotationType,
    pub(crate) alt: Option<String>,
    pub(crate) struct_parent: Option<i32>,
    pub(crate) location: Option<Location>,
}

impl Annotation {
    /// Create a new link annotation with some alt text.
    ///
    /// Note that the alt text might be required in some cases, for example
    /// when exporting to PDF/UA.
    pub fn new_link(annotation: LinkAnnotation, alt_text: Option<String>) -> Self {
        Self {
            annotation_type: AnnotationType::Link(annotation),
            alt: alt_text,
            struct_parent: None,
            location: None,
        }
    }

    /// Sets the location of the annotation.
    pub fn with_location(mut self, location: Option<Location>) -> Self {
        self.location = location;
        self
    }
}

impl From<LinkAnnotation> for Annotation {
    fn from(value: LinkAnnotation) -> Self {
        Self {
            annotation_type: AnnotationType::Link(value),
            alt: None,
            struct_parent: None,
            location: None,
        }
    }
}

impl From<WidgetAnnotationKind> for Annotation {
    fn from(mut widget: WidgetAnnotationKind) -> Self {
        let alt = match &mut widget {
            WidgetAnnotationKind::Simple(w) => w.options.contents.take(),
            WidgetAnnotationKind::Named(w) => w.options.contents.take(),
            WidgetAnnotationKind::DualState(w) => w.options.contents.take(),
        };
        Self {
            annotation_type: AnnotationType::Widget(widget),
            alt,
            struct_parent: None,
            location: None,
        }
    }
}

impl Annotation {
    pub(crate) fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
        page_ref: Ref,
        page_height: f32,
    ) -> KrillaResult<()> {
        if self.annotation_type.can_have_alt_text()
            && self.alt.as_ref().is_none_or(String::is_empty)
        {
            sc.register_validation_error(ValidationError::MissingAnnotationAltText(self.location));
        }

        let is_widget = matches!(self.annotation_type, AnnotationType::Widget(_));
        let mut annotation = self.annotation_type.serialize_type(
            sc,
            chunk_container,
            root_ref,
            page_height,
            self.location,
        )?;

        // A field may have widgets on different pages. PDFBox resolves
        // PDAnnotationWidget.getPage() through the widget's /P entry.
        if is_widget {
            annotation.page(page_ref);
        }

        if let Some(struct_parent) = self.struct_parent {
            annotation.struct_parent(struct_parent);
        }

        if let Some(alt_text) = &self.alt {
            annotation.contents(TextStr(alt_text));
        }

        annotation.finish();

        Ok(())
    }
}

/// A type of annotation.
pub enum AnnotationType {
    /// A link annotation.
    Link(LinkAnnotation),
    /// A widget annotation.
    Widget(WidgetAnnotationKind),
}

impl AnnotationType {
    fn serialize_type<'a>(
        self,
        sc: &mut SerializeContext,
        chunk_container: &'a mut ChunkContainer,
        root_ref: Ref,
        page_height: f32,
        location: Option<Location>,
    ) -> KrillaResult<pdf_writer::writers::Annotation<'a>> {
        match self {
            AnnotationType::Link(l) => {
                l.serialize_type(sc, chunk_container, root_ref, page_height, location)
            }
            AnnotationType::Widget(w) => {
                w.serialize_type(sc, chunk_container, root_ref, page_height, location)
            }
        }
    }

    fn can_have_alt_text(&self) -> bool {
        // Widget descriptions depend on the field and structure tree.
        // Check /TU or /Alt for UA-1 and /Contents or /Lbl for UA-2 later.
        !matches!(self, AnnotationType::Widget(_))
    }
}

/// An annotation target.
pub enum Target {
    /// A destination within the document.
    Destination(Destination),
    /// An action to be performed.
    Action(Action),
}

/// Border of a link annotation.
pub struct LinkBorder {
    pub(crate) width: f32,
    pub(crate) color: Color,
}

impl LinkBorder {
    /// Create a new link annotation border.
    ///
    /// `width`: The width of the border in pt.
    /// `color`: The color of the border.
    pub fn new(width: f32, color: Color) -> Self {
        Self { width, color }
    }
}

/// A link annotation.
pub struct LinkAnnotation {
    pub(crate) rect: Rect,
    pub(crate) quad_points: Option<Vec<Quadrilateral>>,
    pub(crate) target: Target,
    pub(crate) border: Option<LinkBorder>,
}

impl LinkAnnotation {
    /// Create a new link annotation.
    ///
    /// `rect`: The bounding box of the link annotation that it should cover on the page.
    /// `target`: The target of the link annotation.
    pub fn new(rect: Rect, target: Target) -> Self {
        Self {
            rect,
            quad_points: None,
            target,
            border: None,
        }
    }

    /// Create a new link annotation.
    ///
    /// `target`: The target of the link annotation.
    /// `quad_points`: An array of quadrilaterals that define where the link
    /// annotation should be activated. This is useful if you for example have
    /// a link annotation that is broken to one or multiple lines.
    pub fn new_with_quad_points(quad_points: Vec<Quadrilateral>, target: Target) -> Self {
        assert!(!quad_points.is_empty());

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for point in quad_points.iter().flat_map(|q| q.0) {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }

        // Expand the bounding box by a little. There is a bug in adobe acrobat
        // that sometimes prevents the quadpoints from being used if the quad
        // points lie exactly on the bounding rectangle.
        const EPSILON: f32 = 0.001;
        let rect = Rect::from_ltrb(
            min_x - EPSILON,
            min_y - EPSILON,
            max_x + EPSILON,
            max_y + EPSILON,
        )
        .unwrap();

        Self {
            rect,
            quad_points: Some(quad_points),
            target,
            border: None,
        }
    }

    /// Set a border for this link annotation. The border will be visible on
    /// screen but not when printed, unless when exporting with PDF/A standard.
    pub fn with_border(self, border: LinkBorder) -> Self {
        Self {
            border: Some(border),
            ..self
        }
    }

    fn serialize_type<'a>(
        self,
        sc: &mut SerializeContext,
        chunk_container: &'a mut ChunkContainer,
        root_ref: Ref,
        page_height: f32,
        location: Option<Location>,
    ) -> KrillaResult<pdf_writer::writers::Annotation<'a>> {
        let chunk = &mut chunk_container.non_stream.annotations;
        let mut annotation = chunk
            .indirect(root_ref)
            .start::<pdf_writer::writers::Annotation>();

        annotation.subtype(pdf_writer::types::AnnotationType::Link);

        let actual_rect = self
            .rect
            .transform(page_root_transform(page_height))
            .unwrap();
        annotation.rect(actual_rect.to_pdf_rect());
        annotation.border(
            0.0,
            0.0,
            self.border.as_ref().map_or(0.0, |x| x.width),
            None,
        );

        if let Some(border) = &self.border {
            match border.color.to_regular() {
                crate::color::RegularColor::Rgb(rgb) => {
                    let [r, g, b] = rgb.to_pdf_color();
                    annotation.color_rgb(r, g, b);
                }
                crate::color::RegularColor::Cmyk(cmyk) => {
                    let [c, m, y, k] = cmyk.to_pdf_color();
                    annotation.color_cmyk(c, m, y, k);
                }
                crate::color::RegularColor::Luma(gray) => {
                    annotation.color_gray(gray.to_pdf_color());
                }
            }
        }

        if sc.serialize_settings().pdf_version() >= PdfVersion::Pdf16 {
            self.quad_points.as_ref().map(|p| {
                annotation.quad_points(p.iter().flat_map(|q| q.0).flat_map(|p| {
                    let mut p = p.to_tsp();
                    page_root_transform(page_height).to_tsp().map_point(&mut p);
                    [p.x, p.y]
                }))
            });
        }

        match &self.target {
            Target::Destination(destination) => {
                destination.serialize(sc, annotation.insert(Name(b"Dest")))?
            }
            Target::Action(action) => {
                if action.contains_script() {
                    sc.register_validation_error(ValidationError::ContainsLinkJavaScript(location));
                }
                action.serialize(
                    sc,
                    &mut chunk_container.streams.scripts,
                    annotation.action(),
                    location,
                )?;
            }
        }

        // Only set the print flag when really necessary (only PDF/A). Don't
        // set it by default, so annotations with color borders will be shown
        // on a screen but not printed.
        // TODO: No need to write the print flag even if it is `None`,
        // only for PDF/A.
        if self.border.is_none()
            || sc
                .serialize_settings()
                .configuration
                .validators()
                .requires_annotation_flags()
        {
            annotation.flags(AnnotationFlags::PRINT);
        }

        Ok(annotation)
    }
}

/// A widget annotation.
/// It can be created via a [form field][crate::form::FormField].
pub struct WidgetAnnotation<T> {
    pub(crate) owner: std::sync::Arc<()>,
    pub(crate) style: WidgetStyle,
    #[cfg(feature = "simple-text")]
    pub(crate) auto_style: Option<crate::form::appearance::Automatic>,
    rect: Rect,
    appearance: T,
    options: WidgetOptions,
    activation: Option<Box<WidgetAction>>,
    actions: Option<Box<WidgetActions>>,
    pub(crate) parent: Option<Ref>,
}

/// Applies to all widget annotations regardless of appearance.
impl<T> WidgetAnnotation<T> {
    /// Replace the additional events (`/AA`), preserving the activation action (`/A`).
    pub fn set_actions(&mut self, actions: WidgetActions) {
        self.actions = Some(Box::new(actions));
    }
    /// Replace the additional events (`/AA`), preserving the activation action (`/A`).
    pub fn with_actions(mut self, actions: WidgetActions) -> Self {
        self.set_actions(actions);
        self
    }

    /// Set or clear the primary action (`/A`) for activating this widget.
    ///
    /// Activation can be invoked without a mouse. The PDF specification
    /// gives this action precedence over [mouse release](WidgetActions::mouse_release).
    /// Setting both yields [`KrillaError::InvalidWidget`](crate::error::KrillaError::InvalidWidget)
    /// on export. PDF/A prohibits primary widget actions in every part.
    pub fn set_action_activate(&mut self, action: Option<WidgetAction>) {
        self.activation = action.map(Box::new);
    }

    /// Set the [primary activation action](Self::set_action_activate).
    pub fn with_action_activate(mut self, action: Option<WidgetAction>) -> Self {
        self.set_action_activate(action);
        self
    }

    /// Set presentation properties for this widget only.
    pub fn set_style(&mut self, style: WidgetStyle) {
        self.style = style;
    }

    /// Apply a reusable widget style.
    pub fn with_style(mut self, style: WidgetStyle) -> Self {
        self.set_style(style);
        self
    }

    /// Set the script triggered when this widget receives focus.
    pub fn set_action_focus(&mut self, action: Option<JavaScriptAction>) {
        self.actions.get_or_insert_with(Default::default).focus = action.map(Into::into);
    }

    /// Set the script triggered when this widget receives focus.
    pub fn with_action_focus(mut self, action: Option<JavaScriptAction>) -> Self {
        self.set_action_focus(action);
        self
    }

    /// Set the action to trigger when the mouse button is pressed
    /// inside the annotation's area.
    pub fn set_action_mouse_press(&mut self, action: Option<Action>) {
        self.actions
            .get_or_insert_with(Default::default)
            .mouse_press = action.map(Into::into);
    }

    /// Set the action to trigger when the mouse button is pressed
    /// inside the annotation's area.
    pub fn with_action_mouse_press(mut self, action: Option<Action>) -> Self {
        self.set_action_mouse_press(action);
        self
    }
}

/// Applies to widget annotations with a single state appearance.
impl WidgetAnnotation<SimpleAppearanceStream> {
    pub(crate) fn simple(owner: std::sync::Arc<()>, rect: Rect, appearance: Stream) -> Self {
        Self {
            owner,
            rect,
            appearance: SimpleAppearanceStream {
                normal: appearance,
                rollover: None,
                down: None,
            },
            #[cfg(feature = "simple-text")]
            auto_style: None,
            style: WidgetStyle::default(),
            options: WidgetOptions::default(),
            activation: None,
            actions: None,
            parent: None,
        }
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area.
    pub fn set_rollover_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.rollover = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area.
    pub fn with_rollover_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_rollover_appearance(appearance);
        self
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area.
    pub fn set_down_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.down = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area.
    pub fn with_down_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_down_appearance(appearance);
        self
    }
}

/// Applies to widget annotations with a single named state appearance.
impl WidgetAnnotation<NamedAppearanceStream> {
    pub(crate) fn named(
        owner: std::sync::Arc<()>,
        rect: Rect,
        name: String,
        appearance: Stream,
    ) -> Self {
        Self {
            owner,
            rect,
            appearance: NamedAppearanceStream {
                name,
                appearance: SimpleAppearanceStream {
                    normal: appearance,
                    rollover: None,
                    down: None,
                },
            },
            #[cfg(feature = "simple-text")]
            auto_style: None,
            style: WidgetStyle::default(),
            options: WidgetOptions::default(),
            activation: None,
            actions: None,
            parent: None,
        }
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area.
    pub fn set_rollover_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.appearance.rollover = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area.
    pub fn with_rollover_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_rollover_appearance(appearance);
        self
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area.
    pub fn set_down_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.appearance.down = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area.
    pub fn with_down_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_down_appearance(appearance);
        self
    }
}

/// Applies to widget annotations with a dual state appearance (e.g., on/off).
impl WidgetAnnotation<DualStateAppearanceStream> {
    pub(crate) fn dual(
        owner: std::sync::Arc<()>,
        rect: Rect,
        value: bool,
        off_state: String,
        off_appearance: Stream,
        on_state: String,
        on_appearance: Stream,
    ) -> Self {
        Self {
            owner,
            rect,
            appearance: DualStateAppearanceStream {
                value,
                off: NamedAppearanceStream {
                    name: off_state,
                    appearance: SimpleAppearanceStream {
                        normal: off_appearance,
                        rollover: None,
                        down: None,
                    },
                },
                on: NamedAppearanceStream {
                    name: on_state,
                    appearance: SimpleAppearanceStream {
                        normal: on_appearance,
                        rollover: None,
                        down: None,
                    },
                },
            },
            #[cfg(feature = "simple-text")]
            auto_style: None,
            style: WidgetStyle::default(),
            options: WidgetOptions::default(),
            activation: None,
            actions: None,
            parent: None,
        }
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area and the annotation is
    /// in the 'off' state.
    pub fn set_off_rollover_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.off.appearance.rollover = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area and the annotation is
    /// in the 'off' state.
    pub fn with_off_rollover_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_off_rollover_appearance(appearance);
        self
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area and the annotation is
    /// in the 'on' state.
    pub fn set_on_rollover_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.on.appearance.rollover = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is hovering over the annotation's area and the annotation is
    /// in the 'on' state.
    pub fn with_on_rollover_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_on_rollover_appearance(appearance);
        self
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area
    /// and the annotation is in the 'off' state.
    pub fn set_off_down_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.off.appearance.down = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area
    /// and the annotation is in the 'off' state.
    pub fn with_off_down_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_off_down_appearance(appearance);
        self
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area
    /// and the annotation is in the 'on' state.
    pub fn set_on_down_appearance(&mut self, appearance: Option<Stream>) {
        self.appearance.on.appearance.down = appearance;
    }

    /// Set the appearance of the annotation when the mouse
    /// is pressed or is being held down over the annotation's area
    /// and the annotation is in the 'on' state.
    pub fn with_on_down_appearance(mut self, appearance: Option<Stream>) -> Self {
        self.set_on_down_appearance(appearance);
        self
    }
}

impl WidgetAnnotation<SimpleAppearanceStream> {
    #[cfg(feature = "simple-text")]
    pub(crate) fn checked_text(&self) -> Option<&str> {
        self.appearance.normal.checked_text()
    }

    pub(crate) fn text_without_variable_section(&self) -> bool {
        self.appearance.normal.text_without_variable_section
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn set_normal_stream(&mut self, stream: Stream) {
        self.appearance.normal = stream;
    }
}

impl WidgetAnnotation<NamedAppearanceStream> {
    #[cfg(feature = "simple-text")]
    pub(crate) fn set_normal_stream(&mut self, stream: Stream) {
        self.appearance.appearance.normal = stream;
    }
}

impl WidgetAnnotation<DualStateAppearanceStream> {
    /// The on-state name in /AP and whether /AS points to it.
    pub(crate) fn on_state(&self) -> (&str, bool) {
        (&self.appearance.on.name, self.appearance.value)
    }

    /// Resolve /AP and /AS together after the field's /Kids order is known.
    pub(crate) fn set_on_state(&mut self, name: String, active: bool) {
        self.appearance.on.name = name;
        self.appearance.value = active;
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn set_normal_streams(&mut self, off: Stream, on: Stream) {
        self.appearance.off.appearance.normal = off;
        self.appearance.on.appearance.normal = on;
    }
}

#[allow(private_bounds)]
impl<T: SerializableAppearance> WidgetAnnotation<T> {
    fn serialize_type<'a>(
        self,
        sc: &mut SerializeContext,
        chunk_container: &'a mut ChunkContainer,
        root_ref: Ref,
        page_height: f32,
        location: Option<Location>,
    ) -> KrillaResult<pdf_writer::writers::Annotation<'a>> {
        let appearance_refs = self.appearance.register_refs(sc, chunk_container, location);
        let options = self.options.register_icons(sc, chunk_container)?;

        let chunk = &mut chunk_container.non_stream.annotations;
        let mut annotation = chunk
            .indirect(root_ref)
            .start::<pdf_writer::writers::Annotation>();
        annotation.subtype(pdf_writer::types::AnnotationType::Widget);

        let actual_rect = self
            .rect
            .transform(page_root_transform(page_height))
            .unwrap();
        annotation.rect(actual_rect.to_pdf_rect());

        if let Some(action) = self.activation {
            action.write_activation(
                &mut annotation,
                self.actions.as_deref(),
                sc,
                &mut chunk_container.streams.scripts,
                location,
            )?;
        }
        if let Some(actions) = self.actions.filter(|a| **a != WidgetActions::default()) {
            actions.write(
                &mut annotation.additional_actions(),
                sc,
                &mut chunk_container.streams.scripts,
                location,
            )?;
        }

        self.style.validate(self.rect)?;
        options.write(&mut annotation, sc, location, self.style)?;

        T::serialize_appearance(
            &mut annotation,
            appearance_refs,
            options.highlight,
            sc.serialize_settings().validators().archival().is_some(),
        );

        let parent_ref = self
            .parent
            .expect("a widget annotation must be registered via page.add_widget_annotation");
        annotation.parent(parent_ref);

        Ok(annotation)
    }
}

enum WidgetAppearance {
    Simple(SimpleAppearance<Ref>),
    Named(NamedAppearance<Ref>),
    DualState(DualStateAppearance<Ref>),
}

pub(crate) struct MergedWidget {
    rect: Rect,
    style: WidgetStyle,
    appearance: WidgetAppearance,
    page: Ref,
    struct_parent: Option<i32>,
    alt: Option<String>,
    pub(crate) location: Option<Location>,
    options: WidgetOptions,
    activation: Option<Box<WidgetAction>>,
    pub(crate) actions: Option<Box<WidgetActions>>,
}

impl MergedWidget {
    pub(crate) fn write(
        self,
        mut widget: pdf_writer::writers::Annotation<'_>,
        sc: &mut SerializeContext,
        scripts: &mut pdf_writer::Chunk,
    ) -> KrillaResult<()> {
        if let Some(action) = self.activation {
            action.write_activation(
                &mut widget,
                self.actions.as_deref(),
                sc,
                scripts,
                self.location,
            )?;
        }
        widget.rect(self.rect.to_pdf_rect()).page(self.page);
        self.options
            .write(&mut widget, sc, self.location, self.style)?;
        let archival = sc.serialize_settings().validators().archival().is_some();
        match self.appearance {
            WidgetAppearance::Simple(refs) => SimpleAppearanceStream::serialize_appearance(
                &mut widget,
                refs,
                self.options.highlight,
                archival,
            ),
            WidgetAppearance::Named(refs) => NamedAppearanceStream::serialize_appearance(
                &mut widget,
                refs,
                self.options.highlight,
                archival,
            ),
            WidgetAppearance::DualState(refs) => DualStateAppearanceStream::serialize_appearance(
                &mut widget,
                refs,
                self.options.highlight,
                archival,
            ),
        }
        if let Some(parent) = self.struct_parent {
            widget.struct_parent(parent);
        }
        if let Some(alt) = self.alt {
            widget.contents(TextStr(&alt));
        }
        Ok(())
    }
}

impl Annotation {
    pub(crate) fn into_merged_widget(
        self,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
        page: Ref,
        height: f32,
    ) -> KrillaResult<MergedWidget> {
        let AnnotationType::Widget(widget) = self.annotation_type else {
            unreachable!("only widgets can be registered on fields")
        };
        let rect = widget.rect();
        let style = widget.style();
        style.validate(rect)?;
        let location = self.location;
        let (appearance, options, activation, actions) = match widget {
            WidgetAnnotationKind::Simple(w) => (
                WidgetAppearance::Simple(w.appearance.register_refs(sc, chunks, location)),
                w.options,
                w.activation,
                w.actions,
            ),
            WidgetAnnotationKind::Named(w) => (
                WidgetAppearance::Named(w.appearance.register_refs(sc, chunks, location)),
                w.options.register_icons(sc, chunks)?,
                w.activation,
                w.actions,
            ),
            WidgetAnnotationKind::DualState(w) => (
                WidgetAppearance::DualState(w.appearance.register_refs(sc, chunks, location)),
                w.options,
                w.activation,
                w.actions,
            ),
        };
        Ok(MergedWidget {
            rect: rect.transform(page_root_transform(height)).unwrap(),
            style,
            appearance,
            page,
            struct_parent: self.struct_parent,
            location,
            alt: self.alt,
            options,
            activation,
            actions: actions.filter(|a| **a != WidgetActions::default()),
        })
    }
}

/// A type-agnostic widget annotation.
pub enum WidgetAnnotationKind {
    /// A widget annotation whose appearance has a single state.
    Simple(Box<WidgetAnnotation<SimpleAppearanceStream>>),
    /// A widget annotation whose appearance has a single state with a name.
    Named(Box<WidgetAnnotation<NamedAppearanceStream>>),
    /// A widget annotation whose appearance has two states (e.g., on/off).
    DualState(Box<WidgetAnnotation<DualStateAppearanceStream>>),
}

impl WidgetAnnotationKind {
    pub(crate) fn has_additional_actions(&self) -> bool {
        let actions = match self {
            Self::Simple(w) => &w.actions,
            Self::Named(w) => &w.actions,
            Self::DualState(w) => &w.actions,
        };
        actions
            .as_deref()
            .is_some_and(|a| *a != WidgetActions::default())
    }

    pub(crate) fn style(&self) -> WidgetStyle {
        match self {
            Self::Simple(w) => w.style,
            Self::Named(w) => w.style,
            Self::DualState(w) => w.style,
        }
    }

    pub(crate) fn rect(&self) -> Rect {
        match self {
            Self::Simple(a) => a.rect,
            Self::Named(a) => a.rect,
            Self::DualState(a) => a.rect,
        }
    }

    pub(crate) fn set_parent(&mut self, parent_ref: Ref) {
        match self {
            WidgetAnnotationKind::Simple(a) => a.parent = Some(parent_ref),
            WidgetAnnotationKind::Named(a) => a.parent = Some(parent_ref),
            WidgetAnnotationKind::DualState(a) => a.parent = Some(parent_ref),
        }
    }

    fn serialize_type<'a>(
        self,
        sc: &mut SerializeContext,
        chunk_container: &'a mut ChunkContainer,
        root_ref: Ref,
        page_height: f32,
        location: Option<Location>,
    ) -> KrillaResult<pdf_writer::writers::Annotation<'a>> {
        match self {
            WidgetAnnotationKind::Simple(a) => {
                a.serialize_type(sc, chunk_container, root_ref, page_height, location)
            }
            WidgetAnnotationKind::Named(a) => {
                a.serialize_type(sc, chunk_container, root_ref, page_height, location)
            }
            WidgetAnnotationKind::DualState(a) => {
                a.serialize_type(sc, chunk_container, root_ref, page_height, location)
            }
        }
    }
}

trait SerializableAppearance {
    type RefsHolder;

    fn register_refs(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        location: Option<Location>,
    ) -> Self::RefsHolder;

    fn serialize_appearance(
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        refs: Self::RefsHolder,
        highlight: WidgetHighlight,
        archival: bool,
    );
}

fn register_appearance_entry(
    sc: &mut SerializeContext,
    chunk_container: &mut ChunkContainer,
    appearance: Stream,
) -> Ref {
    let xobject = XObject::new(appearance, false, None, None);
    sc.register_cacheable(chunk_container, xobject)
}

/// The appearance of an annotation that has a single state.
pub struct SimpleAppearance<T> {
    normal: T,
    rollover: Option<T>,
    down: Option<T>,
}

/// The appearance streams of an annotation that has a single state.
pub type SimpleAppearanceStream = SimpleAppearance<Stream>;

/// The appearance of an annotation that has a single state with a name.
// Push-buttons still need an appearance subdictionary even if they contain no value in PDF-A.
pub struct NamedAppearance<T> {
    name: String,
    appearance: SimpleAppearance<T>,
}

/// The appearance of an annotation that has a single state with a name.
pub type NamedAppearanceStream = NamedAppearance<Stream>;

/// The appearance of an annotation that has two states (e.g., on/off).
pub struct DualStateAppearance<T> {
    value: bool,
    off: NamedAppearance<T>,
    on: NamedAppearance<T>,
}

/// The appearance streams of an annotation that has two states (e.g., on/off).
pub type DualStateAppearanceStream = DualStateAppearance<Stream>;

impl From<WidgetAnnotation<SimpleAppearanceStream>> for WidgetAnnotationKind {
    fn from(widget: WidgetAnnotation<SimpleAppearanceStream>) -> Self {
        Self::Simple(Box::new(widget))
    }
}

impl From<WidgetAnnotation<NamedAppearanceStream>> for WidgetAnnotationKind {
    fn from(widget: WidgetAnnotation<NamedAppearanceStream>) -> Self {
        Self::Named(Box::new(widget))
    }
}

impl From<WidgetAnnotation<DualStateAppearanceStream>> for WidgetAnnotationKind {
    fn from(widget: WidgetAnnotation<DualStateAppearanceStream>) -> Self {
        Self::DualState(Box::new(widget))
    }
}

impl<T> From<WidgetAnnotation<T>> for Annotation
where
    WidgetAnnotation<T>: Into<WidgetAnnotationKind>,
{
    fn from(widget: WidgetAnnotation<T>) -> Self {
        Into::<WidgetAnnotationKind>::into(widget).into()
    }
}

impl SimpleAppearanceStream {
    fn register_streams(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        location: Option<Location>,
        named: bool,
    ) -> SimpleAppearance<Ref> {
        if self.rollover.is_some() || self.down.is_some() {
            sc.register_validation_error(ValidationError::AnnotationHasConditionalAppearance(
                location,
            ));
        }

        let normal_ref = if named {
            register_appearance_entry(sc, chunk_container, self.normal)
        } else {
            // Editors such as PDFBox can rewrite a normal appearance in place.
            // Sharing it would also change unrelated fields with the same initial value.
            let id = sc.new_ref();
            XObject::new(self.normal, false, None, None).serialize(sc, chunk_container, id);
            id
        };
        let rollover_ref = self
            .rollover
            .map(|stream| register_appearance_entry(sc, chunk_container, stream));
        let down_ref = self
            .down
            .map(|stream| register_appearance_entry(sc, chunk_container, stream));

        SimpleAppearance {
            normal: normal_ref,
            rollover: rollover_ref,
            down: down_ref,
        }
    }
}

impl SerializableAppearance for SimpleAppearanceStream {
    type RefsHolder = SimpleAppearance<Ref>;

    fn register_refs(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        location: Option<Location>,
    ) -> Self::RefsHolder {
        self.register_streams(sc, chunk_container, location, false)
    }

    fn serialize_appearance(
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        refs: Self::RefsHolder,
        highlight: WidgetHighlight,
        _archival: bool,
    ) {
        highlight.write(annotation, refs.down.is_some());

        let mut appearance = annotation.appearance();
        appearance.normal().stream(refs.normal);
        if let Some(ref_) = refs.rollover {
            appearance.rollover().stream(ref_);
        }
        if let Some(ref_) = refs.down {
            appearance.alternate().stream(ref_);
        }
    }
}

impl SerializableAppearance for NamedAppearanceStream {
    type RefsHolder = NamedAppearance<Ref>;

    fn register_refs(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        location: Option<Location>,
    ) -> Self::RefsHolder {
        let refs = self
            .appearance
            .register_streams(sc, chunk_container, location, true);

        Self::RefsHolder {
            name: self.name,
            appearance: refs,
        }
    }

    fn serialize_appearance(
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        refs: Self::RefsHolder,
        highlight: WidgetHighlight,
        archival: bool,
    ) {
        // A push button has a single drawing per interaction (12.5.5).
        // PDF/A requires a state dictionary for button fields.
        if !archival {
            return SimpleAppearanceStream::serialize_appearance(
                annotation,
                refs.appearance,
                highlight,
                archival,
            );
        }
        let name = Name(refs.name.as_bytes());
        annotation.appearance_state(name);

        let ap_refs = refs.appearance;
        highlight.write(annotation, ap_refs.down.is_some());

        let mut appearance = annotation.appearance();
        appearance.normal().streams().pair(name, ap_refs.normal);
        if let Some(ref_) = ap_refs.rollover {
            appearance.rollover().streams().pair(name, ref_);
        }
        if let Some(ref_) = ap_refs.down {
            appearance.alternate().streams().pair(name, ref_);
        }
    }
}

impl SerializableAppearance for DualStateAppearanceStream {
    type RefsHolder = DualStateAppearance<Ref>;

    fn register_refs(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        location: Option<Location>,
    ) -> Self::RefsHolder {
        let off = self.off.register_refs(sc, chunk_container, location);
        let on = self.on.register_refs(sc, chunk_container, location);

        Self::RefsHolder {
            value: self.value,
            off,
            on,
        }
    }

    fn serialize_appearance(
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        refs: Self::RefsHolder,
        highlight: WidgetHighlight,
        _archival: bool,
    ) {
        let off_name = Name(refs.off.name.as_bytes());
        let on_name = Name(refs.on.name.as_bytes());

        annotation.appearance_state(if refs.value { on_name } else { off_name });

        highlight.write(
            annotation,
            refs.off.appearance.down.is_some() || refs.on.appearance.down.is_some(),
        );

        let mut appearance = annotation.appearance();
        appearance
            .normal()
            .streams()
            .pair(off_name, refs.off.appearance.normal)
            .pair(on_name, refs.on.appearance.normal);
        if refs.off.appearance.rollover.is_some() || refs.on.appearance.rollover.is_some() {
            let mut dict = appearance.rollover().streams();

            // Keep both states addressable even when only one has custom
            // artwork. Reuse its counterpart from /N (ISO 32000-1, Table 168).
            dict.pair(
                off_name,
                refs.off
                    .appearance
                    .rollover
                    .unwrap_or(refs.off.appearance.normal),
            )
            .pair(
                on_name,
                refs.on
                    .appearance
                    .rollover
                    .unwrap_or(refs.on.appearance.normal),
            );
        }
        if refs.off.appearance.down.is_some() || refs.on.appearance.down.is_some() {
            let mut dict = appearance.alternate().streams();

            // Keep both states addressable even when only one has custom
            // artwork. Reuse its counterpart from /N (ISO 32000-1, Table 168).
            dict.pair(
                off_name,
                refs.off
                    .appearance
                    .down
                    .unwrap_or(refs.off.appearance.normal),
            )
            .pair(
                on_name,
                refs.on.appearance.down.unwrap_or(refs.on.appearance.normal),
            );
        }
    }
}
