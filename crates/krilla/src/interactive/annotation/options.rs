//! Widget-specific interaction options and descriptions.

use pdf_writer::types::AnnotationFlags;
use pdf_writer::{Name, TextStr};

use super::{
    icons, style, Annotation, AnnotationType, ButtonIcons, DualStateAppearanceStream,
    HighlightEffect, LayerPolicy, NamedAppearanceStream, Visibility, WidgetAnnotation,
    WidgetAnnotationKind, WidgetLayer, WidgetStyle,
};
use crate::blend::BlendMode;
use crate::configure::{PdfVersion, ValidationError};
use crate::error::{KrillaError, KrillaResult};
use crate::metadata::{pdf_date, DateTime};
use crate::serialize::SerializeContext;
use crate::surface::Location;

/// How a widget reacts visually to a press (ISO 32000-1, Table 188).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetHighlight {
    /// Use push when a down appearance is present, otherwise the PDF default (invert).
    #[default]
    Auto,
    /// Suppress highlighting.
    None,
    /// Invert the contents of the widget rectangle.
    Invert,
    /// Invert the widget border.
    Outline,
    /// Show the down appearance, or simulate a depressed widget if absent.
    Push,
    /// PDF's alternative spelling of push. Prefer [Self::Push].
    Toggle,
}

impl WidgetHighlight {
    pub(super) fn write(self, annotation: &mut pdf_writer::writers::Annotation<'_>, down: bool) {
        let effect = match self {
            Self::Auto if !down => return,
            Self::Auto | Self::Push => HighlightEffect::Push,
            Self::None => HighlightEffect::None,
            Self::Invert => HighlightEffect::Invert,
            Self::Outline => HighlightEffect::Outline,
            Self::Toggle => {
                annotation.pair(Name(b"H"), Name(b"T"));
                return;
            }
        };
        annotation.highlight(effect);
    }
}

#[derive(Default)]
pub(super) struct WidgetOptions {
    pub(super) layers: Option<(Box<[WidgetLayer]>, LayerPolicy)>,
    pub(super) icons: Option<Box<ButtonIcons>>,
    pub(super) dashes: Option<Box<[f32]>>,
    pub(super) colors: style::WidgetColors,
    pub(super) highlight: WidgetHighlight,
    no_zoom: bool,
    no_rotate: bool,
    toggle_no_view: bool,
    locked_contents: bool,
    name: Option<Box<str>>,
    modified: Option<DateTime>,
    blend_mode: Option<BlendMode>,
    associated_files: Box<[String]>,
    pub(super) contents: Option<String>,
    lang: Option<Box<str>>,
    pub(super) captions: Option<Box<Captions>>,
}

#[derive(Default)]
pub(super) struct Captions {
    pub(super) icons: Option<Box<icons::RegisteredIcons>>,
    pub(super) normal: Option<String>,
    pub(super) rollover: Option<String>,
    pub(super) alternate: Option<String>,
}

impl Annotation {
    pub(crate) fn annotation_name(&self) -> Option<&str> {
        let options = match &self.annotation_type {
            AnnotationType::Link(_) => return None,
            AnnotationType::Widget(WidgetAnnotationKind::Simple(w)) => &w.options,
            AnnotationType::Widget(WidgetAnnotationKind::Named(w)) => &w.options,
            AnnotationType::Widget(WidgetAnnotationKind::DualState(w)) => &w.options,
        };
        options.name.as_deref()
    }
}

impl WidgetAnnotationKind {
    // ISO 14289-2 §§8.9.2.2 and 8.9.2.4.13. Hidden is distinct from
    // NoView, which our writer sets on print-only annotations.
    pub(crate) fn requires_ua2_artifact(&self) -> bool {
        let rect = self.rect();
        let toggle = match self {
            Self::Simple(w) => w.options.toggle_no_view,
            Self::Named(w) => w.options.toggle_no_view,
            Self::DualState(w) => w.options.toggle_no_view,
        };
        (rect.width() == 0. && rect.height() == 0.)
            || (self.style().visibility == Visibility::PrintOnly && !toggle)
    }
}

