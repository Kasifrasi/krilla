//! Automatic normal appearances for single-line text widgets.

use std::collections::HashMap;
use std::sync::Arc;

use pdf_writer::{types::FieldFlags, Ref};

use super::variable_text::{FormFont, TextAlignment, VariableAppearanceData};
use super::{kind::Text, FieldKind, FieldTree, FormField, Node};
use crate::annotation::{
    AnnotationType, SimpleAppearanceStream, WidgetAnnotation, WidgetAnnotationKind,
};
use crate::chunk_container::ChunkContainer;
use crate::color::{rgb, Color};
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::geom::{PathBuilder, Point, Rect, Transform};
use crate::page::InternalPage;
use crate::paint::{Fill, FillRule, InnerPaint, Paint};
use crate::serialize::SerializeContext;
use crate::stream::{Stream, StreamBuilder};
use crate::text::{shape::naive_shape, Font, Glyph, TextDirection};

/// Font size for text in a form widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontSize {
    /// Fit the final display text to each widget independently.
    Auto,
    /// Use a positive number of points.
    Fixed(f32),
}

impl From<f32> for FontSize {
    fn from(size: f32) -> Self {
        if size == 0.0 {
            Self::Auto
        } else {
            Self::Fixed(size)
        }
    }
}

/// Drawing settings for the initial appearance of a single-line text widget.
/// A single widget supplies its RGB or grayscale color for editing unless the
/// field specifies one. Widgets sharing a field share its editing color (black
/// by default). Set the editing font and size separately on the field.
#[derive(Clone, Debug)]
pub struct TextWidgetStyle {
    /// Font used to shape and draw the initial value.
    pub font: Font,
    /// Size of the initial appearance.
    pub font_size: FontSize,
    /// Text fill.
    pub fill: Fill,
    /// Space on each side of the text in points. Must leave a positive content area.
    pub inset: f32,
}

impl TextWidgetStyle {
    /// Use black text with a two-point inset.
    /// Pass [FontSize::Auto] or zero to fit the text, or a positive size in points.
    pub fn new(font: Font, font_size: impl Into<FontSize>) -> Self {
        Self {
            font,
            font_size: font_size.into(),
            fill: Fill::default(),
            inset: 2.0,
        }
    }
}

