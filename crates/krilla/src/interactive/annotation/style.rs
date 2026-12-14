//! Properties shared by all widget annotations.

use pdf_writer::types::BorderType;
use pdf_writer::{Name, TextStr};

use super::{WidgetAnnotation, WidgetOptions};
use crate::color::{rgb, Color, RegularColor};
use crate::error::{KrillaError, KrillaResult};
use crate::geom::Rect;
use crate::serialize::SerializeContext;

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
    /// Three-point dashes with three-point gaps by default.
    /// Override with [`WidgetAnnotation::with_border_dashes`].
    Dashed,
    /// Raised edge with a highlight on the top and left.
    Beveled,
    /// Recessed edge with a shadow on the top and left.
    Inset,
    /// Line below the field.
    Underline,
}

/// A border inside the widget rectangle.
#[derive(Clone, Copy, Debug)]
pub struct WidgetBorder {
    /// Line width in points. Zero hides the border. A positive width must
    /// leave space inside the widget. Raised and recessed borders use
    /// another line width on the inside for shading.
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

    pub(crate) fn inset(self) -> f32 {
        match self.style {
            BorderStyle::Beveled | BorderStyle::Inset => 2. * self.width,
            _ => self.width,
        }
    }
}

// Distinguish an absent override from an explicit empty color array.
#[derive(Clone, Copy, Default)]
pub(super) struct WidgetColors {
    background: Option<Option<RegularColor>>,
    border: Option<Option<RegularColor>>,
}

impl WidgetColors {
    fn resolve(self, style: WidgetStyle) -> Self {
        Self {
            background: self
                .background
                .or_else(|| style.background.map(|c| Some(c.into()))),
            border: self
                .border
                .or_else(|| style.visible_border().map(|b| Some(b.color.into()))),
        }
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
                || (border.width > 0.0 && 2.0 * border.inset() >= rect.width().min(rect.height()))
            {
                return Err(KrillaError::InvalidWidget("invalid border width"));
            }
        }
        Ok(())
    }

    pub(crate) fn visible_border(self) -> Option<WidgetBorder> {
        self.border.filter(|b| b.width > 0.0)
    }

    // ISO 32000-1 §§8.4.3.6 and 12.5.4. The border dash phase is always zero.
    fn dashes(self, custom: Option<&[f32]>) -> KrillaResult<Option<&[f32]>> {
        if !matches!(self.border, Some(b) if b.style == BorderStyle::Dashed) {
            if custom.is_some() {
                return Err(KrillaError::InvalidWidget(
                    "dash pattern requires a dashed border",
                ));
            }
            return Ok(None);
        }
        let pattern = custom.unwrap_or(&[3., 3.]);
        if pattern.iter().any(|d| !d.is_finite() || *d < 0.) || pattern.iter().all(|d| *d == 0.) {
            return Err(KrillaError::InvalidWidget("invalid border dash pattern"));
        }
        Ok(Some(pattern))
    }

    pub(super) fn write(
        self,
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        options: &WidgetOptions,
        sc: &mut SerializeContext,
    ) -> KrillaResult<()> {
        let captions = options.captions.as_deref();
        let dashes = self.dashes(options.dashes.as_deref())?;
        let border = self.visible_border();
        let colors = options.colors.resolve(self);
        if self.rotation != WidgetRotation::None
            || colors.background.is_some()
            || colors.border.is_some()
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
            // Table 189 distinguishes absence, no color, gray, RGB and CMYK.
            for (key, color) in [
                (Name(b"BG"), colors.background),
                (Name(b"BC"), colors.border),
            ] {
                if let Some(value) = color {
                    let mut components = mk.insert(key).array();
                    if let Some(color) = value {
                        // Check the color profile even for caller-supplied appearances.
                        if matches!(color, RegularColor::Cmyk(_)) {
                            color.color_space(sc);
                        }
                        components.items(Color::from(color).to_pdf_color());
                    }
                }
            }
        }
        if let Some(border) = border {
            let mut bs = annotation.border_style();
            bs.width(border.width).style(match border.style {
                BorderStyle::Solid => BorderType::Solid,
                BorderStyle::Dashed => BorderType::Dashed,
                BorderStyle::Beveled => BorderType::Beveled,
                BorderStyle::Inset => BorderType::Inset,
                BorderStyle::Underline => BorderType::Underline,
            });
            if let Some(pattern) = dashes {
                bs.dashes(pattern.iter().copied());
            }
        } else {
            // ISO 32000-1 §12.5.4 defaults to one point if /BS and /Border
            // are both absent. Match the borderless initial appearance.
            annotation.border_style().width(0.);
        }
        Ok(())
    }
}

impl<T> WidgetAnnotation<T> {
    /// Override the style's background with gray, RGB or CMYK. Pass [`None`]
    /// to request a transparent background even on push buttons.
    pub fn with_background_color(mut self, color: Option<RegularColor>) -> Self {
        self.options.colors.background = Some(color);
        self
    }

    /// Override the border color with gray, RGB or CMYK. Pass [`None`] to
    /// hide the border while retaining its width and inset.
    pub fn with_border_color(mut self, color: Option<RegularColor>) -> Self {
        self.options.colors.border = Some(color);
        self
    }

    /// Override the dash and gap lengths in points for a [`BorderStyle::Dashed`]
    /// border. The pattern repeats from phase zero. Lengths must be finite,
    /// nonnegative, and include at least one positive entry.
    pub fn with_border_dashes(mut self, pattern: impl Into<Box<[f32]>>) -> Self {
        self.options.dashes = Some(pattern.into());
        self
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn frame_background(&self) -> Option<Option<RegularColor>> {
        self.options.colors.resolve(self.style).background
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn frame_border_color(&self) -> Option<RegularColor> {
        self.options.colors.resolve(self.style).border.flatten()
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn border_dashes(&self) -> KrillaResult<Option<&[f32]>> {
        self.style.dashes(self.options.dashes.as_deref())
    }
}
