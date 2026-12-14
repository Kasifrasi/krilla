//! Widget-specific interaction options and descriptions.
use super::*;
use crate::error::KrillaError;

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
    pub(super) icons: Option<Box<ButtonIcons>>,
    pub(super) highlight: WidgetHighlight,
    no_zoom: bool,
    no_rotate: bool,
    toggle_no_view: bool,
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

impl WidgetOptions {
    pub(super) fn write(
        &self,
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        sc: &mut SerializeContext,
        location: Option<Location>,
        style: WidgetStyle,
    ) -> KrillaResult<()> {
        let version = sc.serialize_settings().pdf_version();
        if self.toggle_no_view && version < PdfVersion::Pdf15 {
            return Err(KrillaError::InvalidWidget(
                "ToggleNoView requires PDF 1.5 or later",
            ));
        }
        if let Some(lang) = &self.lang {
            if version < PdfVersion::Pdf20 {
                return Err(KrillaError::InvalidWidget(
                    "widget language requires PDF 2.0",
                ));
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
        flags.set(AnnotationFlags::NO_ZOOM, self.no_zoom);
        flags.set(AnnotationFlags::NO_ROTATE, self.no_rotate);
        flags.set(AnnotationFlags::TOGGLE_NO_VIEW, self.toggle_no_view);
        annotation.flags(flags);
        style.write(annotation, self.captions.as_deref());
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

    /// Describe this individual annotation (`/Contents`). Set the shared field
    /// tooltip (`/TU`) separately with [FormField::with_alt_name](crate::form::FormField::with_alt_name).
    /// For PDF/UA-2 this description is required when the widget has no
    /// label or has additional actions. Merged widgets share their field's
    /// action dictionary.
    pub fn with_contents(mut self, contents: String) -> Self {
        self.options.contents = Some(contents);
        self
    }

    /// Specify the natural language of this annotation's text as a BCP 47
    /// language tag (`/Lang`, PDF 2.0).
    pub fn with_lang(mut self, lang: String) -> Self {
        self.options.lang = Some(lang.into());
        self
    }
}

impl WidgetAnnotation<NamedAppearanceStream> {
    fn captions_mut(&mut self) -> &mut Captions {
        self.options.captions.get_or_insert_with(Default::default)
    }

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