// As in PDFBox's AppearanceGeneratorHelper, reserve room for descenders
// below the cap height. Empty text is limited by height alone.
fn fit_single_line(font: &Font, advance: f32, clip: Rect) -> f32 {
    let height = font.cap_height().unwrap_or(font.ascent()) - font.descent();
    let height = if height > 0.0 {
        height
    } else {
        font.bbox().height()
    };
    let size = clip.height() * font.units_per_em() / height;
    if advance > 0.0 {
        size.min(clip.width() / advance)
    } else {
        size
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AutomaticText {
    owner: Arc<()>,
    style: TextWidgetStyle,
}

fn solid_rgb(paint: &Paint) -> Option<rgb::Color> {
    match &paint.0 {
        InnerPaint::Color(Color::Regular(color)) => color.as_rgb(),
        _ => None,
    }
}

impl FormField<Text> {
    /// Override the initial display string of automatic widgets without changing
    /// the stored value. Setting the field value again clears this override.
    pub fn set_display_value(&mut self, display: Option<String>) {
        self.kind.display_value = display;
    }

    /// Create a widget that draws the final field value when the document is finished.
    /// Uses the same single-font shaping as [Surface::draw_text](crate::surface::Surface::draw_text).
    /// Add this widget to the same field on the page. A different field will
    /// cause [Document::finish](crate::Document::finish) to return an error.
    /// Overflow is clipped. Multiline, password and comb fields need a custom stream.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        let mut widget = WidgetAnnotation::simple(rect, Stream::empty());
        widget.auto_style = Some(Box::new(AutomaticText {
            owner: self.kind.owner.clone(),
            style,
        }));
        widget
    }

    fn draw_appearance(
        &mut self,
        style: TextWidgetStyle,
        rect: Rect,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Stream> {
        if self
            .flags
            .intersects(FieldFlags::PASSWORD | FieldFlags::COMB | FieldFlags::MULTILINE)
        {
            return Err(InvalidTextAppearance(
                "expected a plain single-line text field",
            ));
        }
        let text = self
            .kind
            .display_value
            .as_deref()
            .or(self.kind.value.as_deref())
            .unwrap_or_default();
        if text.contains([
            '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
        ]) {
            return Err(InvalidTextAppearance("unexpected line break"));
        }
        let TextWidgetStyle {
            font,
            font_size,
            fill,
            inset,
        } = style;
        let (w, h) = (rect.width(), rect.height());
        if matches!(font_size, FontSize::Fixed(size) if !size.is_finite() || size <= 0.0)
            || !inset.is_finite()
            || inset < 0.0
            || w <= 2.0 * inset
            || h <= 2.0 * inset
        {
            return Err(InvalidTextAppearance(
                "invalid font size, inset or widget dimensions",
            ));
        }
        let bbox =
            Rect::from_xywh(0.0, 0.0, w, h).ok_or(InvalidTextAppearance("invalid bounds"))?;
        let clip = Rect::from_ltrb(inset, inset, w - inset, h - inset)
            .ok_or(InvalidTextAppearance("invalid content area"))?;
        let mut path = PathBuilder::new();
        path.push_rect(clip);
        let path = path
            .finish()
            .ok_or(InvalidTextAppearance("empty clip path"))?;
        let glyphs = naive_shape(text, font.clone(), TextDirection::Auto);
        let auto = font_size == FontSize::Auto;
        let font_size = match font_size {
            FontSize::Auto => {
                let advance = glyphs.iter().map(|g| g.x_advance(1.0)).sum();
                fit_single_line(&font, advance, clip)
            }
            FontSize::Fixed(size) => size,
        };
        if !font_size.is_finite() || font_size <= 0.0 {
            return Err(InvalidTextAppearance("invalid text metrics"));
        }
        let width: f32 = glyphs.iter().map(|g| g.x_advance(font_size)).sum();
        let x = match self.kind.variable_text.text_alignment {
            TextAlignment::Left => inset,
            TextAlignment::Center => (w - width) * 0.5,
            TextAlignment::Right => w - inset - width,
        };
        let baseline = if auto {
            let cap = font.cap_height().unwrap_or(font.ascent());
            let scale = font_size / font.units_per_em();
            ((h + cap * scale) * 0.5).min(clip.bottom() + font.descent() * scale)
        } else {
            (h + (font.ascent() + font.descent()) / font.units_per_em() * font_size) * 0.5
        };
        if !width.is_finite() || !baseline.is_finite() || !x.is_finite() {
            return Err(InvalidTextAppearance("invalid text metrics"));
        }
        let VariableAppearanceData::Value(edit) = &mut self.kind.variable_text.appearance else {
            return Err(InvalidTextAppearance(
                "editing appearance already serialized",
            ));
        };
        if !edit.font_size.is_finite()
            || edit.font_size < 0.0
            || edit
                .paint
                .as_ref()
                .is_some_and(|paint| !matches!(paint.0, InnerPaint::Color(_)))
        {
            return Err(InvalidTextAppearance("invalid editing size or color"));
        }
        let rgb = solid_rgb(&fill.paint);
        // A shared /DA must not depend on the order in which pages are written.
        let paint = edit
            .paint
            .get_or_insert_with(|| match (self.annotations.len(), rgb) {
                (1, Some(color)) => color.into(),
                _ => rgb::Color::black().into(),
            });
        let empty = glyphs.is_empty();
        let color = if empty { solid_rgb(paint) } else { rgb };
        let FormFont::Standard(edit_font) = edit.font;
        let size = if edit.font_size == 0.0 {
            font_size
        } else {
            edit.font_size
        };
        let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
        let mut surface = builder.surface_with_bbox(bbox);
        surface.start_variable_text();
        surface.push_clip_path(&path, &FillRule::NonZero);
        // Match ContentBuilder::get_color_space for variable text, even with no_device_cs.
        if let Some(rgb) = color {
            surface.set_widget_text(rgb, empty.then_some((edit_font, size)));
        }
        if !empty {
            surface.set_fill(Some(fill));
            surface.draw_glyphs(
                Point::from_xy(x, baseline),
                &glyphs,
                font,
                text,
                font_size,
                false,
            );
        }
        surface.pop();
        surface.end_variable_text();
        surface.finish();
        let mut stream = builder.finish();
        // Ink outside the clip must not expand the Form XObject and rescale the widget.
        stream.bbox = bbox;
        Ok(stream)
    }
}

fn index_fields<'a>(nodes: &'a mut [Node], fields: &mut HashMap<Ref, &'a mut FormField<Text>>) {
    for node in nodes {
        match node {
            Node::Group(group) => index_fields(&mut group.fields, fields),
            Node::Leaf(FieldKind::Text(field)) => {
                if let Some(id) = field.identifier {
                    fields.insert(id, field);
                }
            }
            _ => {}
        }
    }
}

// Delay rendering until the field values are final, but before page serialization
// registers the widget XObjects. Build the lookup only for automatic widgets.
pub(crate) fn prepare_widgets(
    mut tree: Option<&mut FieldTree>,
    pages: &mut [(Ref, InternalPage)],
    sc: &mut SerializeContext,
    chunks: &mut ChunkContainer,
) -> KrillaResult<()> {
    let mut fields = None;
    for (_, page) in pages {
        for annotation in &mut page.annotations {
            let AnnotationType::Widget(WidgetAnnotationKind::Simple(widget)) =
                &mut annotation.annotation_type
            else {
                continue;
            };
            let Some(style) = widget.auto_style.take() else {
                continue;
            };
            let index = fields.get_or_insert_with(|| {
                let mut index = HashMap::new();
                if let Some(tree) = tree.take() {
                    index_fields(&mut tree.fields, &mut index);
                }
                index
            });
            let field = widget
                .parent
                .and_then(|id| index.get_mut(&id))
                .ok_or(InvalidTextAppearance("missing text field in field tree"))?;
            if !Arc::ptr_eq(&field.kind.owner, &style.owner) {
                return Err(InvalidTextAppearance(
                    "widget belongs to another text field",
                ));
            }
            widget.set_normal_stream(field.draw_appearance(
                style.style,
                widget.bounds(),
                sc,
                chunks,
            )?);
        }
    }
    Ok(())
}
