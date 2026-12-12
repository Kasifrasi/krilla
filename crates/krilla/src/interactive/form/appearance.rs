//! Automatic normal appearances for form widgets.

mod comb;
mod frame;
use frame::Frame;
mod style;
mod toggle;
use super::kind::{ChoiceOption, ComboBox, ListBox};
pub use style::{FontSize, TextFieldStyle};
pub use toggle::ToggleSymbol;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) enum Automatic {
    Text(Box<TextWidgetStyle>),
    Inherit,
    Toggle(ToggleSymbol),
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

/// Drawing settings for the initial appearance of a text widget.
/// Set the field's variable appearance separately for subsequent edits in a viewer.
#[derive(Clone, Debug)]
pub struct TextWidgetStyle {
    /// Font used to shape and draw the initial value.
    pub font: Font,
    /// Font size in points. Zero fits the widget automatically.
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
        inherit: bool,
        frame: Frame,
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
            inherit && !self.flags.contains(FieldFlags::PASSWORD),
            frame,
            sc,
            chunks,
        )
    }
}

impl FormField<super::kind::PushButton> {
    /// Create a button with a centered caption on a light background.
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
    /// Draw a drop-down button in automatic normal appearances (off by default).
    ///
    /// The button reserves space on the right and may also appear in print.
    /// Viewers may replace this appearance when editing the field.
    pub fn with_dropdown_button(mut self, enabled: bool) -> Self {
        self.kind.dropdown_button = enabled;
        self
    }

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
    /// Display options from the configured top row and highlight the selected indices.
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

enum Content<'a> {
    Text(&'a str, bool),
    Comb(&'a str, usize),
    List(&'a ListBox),
    Caption(&'a str),
    Dropdown(&'a str),
}

impl TextWidgetStyle {
    fn draw(
        self,
        content: Content<'_>,
        alignment: TextAlignment,
        inherit: bool,
        frame: Frame,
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
        let bbox = frame.local;
        let (w, h) = (bbox.width(), bbox.height());
        if !font_size.is_finite() || font_size < 0.0 || !inset.is_finite() || inset < 0.0 {
            return Err(InvalidTextAppearance(
                "invalid font size, inset or widget dimensions",
            ));
        }
        let inset = inset.max(frame.border_width());
        if 2.0 * inset >= w.min(h) {
            return Err(InvalidTextAppearance("empty content area"));
        }
        // Keep at least half the usable width for the selected label.
        let dropdown = if matches!(content, Content::Dropdown(_)) {
            13.0_f32
                .min(w * 0.5 - inset)
                .min(h - 2.0 * frame.border_width())
        } else {
            0.0
        };
        let w = w - dropdown;
        let clip = Rect::from_ltrb(inset, inset, w - inset, h - inset)
            .ok_or(InvalidTextAppearance("invalid content area"))?;
        let auto = font_size == 0.0;
        let font_size = if auto {
            style::fit(&font, &content, clip)
        } else {
            font_size
        };
        let mut path = PathBuilder::new();
        path.push_rect(clip);
        let path = path
            .finish()
            .ok_or(InvalidTextAppearance("empty clip path"))?;
        let mut line_height = (font.ascent() - font.descent()) / font.units_per_em() * font_size;
        if auto && matches!(content, Content::Text(_, true)) {
            line_height = line_height.max(font.bbox().height() / font.units_per_em() * font_size);
        }
        let baseline = if multiline {
            inset + font.ascent() / font.units_per_em() * font_size
        } else if auto {
            let cap = font.cap_height().unwrap_or(font.ascent());
            (h + cap / font.units_per_em() * font_size) * 0.5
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
                for i in list
                    .value
                    .iter()
                    .filter_map(|i| i.checked_sub(list.top_index))
                    .take_while(|&i| i < limit)
                {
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
                list.options
                    .iter()
                    .skip(list.top_index)
                    .take(limit)
                    .map(ChoiceOption::label)
                    .collect()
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
            Content::Text(text, false) | Content::Caption(text) | Content::Dropdown(text) => {
                vec![text]
            }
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
        let mut surface = builder.surface_with_bbox(frame.bounds);
        frame.start(&mut surface, button);
        if dropdown > 0.0 {
            frame.dropdown(&mut surface, dropdown);
        }
        if !button {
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
        if inherit {
            surface.set_widget_text(&font, font_size, &fill, runs.is_empty());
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
        frame.end(&mut surface);
        surface.finish();
        let mut stream = builder.finish();
        // Ink outside the clip must not expand the Form XObject and rescale the widget.
        stream.bbox = frame.bounds;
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
            let inherit = matches!(style, Automatic::Inherit);
            let style = match style {
                Automatic::Inherit => style::inherit(field)?,
                style => style,
            };
            let frame = Frame::new(widget.rect(), widget.style())?;
            match (widget, style, field) {
                (
                    WidgetAnnotationKind::Named(w),
                    Automatic::Button(caption, style),
                    FieldKind::PushButton(_),
                ) => {
                    w.set_normal_stream(style.draw(
                        Content::Caption(&caption),
                        TextAlignment::Center,
                        false,
                        frame,
                        sc,
                        chunks,
                    )?);
                }
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::Text(field),
                ) => {
                    w.set_normal_stream(field.draw_appearance(*style, inherit, frame, sc, chunks)?)
                }
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::ListBox(field),
                ) => {
                    w.set_normal_stream(style.draw(
                        Content::List(&field.kind),
                        field.kind.variable_text.text_alignment,
                        inherit,
                        frame,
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
                    let text = combo
                        .custom_value
                        .as_deref()
                        .unwrap_or_else(|| combo.value.map_or("", |i| combo.options[i].label()));
                    w.set_normal_stream(style.draw(
                        if combo.dropdown_button {
                            Content::Dropdown(text)
                        } else {
                            Content::Text(text, false)
                        },
                        combo.variable_text.text_alignment,
                        inherit,
                        frame,
                        sc,
                        chunks,
                    )?);
                }
                (
                    WidgetAnnotationKind::DualState(w),
                    Automatic::Toggle(symbol),
                    FieldKind::Checkbox(_) | FieldKind::Radio(_),
                ) => {
                    let radio = matches!(field, FieldKind::Radio(_));
                    let off = toggle::draw(frame, radio, symbol, false, sc, chunks)?;
                    let on = toggle::draw(frame, radio, symbol, true, sc, chunks)?;
                    w.set_normal_streams(off, on);
                }
                _ => return Err(InvalidTextAppearance("widget and field type do not match")),
            }
        }
    }
    Ok(())
}