impl WidgetOptions {
    pub(super) fn write(
        &self,
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        sc: &mut SerializeContext,
        location: Option<Location>,
        style: WidgetStyle,
    ) -> KrillaResult<()> {
        let version = sc.serialize_settings().pdf_version();
        if let Some((layers, policy)) = &self.layers {
            policy.write(layers, annotation, sc)?;
        }
        if self.toggle_no_view && version < PdfVersion::Pdf15 {
            return Err(KrillaError::InvalidWidget(
                "ToggleNoView requires PDF 1.5 or later",
            ));
        }
        // LockedContents is a PDF 1.7 annotation flag (Table 165).
        // The /BM and /Lang entries below were added in PDF 2.0 Table 166.
        if self.locked_contents && version < PdfVersion::Pdf17 {
            return Err(KrillaError::InvalidWidget(
                "LockedContents requires PDF 1.7 or later",
            ));
        }
        if let Some(name) = &self.name {
            annotation.name(TextStr(name));
        }
        if let Some(date) = self.modified {
            annotation.modified(pdf_date(date));
        }
        if let Some(mode) = self.blend_mode {
            if version < PdfVersion::Pdf20 {
                return Err(KrillaError::InvalidWidget(
                    "widget blend mode requires PDF 2.0",
                ));
            }
            if mode != BlendMode::Normal {
                sc.register_validation_error(ValidationError::Transparency(location));
            }
            annotation.pair(Name(b"BM"), mode.to_pdf_name());
        }
        if !self.associated_files.is_empty() {
            if !sc.serialize_settings().supports_associated_files() {
                return Err(KrillaError::InvalidWidget(
                    "widget file associations require PDF 2.0 or PDF/A-3",
                ));
            }
            let mut files = annotation.insert(Name(b"AF")).array();
            for path in &self.associated_files {
                let file = sc.global_objects.embedded_files.get(path).ok_or(
                    KrillaError::InvalidWidget("widget refers to a file that was not embedded"),
                )?;
                files.item(*file);
            }
        }
        if let Some(lang) = &self.lang {
            if version < PdfVersion::Pdf20 {
                return Err(KrillaError::InvalidWidget(
                    "widget language requires PDF 2.0",
                ));
            }
            // Check subtag boundaries without requiring a language registry.
            if !lang.is_empty() {
                let first = lang.split('-').next().unwrap();
                if !first.bytes().all(|b| b.is_ascii_alphabetic())
                    || (first.len() == 1
                        && (!matches!(first, "i" | "I" | "x" | "X") || lang.len() == 1))
                    || lang.split('-').any(|part| {
                        !(1..=8).contains(&part.len())
                            || !part.bytes().all(|b| b.is_ascii_alphanumeric())
                    })
                {
                    return Err(KrillaError::InvalidWidget("invalid language subtag"));
                }
            }
            annotation.pair(Name(b"Lang"), TextStr(lang));
        }
        if self.toggle_no_view || style.visibility != Visibility::Visible {
            sc.register_validation_error(ValidationError::WidgetNotVisibleAndPrintable(location));
        }
        let mut flags = match style.visibility {
            Visibility::Visible => AnnotationFlags::PRINT,
            Visibility::ScreenOnly => AnnotationFlags::empty(),
            Visibility::PrintOnly => AnnotationFlags::PRINT | AnnotationFlags::NO_VIEW,
            Visibility::Hidden => AnnotationFlags::HIDDEN,
        };
        flags.set(AnnotationFlags::LOCKED, style.locked);
        flags.set(AnnotationFlags::LOCKED_CONTENTS, self.locked_contents);
        flags.set(AnnotationFlags::NO_ZOOM, self.no_zoom);
        flags.set(AnnotationFlags::NO_ROTATE, self.no_rotate);
        flags.set(AnnotationFlags::TOGGLE_NO_VIEW, self.toggle_no_view);
        annotation.flags(flags);
        style.write(annotation, self, sc)?;
        Ok(())
    }
}

impl<T> WidgetAnnotation<T> {
    /// Set the visual effect of pressing the widget. Explicit none, invert
    /// and outline override a supplied down appearance without removing it.
    pub fn with_highlight(mut self, highlight: WidgetHighlight) -> Self {
        self.options.highlight = highlight;
        self
    }

    /// Keep the widget's size fixed when zooming the page.
    pub fn with_no_zoom(mut self, no_zoom: bool) -> Self {
        self.options.no_zoom = no_zoom;
        self
    }

