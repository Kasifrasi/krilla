//! Shared field styling and size selection for the initial appearance.

use unicode_segmentation::UnicodeSegmentation;

use super::{multiline_layout, Automatic, Content, Layout, TextWidgetStyle};
use crate::annotation::{SimpleAppearanceStream, WidgetAnnotation};
use crate::color::rgb;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::form::kind::{ComboBox, ListBox, Text};
use crate::form::variable_text::{
    FormFont, TextAlignment, VariableAppearance, VariableAppearanceData, VariableText,
};
use crate::form::{rich_text, FieldKind, FormField};
use crate::geom::Rect;
use crate::stream::Stream;
use crate::text::Font;

/// Size of editable text and its initial appearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontSize {
    /// Fit each initial appearance separately. Readers choose their own size
    /// while editing and may save a different size when updating the appearance.
    Auto,
    /// Use a positive number of points.
    Fixed(f32),
}

/// Reusable settings for both the editing font and automatic appearances.
/// The font must meet the requirements of [FormFont::Embedded].
#[derive(Clone, Debug)]
pub struct TextFieldStyle {
    font: Font,
    size: FontSize,
    color: rgb::Color,
    alignment: TextAlignment,
}

impl TextFieldStyle {
    /// Create a left-aligned style with black text.
    pub fn new(font: Font, size: FontSize) -> KrillaResult<Self> {
        if let FontSize::Fixed(value) = size {
            if !value.is_finite() || value <= 0.0 {
                return Err(InvalidTextAppearance("invalid fixed font size"));
            }
        }
        Ok(Self {
            font,
            size,
            color: rgb::Color::new(0, 0, 0),
            alignment: TextAlignment::Left,
        })
    }

    /// Set the horizontal text alignment.
    pub fn with_alignment(mut self, alignment: TextAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Set the text color for drawing and editing.
    pub fn with_color(mut self, color: rgb::Color) -> Self {
        self.color = color;
        self
    }

    fn appearance(&self) -> VariableAppearance {
        VariableAppearance {
            font: FormFont::Embedded(self.font.clone()),
            font_size: match self.size {
                FontSize::Auto => 0.0,
                FontSize::Fixed(size) => size,
            },
            paint: Some(self.color.into()),
            ..Default::default()
        }
    }
}

macro_rules! styled_field {
    ($kind:ty) => {
        impl FormField<$kind> {
            /// Set the editing appearance and alignment used by styled widgets.
            pub fn set_text_style(&mut self, style: &TextFieldStyle) {
                self.set_appearance(style.appearance());
                self.set_text_alignment(style.alignment);
            }

            /// Use the same text settings across multiple fields.
            pub fn with_text_style(mut self, style: &TextFieldStyle) -> Self {
                self.set_text_style(style);
                self
            }

            /// Draw with the field's final editing style. Requires an embedded font.
            /// By default, a single styled widget shares its
            /// PDF dictionary with the terminal field. Multiple widgets retain
            /// separate annotations and a common field value.
            /// Use [Self::new_widget_auto] to supply a separate drawing style.
            pub fn new_widget_styled(
                &self,
                rect: Rect,
            ) -> WidgetAnnotation<SimpleAppearanceStream> {
                let mut widget = self.new_widget(rect, Stream::empty());
                widget.auto_style = Some(Automatic::Inherit);
                widget
            }
        }
    };
}

styled_field!(Text);
styled_field!(ComboBox);
styled_field!(ListBox);

pub(super) fn inherit(field: &FieldKind) -> KrillaResult<Automatic> {
    let variable: &VariableText = match field {
        FieldKind::Text(f) => &f.kind.variable_text,
        FieldKind::ComboBox(f) => &f.kind.variable_text,
        FieldKind::ListBox(f) => &f.kind.variable_text,
        _ => return Err(InvalidTextAppearance("expected a variable text field")),
    };
    let VariableAppearanceData::Value(appearance) = &variable.appearance else {
        return Err(InvalidTextAppearance(
            "expected an unresolved editing style",
        ));
    };
    let FormFont::Embedded(font) = &appearance.font else {
        return Err(InvalidTextAppearance(
            "styled widgets require an embedded editing font",
        ));
    };
    let mut style = TextWidgetStyle::new(font.clone(), appearance.font_size);
    if let Some(paint) = &appearance.paint {
        style.fill.paint = paint.clone();
    }
    style.fill.opacity = appearance.opacity;
    Ok(Automatic::Text(Box::new(style)))
}

fn advance(font: &Layout<'_>, text: &str) -> f32 {
    font.shape(text).iter().map(|run| run.width(1.0)).sum()
}

// PDFBox's AppearanceGeneratorHelper uses the cap height and descent for
// single lines, and whole point sizes from 4 to 12 for paragraphs.
pub(super) fn fit(font: &Layout<'_>, content: &Content<'_>, clip: Rect) -> f32 {
    let em = font.em;
    let height = font.fit_height;
    let max_height = clip.height() * em
        / if height > 0.0 {
            height
        } else {
            font.bbox_height
        };
    let width = match content {
        Content::Text(text, true, _) => {
            let text = text.replace("\r\n", "\n").replace('\t', " ");
            let rich = font.has_rich_metrics();
            let leading = font.bbox_height.max(font.ascent - font.descent) / em;
            for points in (5..=12).rev() {
                let size = points as f32;
                let height = if rich {
                    let (top, bottom) = font.extents(size);
                    (font.bbox_height / em * size).max(top - bottom)
                } else {
                    leading * size
                };
                if height > clip.height() {
                    continue;
                }
                let Ok(flow) = multiline_layout(&text, font, size, clip, height) else {
                    continue;
                };
                if flow.height <= clip.height()
                    && flow.lines.iter().zip(&flow.positions).all(|(line, pos)| {
                        line.iter().map(|run| run.width(size)).sum::<f32>() <= pos.width
                    })
                {
                    return size;
                }
            }
            return 4.0;
        }
        Content::Text(text, false, _) if font.has_rich_metrics() => {
            // Fixed-size spans and baseline shifts are absolute offsets. Measure
            // once, then solve for the part that still scales with the field.
            let (mut fixed, mut scalable) = (0., 0.);
            for run in font.shape(text) {
                if run.style.size.is_some() {
                    fixed += run.width(1.);
                } else if matches!(run.style.spacing, Some(rich_text::Spacing::Em(_))) {
                    scalable += run.width(1.);
                } else {
                    fixed += run.tracking(1.);
                    scalable += run.advance(1.);
                }
            }
            let mut high = max_height / font.inherited_scale;
            if scalable > 0. {
                high = high.min((clip.width() - fixed) / scalable);
            }
            let mut low = 0.;
            for _ in 0..20 {
                let mid = (low + high) * 0.5;
                let (top, bottom) = font.extents(mid);
                if top - bottom <= clip.height() {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            return low.max(0.01);
        }
        Content::Text(text, false, _) | Content::Caption(text) => advance(font, text),
        Content::Comb(text, count) => {
            text.graphemes(true)
                .map(|s| advance(font, s))
                .fold(0.0, f32::max)
                * *count as f32
        }
        Content::List(list) => {
            let widest = list
                .options
                .iter()
                .map(|o| advance(font, o.label()))
                .fold(0.0, f32::max);
            return 12.0f32
                .min(clip.height() * em / (font.ascent - font.descent))
                .min(clip.width() / widest);
        }
    };
    if width > 0.0 {
        max_height.min(clip.width() / width)
    } else {
        max_height
    }
}
