//! Automatic normal appearances for form widgets.

mod toggle;

pub(crate) enum Automatic {
    Text(Box<TextWidgetStyle>),
    Toggle,
}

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

/// Drawing settings for the initial appearance of a text widget.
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
    /// Multiline widgets wrap at Unicode line breaks and split long runs at
    /// shaped cluster boundaries. Overflow is clipped to the inset area.
    /// Password and comb fields still need a custom stream.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        let mut widget = WidgetAnnotation::simple(rect, Stream::empty());
        widget.auto_style = Some(Automatic::Text(Box::new(style)));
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
            .intersects(FieldFlags::PASSWORD | FieldFlags::COMB)
        {
            return Err(InvalidTextAppearance("expected a plain text field"));
        }
        let text = self
            .kind
            .display_value
            .as_deref()
            .or(self.kind.value.as_deref())
            .unwrap_or_default();
        let multiline = self.flags.contains(FieldFlags::MULTILINE);
        if !multiline && text.contains(HARD_BREAKS) {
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
        let line_height = (font.ascent() - font.descent()) / font.units_per_em() * font_size;
        let baseline = if multiline {
            inset + font.ascent() / font.units_per_em() * font_size
        } else {
            (h + (font.ascent() + font.descent()) / font.units_per_em() * font_size) * 0.5
        };
        if !line_height.is_finite() || line_height <= 0.0 || !baseline.is_finite() {
            return Err(InvalidTextAppearance("invalid text metrics"));
        }
        let normalized;
        let lines = if multiline {
            normalized = text.replace("\r\n", "\n").replace('\t', " ");
            let mut lines = Vec::new();
            let limit = (clip.height() / line_height).ceil() as usize;
            for paragraph in normalized.split(HARD_BREAKS) {
                if lines.len() >= limit {
                    break;
                }
                wrap(paragraph, &font, font_size, clip.width(), limit, &mut lines);
            }
            lines
        } else {
            vec![text]
        };
        let mut runs = Vec::new();
        for (i, line) in lines.into_iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let glyphs = naive_shape(line, font.clone(), TextDirection::Auto);
            let width: f32 = glyphs.iter().map(|g| g.x_advance(font_size)).sum();
            let x = match self.kind.variable_text.text_alignment {
                TextAlignment::Left => inset,
                TextAlignment::Center => (w - width) * 0.5,
                TextAlignment::Right => w - inset - width,
            };
            let y = baseline + i as f32 * line_height;
            if !width.is_finite() || !x.is_finite() || !y.is_finite() {
                return Err(InvalidTextAppearance("invalid text metrics"));
            }
            runs.push((Point::from_xy(x, y), glyphs, line));
        }
        let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
        let mut surface = builder.surface_with_bbox(bbox);
        surface.start_variable_text();
        surface.push_clip_path(&path, &FillRule::NonZero);
        surface.set_fill(Some(fill));
        for (pos, glyphs, line) in runs {
            surface.draw_glyphs(pos, &glyphs, font.clone(), line, font_size, false);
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

const HARD_BREAKS: &[char] = &[
    '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

// Measure the paragraph once in logical order, then reshape each visible
// line so the new line boundaries participate in shaping.
fn wrap<'a>(
    text: &'a str,
    font: &Font,
    size: f32,
    width: f32,
    limit: usize,
    lines: &mut Vec<&'a str>,
) {
    let mut glyphs = naive_shape(text, font.clone(), TextDirection::Auto);
    glyphs.sort_by_key(|g| g.text_range().start);
    let mut breaks = unicode_linebreak::linebreaks(text).peekable();
    let mut start = 0;
    let mut used = 0.0;
    let mut last_break = None;
    for cluster in glyphs.chunk_by(|a, b| a.text_range() == b.text_range()) {
        let range = cluster[0].text_range();
        let advance: f32 = cluster.iter().map(|g| g.x_advance(size)).sum();
        let pos = range.start;
        while let Some(&(offset, _)) = breaks.peek() {
            if offset > pos {
                break;
            }
            if offset == pos {
                last_break = Some((pos, used));
            }
            breaks.next();
        }
        if used + advance > width && pos > start && !text[range].starts_with(' ') {
            let (end, consumed) = last_break.take().unwrap_or((pos, used));
            lines.push(text[start..end].trim_end_matches(' '));
            if lines.len() >= limit {
                return;
            }
            start = end;
            used -= consumed;
            // A word can exceed a whole line even after moving it.
            if used + advance > width && start < pos {
                lines.push(&text[start..pos]);
                if lines.len() >= limit {
                    return;
                }
                start = pos;
                used = 0.0;
            }
        }
        used += advance;
    }
    lines.push(text[start..].trim_end_matches(' '));
}

fn index_fields<'a>(nodes: &'a [Node], fields: &mut HashMap<Ref, &'a FieldKind>) {
    for node in nodes {
        match node {
            Node::Group(group) => index_fields(&group.fields, fields),
            Node::Leaf(field) => {
                let id = match field {
                    FieldKind::Text(f) => f.identifier,
                    FieldKind::Checkbox(f) => f.identifier,
                    FieldKind::Radio(f) => f.identifier,
                    _ => None,
                };
                if let Some(id) = id {
                    fields.insert(id, field);
                }
            }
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
            let AnnotationType::Widget(widget) = &mut annotation.annotation_type else {
                continue;
            };
            let (parent, style) = match widget {
                WidgetAnnotationKind::Simple(w) => (w.parent, w.auto_style.take()),
                WidgetAnnotationKind::DualState(w) => (w.parent, w.auto_style.take()),
                WidgetAnnotationKind::Named(_) => continue,
            };
            let Some(style) = style else {
                continue;
            };
            let index = fields.get_or_insert_with(|| {
                let mut index = HashMap::new();
                if let Some(tree) = tree {
                    index_fields(&tree.fields, &mut index);
                }
                index
            });
            let field = parent
                .and_then(|id| index.get(&id).copied())
                .ok_or(InvalidTextAppearance("missing field in field tree"))?;
            let rect = widget.rect();
            match (widget, style, field) {
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::Text(field),
                ) => w.set_normal_stream(field.draw_appearance(*style, rect, sc, chunks)?),
                (
                    WidgetAnnotationKind::DualState(w),
                    Automatic::Toggle,
                    FieldKind::Checkbox(_) | FieldKind::Radio(_),
                ) => {
                    let radio = matches!(field, FieldKind::Radio(_));
                    let off = toggle::draw(rect, radio, false, sc, chunks)?;
                    let on = toggle::draw(rect, radio, true, sc, chunks)?;
                    w.set_normal_streams(off, on);
                }
                _ => return Err(InvalidTextAppearance("widget and field type do not match")),
            }
        }
    }
    Ok(())
}
