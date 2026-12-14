//! Automatic normal appearances for form widgets.

mod comb;
mod toggle;
use super::kind::{ChoiceOption, ComboBox, ListBox};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) enum Automatic {
    Text(Box<TextWidgetStyle>),
    Toggle,
    Button(String, Box<TextWidgetStyle>),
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

/// Drawing settings for the initial appearance of a text widget.
/// Set the field's variable appearance separately for subsequent edits in a viewer.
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
    /// Pass [FontSize::Auto] or zero to fit single-line text, or a positive size in points.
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
    /// Comb fields require a positive maximum length. Each grapheme occupies
    /// one cell. Overlong values and incompatible flags fail at document finish.
    /// Comb widgets require PDF 1.5 or later. Password widgets must start empty.
    /// The viewer masks input. Nonempty values, defaults and display overrides
    /// are rejected to prevent disclosure or a spurious initial password.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        text_widget(rect, style)
    }

    fn draw_appearance(
        &self,
        style: TextWidgetStyle,
        rect: Rect,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Stream> {
        let text = self
            .kind
            .display_value
            .as_deref()
            .or(self.kind.value.as_deref())
            .unwrap_or_default();
        let multiline = self.flags.contains(FieldFlags::MULTILINE);
        let content = if self.flags.contains(FieldFlags::COMB) {
            if sc.serialize_settings().pdf_version() < crate::configure::PdfVersion::Pdf15 {
                return Err(InvalidTextAppearance(
                    "comb widgets require PDF 1.5 or later",
                ));
            }
            let cells = comb::validate(self)?;
            Content::Comb(text, cells)
        } else {
            // Masking /AP alone would leave the password in /V or /DV.
            // Some readers also interpret appearance text as the initial value.
            if self.flags.contains(FieldFlags::PASSWORD)
                && (!text.is_empty()
                    || self.kind.value.as_ref().is_some_and(|s| !s.is_empty())
                    || self
                        .kind
                        .default_value
                        .as_ref()
                        .is_some_and(|s| !s.is_empty()))
            {
                return Err(InvalidTextAppearance("password widgets must start empty"));
            }
            Content::Text(text, multiline)
        };
        style.draw(
            content,
            self.kind.variable_text.text_alignment,
            rect,
            sc,
            chunks,
        )
    }
}

impl FormField<super::kind::PushButton> {
    /// Create a button with a centered, single-line caption on a light background.
    /// A line break in the caption causes document finalization to fail.
    /// Rollover and pressed states can still be supplied manually.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        caption: String,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<crate::annotation::NamedAppearanceStream> {
        let mut widget = self.new_widget(rect, Stream::empty());
        widget.auto_style = Some(Automatic::Button(caption, Box::new(style)));
        widget
    }
}

impl FormField<ComboBox> {
    /// Display the selected label while keeping its export value in the form.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        text_widget(rect, style)
    }
}

impl FormField<ListBox> {
    /// Display options from the first row and highlight the selected indices.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        text_widget(rect, style)
    }
}

fn text_widget(rect: Rect, style: TextWidgetStyle) -> WidgetAnnotation<SimpleAppearanceStream> {
    let mut widget = WidgetAnnotation::simple(rect, Stream::empty());
    widget.auto_style = Some(Automatic::Text(Box::new(style)));
    widget
}

fn label(option: &ChoiceOption) -> &str {
    option.display_name.as_deref().unwrap_or(&option.value)
}

