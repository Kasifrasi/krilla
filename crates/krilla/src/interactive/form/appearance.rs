//! Automatic normal appearances for single-line text widgets.

use std::collections::HashMap;

use pdf_writer::{types::FieldFlags, Ref};

use super::{kind::Text, variable_text::TextAlignment, FieldKind, FieldTree, FormField, Node};
use crate::annotation::{
    AnnotationType, SimpleAppearanceStream, WidgetAnnotation, WidgetAnnotationKind,
};
use crate::chunk_container::ChunkContainer;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::geom::{PathBuilder, Point, Rect, Transform};
use crate::page::InternalPage;
use crate::paint::{Fill, FillRule};
use crate::serialize::SerializeContext;
use crate::stream::{Stream, StreamBuilder};
use crate::text::{shape::naive_shape, Font, Glyph, TextDirection};

/// Drawing settings for the initial appearance of a single-line text widget.
/// Set the field's variable appearance separately for subsequent edits in a viewer.
#[derive(Clone, Debug)]
pub struct TextWidgetStyle {
    /// Font used to shape and draw the initial value.
    pub font: Font,
    /// Fixed font size in points. Must be positive.
    pub font_size: f32,
    /// Text fill.
    pub fill: Fill,
    /// Space on each side of the text in points. Must leave a positive content area.
    pub inset: f32,
}

impl TextWidgetStyle {
    /// Use black text with a two-point inset.
    pub fn new(font: Font, font_size: f32) -> Self {
        Self {
            font,
            font_size,
            fill: Fill::default(),
            inset: 2.0,
        }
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
    /// Overflow is clipped. Multiline, password and comb fields need a custom stream.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        let mut widget = WidgetAnnotation::simple(rect, Stream::empty());
        widget.auto_style = Some(Box::new(style));
        widget
    }

    fn draw_appearance(
        &self,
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
        if text.contains(['\n', '\r']) {
            return Err(InvalidTextAppearance("unexpected line break"));
        }
        let TextWidgetStyle {
            font,
            font_size,
            fill,
            inset,
        } = style;
        let (w, h) = (rect.width(), rect.height());
        if !font_size.is_finite()
            || font_size <= 0.0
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
        let width: f32 = glyphs.iter().map(|g| g.x_advance(font_size)).sum();
        let x = match self.kind.variable_text.text_alignment {
            TextAlignment::Left => inset,
            TextAlignment::Center => (w - width) * 0.5,
            TextAlignment::Right => w - inset - width,
        };
        let baseline =
            (h + (font.ascent() + font.descent()) / font.units_per_em() * font_size) * 0.5;
        if !width.is_finite() || !baseline.is_finite() || !x.is_finite() {
            return Err(InvalidTextAppearance("invalid text metrics"));
        }
        let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
        let mut surface = builder.surface_with_bbox(bbox);
        surface.start_variable_text();
        surface.push_clip_path(&path, &FillRule::NonZero);
        if !glyphs.is_empty() {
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

fn index_fields<'a>(nodes: &'a [Node], fields: &mut HashMap<Ref, &'a FormField<Text>>) {
    for node in nodes {
        match node {
            Node::Group(group) => index_fields(&group.fields, fields),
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
    tree: Option<&FieldTree>,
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
                if let Some(tree) = tree {
                    index_fields(&tree.fields, &mut index);
                }
                index
            });
            let field = widget
                .parent
                .and_then(|id| index.get(&id))
                .ok_or(InvalidTextAppearance("missing text field in field tree"))?;
            widget.set_normal_stream(field.draw_appearance(*style, widget.bounds(), sc, chunks)?);
        }
    }
    Ok(())
}