    /// Keep the widget upright when rotating the page. Rotation of content
    /// inside the widget is controlled separately by [WidgetStyle::with_rotation].
    pub fn with_no_rotate(mut self, no_rotate: bool) -> Self {
        self.options.no_rotate = no_rotate;
        self
    }

    /// Ask readers to invert the NoView flag on certain events such as
    /// hovering. Requires PDF 1.5 or later and is prohibited by PDF/A.
    pub fn with_toggle_no_view(mut self, toggle: bool) -> Self {
        self.options.toggle_no_view = toggle;
        self
    }

    /// Ask editors to lock this annotation's contents (`LockedContents`, PDF 1.7+).
    /// This is independent of [WidgetStyle::with_locked] and the field's read-only flag.
    pub fn with_locked_contents(mut self, locked: bool) -> Self {
        self.options.locked_contents = locked;
        self
    }

    /// Identify this placement with an annotation name (`/NM`). The name must
    /// be unique on its page and is independent of the shared field name.
    pub fn with_annotation_name(mut self, name: String) -> Self {
        self.options.name = Some(name.into());
        self
    }

    /// Specify when this individual annotation was last modified (`/M`).
    pub fn with_modification_date(mut self, date: DateTime) -> Self {
        self.options.modified = Some(date);
        self
    }

    /// Blend the widget's appearance with the underlying page (`/BM`, PDF 2.0).
    /// The default is [BlendMode::Normal].
    pub fn with_blend_mode(mut self, mode: BlendMode) -> Self {
        self.options.blend_mode = Some(mode);
        self
    }

    /// Associate embedded files with this widget (`/AF`, PDF 2.0 or PDF/A-3).
    /// Each path must match a file registered with [`Document::embed_file`](crate::Document::embed_file)
    /// before export. An empty list clears the widget's associations.
    pub fn with_associated_files(mut self, paths: Vec<String>) -> Self {
        self.options.associated_files = paths.into();
        self
    }

    /// Describe this individual annotation (`/Contents`). Set the shared field
    /// tooltip (`/TU`) separately with [FormField::with_alt_name](crate::form::FormField::with_alt_name).
    /// For PDF/UA-2 this description is required when the widget has no
    /// label or has additional actions. Merged widgets share their field's
    /// action dictionary. If the enclosing Form tag has alternate text,
    /// its value must match the description.
    pub fn with_contents(mut self, contents: String) -> Self {
        self.options.contents = Some(contents);
        self
    }

    /// Specify the natural language of this annotation's text as a BCP 47
    /// language tag (`/Lang`, PDF 2.0). Use an empty string for unknown
    /// language. Krilla checks basic subtag syntax. The author is responsible
    /// for the full tag, including registered subtags and their order.
    pub fn with_lang(mut self, lang: String) -> Self {
        self.options.lang = Some(lang.into());
        self
    }

    fn captions_mut(&mut self) -> &mut Captions {
        self.options.captions.get_or_insert_with(Default::default)
    }
}

impl WidgetAnnotation<DualStateAppearanceStream> {
    /// Set a checkbox or radio button's normal caption (`/MK/CA`). The
    /// caption leaves the on/off state names and their drawings unchanged.
    pub fn with_normal_caption(mut self, caption: String) -> Self {
        self.captions_mut().normal = Some(caption);
        self
    }
}

impl WidgetAnnotation<NamedAppearanceStream> {
    /// Set the pushbutton's normal caption (`/MK/CA`). Automatically drawn
    /// buttons use this text for the normal appearance too. Supply matching
    /// artwork yourself for custom appearance streams.
    pub fn with_normal_caption(mut self, caption: String) -> Self {
        self.captions_mut().normal = Some(caption);
        self
    }

    /// Describe the pushbutton's rollover appearance (`/MK/RC`). This does
    /// not draw a rollover stream.
    pub fn with_rollover_caption(mut self, caption: String) -> Self {
        self.captions_mut().rollover = Some(caption);
        self
    }

    /// Describe the pushbutton's pressed appearance (`/MK/AC`). This does
    /// not draw a down stream.
    pub fn with_alternate_caption(mut self, caption: String) -> Self {
        self.captions_mut().alternate = Some(caption);
        self
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn normal_caption(&self) -> Option<&str> {
        self.options.captions.as_ref()?.normal.as_deref()
    }
}