enum Content<'a> {
    Text(&'a str, bool),
    Comb(&'a str, usize),
    List(&'a ListBox),
    Caption(&'a str),
}

impl TextWidgetStyle {
    fn draw(
        self,
        content: Content<'_>,
        alignment: TextAlignment,
        rect: Rect,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Stream> {
        let multiline = matches!(content, Content::Text(_, true) | Content::List(_));
        let button = matches!(content, Content::Caption(_));
        let TextWidgetStyle {
            font,
            font_size,
            fill,
            inset,
        } = self;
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
        let auto = font_size == FontSize::Auto;
        let font_size = match font_size {
            FontSize::Auto => {
                let Content::Text(text, false) = content else {
                    return Err(InvalidTextAppearance(
                        "automatic sizing requires single-line text",
                    ));
                };
                let advance = naive_shape(text, font.clone(), TextDirection::Auto)
                    .iter()
                    .map(|g| g.x_advance(1.0))
                    .sum();
                fit_single_line(&font, advance, clip)
            }
            FontSize::Fixed(size) => size,
        };
        let line_height = (font.ascent() - font.descent()) / font.units_per_em() * font_size;
        let baseline = if multiline {
            inset + font.ascent() / font.units_per_em() * font_size
        } else if auto {
            let cap = font.cap_height().unwrap_or(font.ascent());
            let scale = font_size / font.units_per_em();
            ((h + cap * scale) * 0.5).min(clip.bottom() + font.descent() * scale)
        } else {
            (h + (font.ascent() + font.descent()) / font.units_per_em() * font_size) * 0.5
        };
        if !line_height.is_finite() || line_height <= 0.0 || !baseline.is_finite() {
            return Err(InvalidTextAppearance("invalid text metrics"));
        }
        let normalized;
        let limit = (clip.height() / line_height).ceil() as usize;
        let mut highlights = Vec::new();
        let mut cells = None;
        let lines = match content {
            Content::Comb(text, count) => {
                let characters: Vec<_> = text.graphemes(true).collect();
                cells = Some(comb::layout(count, characters.len(), alignment, bbox)?);
                characters
            }
            Content::List(list) => {
                if list
                    .value
                    .iter()
                    .chain(&list.default_value)
                    .any(|&i| i >= list.options.len())
                {
                    return Err(InvalidTextAppearance("invalid list option index"));
                }
                for &i in list.value.iter().take_while(|&&i| i < limit) {
                    let row = Rect::from_xywh(
                        inset,
                        inset + i as f32 * line_height,
                        clip.width(),
                        line_height,
                    )
                    .ok_or(InvalidTextAppearance("invalid list row"))?;
                    let mut path = PathBuilder::new();
                    path.push_rect(row);
                    highlights.push(
                        path.finish()
                            .ok_or(InvalidTextAppearance("empty list row"))?,
                    );
                }
                list.options.iter().take(limit).map(label).collect()
            }
            Content::Text(text, true) => {
                normalized = text.replace("\r\n", "\n").replace('\t', " ");
                let mut lines = Vec::new();
                for paragraph in normalized.split(HARD_BREAKS) {
                    if lines.len() >= limit {
                        break;
                    }
                    wrap(paragraph, &font, font_size, clip.width(), limit, &mut lines);
                }
                lines
            }
            Content::Text(text, false) | Content::Caption(text) => vec![text],
        };
        let mut runs = Vec::new();
        for (i, line) in lines.into_iter().enumerate() {
            if line.contains(HARD_BREAKS) {
                return Err(InvalidTextAppearance("unexpected line break"));
            }
            if line.is_empty() {
                continue;
            }
            let glyphs = naive_shape(line, font.clone(), TextDirection::Auto);
            let width: f32 = glyphs.iter().map(|g| g.x_advance(font_size)).sum();
            let (x, y) = if let Some(cells) = &cells {
                let cell = cells[i];
                (cell.left() + (cell.width() - width) * 0.5, baseline)
            } else {
                let x = match alignment {
                    TextAlignment::Left => inset,
                    TextAlignment::Center => (w - width) * 0.5,
                    TextAlignment::Right => w - inset - width,
                };
                (x, baseline + i as f32 * line_height)
            };
            if !width.is_finite() || !x.is_finite() || !y.is_finite() {
                return Err(InvalidTextAppearance("invalid text metrics"));
            }
            runs.push((Point::from_xy(x, y), glyphs, line));
        }
        let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
        let mut surface = builder.surface_with_bbox(bbox);
        if button {
            let mut background = PathBuilder::new();
            background.push_rect(bbox);
            surface.set_fill(Some(Fill {
                paint: crate::color::rgb::Color::new(222, 229, 238).into(),
                ..Fill::default()
            }));
            surface.draw_path(&background.finish().unwrap());
        } else {
            surface.start_variable_text();
        }
        surface.push_clip_path(&path, &FillRule::NonZero);
        if !highlights.is_empty() {
            surface.set_fill(Some(Fill {
                paint: crate::color::rgb::Color::new(185, 215, 250).into(),
                ..Fill::default()
            }));
            for highlight in highlights {
                surface.draw_path(&highlight);
            }
        }
        surface.set_fill(Some(fill));
        for (i, (pos, glyphs, line)) in runs.into_iter().enumerate() {
            if let Some(cells) = &cells {
                let mut cell = PathBuilder::new();
                cell.push_rect(cells[i]);
                surface.push_clip_path(&cell.finish().unwrap(), &FillRule::NonZero);
            }
            surface.draw_glyphs(pos, &glyphs, font.clone(), line, font_size, false);
            if cells.is_some() {
                surface.pop();
            }
        }
        surface.pop();
        if !button {
            surface.end_variable_text();
        }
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
    if text.is_empty() {
        lines.push(text);
        return;
    }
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
                    FieldKind::PushButton(f) => f.identifier,
                    FieldKind::ListBox(f) => f.identifier,
                    FieldKind::ComboBox(f) => f.identifier,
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
                WidgetAnnotationKind::Named(w) => (w.parent, w.auto_style.take()),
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
                    WidgetAnnotationKind::Named(w),
                    Automatic::Button(caption, style),
                    FieldKind::PushButton(_),
                ) => {
                    w.set_normal_stream(style.draw(
                        Content::Caption(&caption),
                        TextAlignment::Center,
                        rect,
                        sc,
                        chunks,
                    )?);
                }
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::Text(field),
                ) => w.set_normal_stream(field.draw_appearance(*style, rect, sc, chunks)?),
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::ListBox(field),
                ) => {
                    w.set_normal_stream(style.draw(
                        Content::List(&field.kind),
                        field.kind.variable_text.text_alignment,
                        rect,
                        sc,
                        chunks,
                    )?);
                }
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::ComboBox(field),
                ) => {
                    let combo = &field.kind;
                    if combo
                        .default_value
                        .is_some_and(|i| i >= combo.options.len())
                    {
                        return Err(InvalidTextAppearance("invalid default combo option index"));
                    }
                    let text = match combo.value {
                        Some(i) => label(
                            combo
                                .options
                                .get(i)
                                .ok_or(InvalidTextAppearance("invalid combo option index"))?,
                        ),
                        None => "",
                    };
                    w.set_normal_stream(style.draw(
                        Content::Text(text, false),
                        combo.variable_text.text_alignment,
                        rect,
                        sc,
                        chunks,
                    )?);
                }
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
