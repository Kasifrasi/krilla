//! Properties shared by all widget annotations.
use super::*;
use crate::color::rgb;
use crate::error::KrillaError;
use pdf_writer::types::BorderType;

/// Where a widget appears. PDF/A requires [Self::Visible].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// Show on screen and print.
    #[default]
    Visible,
    /// Neither display nor print.
    Hidden,
    /// Display only on screen.
    ScreenOnly,
    /// Print without displaying on screen.
    PrintOnly,
}

/// Counterclockwise rotation relative to the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetRotation {
    /// No rotation.
    #[default]
    None,
    /// Rotate 90 degrees.
    Deg90,
    /// Rotate 180 degrees.
    Deg180,
    /// Rotate 270 degrees.
    Deg270,
}

/// Widget border line style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    /// Continuous outline.
    Solid,
    /// Three-point dashes with three-point gaps.
    Dashed,
    /// Line below the field.
    Underline,
}

/// A border inside the widget rectangle.
#[derive(Clone, Copy, Debug)]
pub struct WidgetBorder {
    /// Line width in points. Zero hides the border. A positive width must
    /// leave space inside the widget.
    pub width: f32,
    /// RGB line color.
    pub color: rgb::Color,
    /// Line style.
    pub style: BorderStyle,
}

impl WidgetBorder {
    /// Create a solid border.
    pub fn solid(width: f32, color: rgb::Color) -> Self {
        Self {
            width,
            color,
            style: BorderStyle::Solid,
        }
    }

    /// Set the line style.
    pub fn with_style(mut self, style: BorderStyle) -> Self {
        self.style = style;
        self
    }
}

/// Presentation of one widget, independent of the shared field value.
/// Generated normal appearances draw the frame and rotation. Custom streams
/// must supply matching artwork, including any rollover or pressed state.
#[derive(Clone, Copy, Debug, Default)]
pub struct WidgetStyle {
    /// Optional fill behind the content.
    pub background: Option<rgb::Color>,
    /// Optional border. Omitting it explicitly requests a zero-width
    /// border when a reader redraws the widget.
    pub border: Option<WidgetBorder>,
    /// Screen and print behavior.
    pub visibility: Visibility,
    /// Orientation relative to the page.
    pub rotation: WidgetRotation,
    /// Prevent moving, resizing or deleting the widget in supporting editors.
    /// This does not make the field value read-only.
    pub locked: bool,
}

impl WidgetStyle {
    /// Use the default widget presentation.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw a background behind the content.
    pub fn with_background(mut self, color: rgb::Color) -> Self {
        self.background = Some(color);
        self
    }
    /// Add a border.
    pub fn with_border(mut self, border: WidgetBorder) -> Self {
        self.border = Some(border);
        self
    }
    /// Set screen and print behavior.
    pub fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }
    /// Rotate the content inside the original bounds.
    pub fn with_rotation(mut self, rotation: WidgetRotation) -> Self {
        self.rotation = rotation;
        self
    }
    /// Request a position and size lock in PDF editors.
    pub fn with_locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    pub(crate) fn validate(self, rect: Rect) -> KrillaResult<()> {
        if let Some(border) = self.border {
            if !border.width.is_finite()
                || border.width < 0.0
                || 2.0 * border.width >= rect.width().min(rect.height())
            {
                return Err(KrillaError::InvalidWidget("invalid border width"));
            }
        }
        Ok(())
    }

    pub(crate) fn visible_border(self) -> Option<WidgetBorder> {
        self.border.filter(|b| b.width > 0.0)
    }

    pub(super) fn write(
        self,
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        captions: Option<&options::Captions>,
    ) {
        let border = self.visible_border();
        if self.rotation != WidgetRotation::None
            || self.background.is_some()
            || border.is_some()
            || captions.is_some()
        {
            let mut mk = annotation.appearance_characteristics();
            if let Some(captions) = captions {
                if let Some(icons) = &captions.icons {
                    icons.write(&mut mk);
                }
                if let Some(text) = &captions.normal {
                    mk.normal_caption(TextStr(text));
                }
                if let Some(text) = &captions.rollover {
                    mk.rollover_caption(TextStr(text));
                }
                if let Some(text) = &captions.alternate {
                    mk.alternate_caption(TextStr(text));
                }
            }
            match self.rotation {
                WidgetRotation::None => {}
                WidgetRotation::Deg90 => {
                    mk.rotate(90);
                }
                WidgetRotation::Deg180 => {
                    mk.rotate(180);
                }
                WidgetRotation::Deg270 => {
                    mk.rotate(270);
                }
            }
            if let Some(color) = self.background {
                let [r, g, b] = color.to_pdf_color();
                mk.background_color_rgb(r, g, b);
            }
            if let Some(border) = border {
                let [r, g, b] = border.color.to_pdf_color();
                mk.border_color_rgb(r, g, b);
            }
        }
        if let Some(border) = border {
            let mut bs = annotation.border_style();
            bs.width(border.width).style(match border.style {
                BorderStyle::Solid => BorderType::Solid,
                BorderStyle::Dashed => BorderType::Dashed,
                BorderStyle::Underline => BorderType::Underline,
            });
            if border.style == BorderStyle::Dashed {
                bs.dashes([3., 3.]);
            }
        } else {
            // ISO 32000-1 §12.5.4 defaults to one point if /BS and /Border
            // are both absent. Match the borderless initial appearance.
            annotation.border_style().width(0.);
        }
    }
}
