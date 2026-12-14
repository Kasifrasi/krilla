//! Automatic normal appearances for form widgets.

mod comb;
mod frame;
mod layout;
mod overflow;
mod style;
mod toggle;
mod values;

use std::collections::HashMap;

use pdf_writer::{types::FieldFlags, Ref};
use unicode_bidi::ParagraphBidiInfo;

use frame::Frame;
use layout::{Layout, Run};

use super::kind::{ComboBox, ListBox, Text};
use super::{variable_text::TextAlignment, FieldKind, FieldTree, FormField, Node, HARD_BREAKS};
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
use crate::text::{Font, Glyph};

pub use style::{FontSize, TextFieldStyle};
pub use toggle::ToggleSymbol;
pub(crate) use values::ValueTrace;

pub(crate) enum Automatic {
    Text(Box<TextWidgetStyle>),
    Inherit,
    Toggle(ToggleSymbol),
    Button(Box<TextWidgetStyle>),
    Signature(String, Box<TextWidgetStyle>),
}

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
    /// The initial appearance uses bidirectional text layout and the
    /// [form fallback fonts](crate::Document::set_form_fallback_fonts).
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
        text_widget(self.new_widget(rect, Stream::empty()), style)
    }

    fn draw_appearance(
        &self,
        style: TextWidgetStyle,
        inherit: bool,
        frame: Frame,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Stream> {
        if self.kind.rich.is_some() {
            return Err(InvalidTextAppearance("rich text requires manual artwork"));
        }
        let text = self
            .kind
            .display_value
            .as_deref()
            .or(self.kind.value.as_deref())
            .unwrap_or_default();
        let multiline = self.flags.contains(FieldFlags::MULTILINE);
        let content = if self.flags.contains(FieldFlags::COMB) {
            // The common field check already verified the cell count and content.
            Content::Comb(text, self.kind.max_length.unwrap() as usize)
        } else {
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
    /// The caption is also written to the widget’s `/MK/CA` entry.
    /// Rollover and pressed states can still be supplied manually.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        caption: String,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<crate::annotation::NamedAppearanceStream> {
        let mut widget = self.new_widget(rect, Stream::empty());
        widget.auto_style = Some(Automatic::Button(Box::new(style)));
        widget.with_normal_caption(caption)
    }
}

impl FormField<super::kind::Signature> {
    /// Draw a centered placeholder on an unsigned signature widget.
    /// The label is static artwork. The field has no signature value.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        label: String,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        let mut widget = self.new_widget(rect, Stream::empty());
        widget.auto_style = Some(Automatic::Signature(label, Box::new(style)));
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
        text_widget(self.new_widget(rect, Stream::empty()), style)
    }
}

impl FormField<ListBox> {
    /// Display options from the configured top row and highlight the selected indices.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        text_widget(self.new_widget(rect, Stream::empty()), style)
    }
}

fn text_widget(
    mut widget: WidgetAnnotation<SimpleAppearanceStream>,
    style: TextWidgetStyle,
) -> WidgetAnnotation<SimpleAppearanceStream> {
    widget.auto_style = Some(Automatic::Text(Box::new(style)));
    widget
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
        inherit: bool,
        frame: Frame,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Stream> {
        let strict_fit = sc.global_objects.forms.strict_text_fit;
        let multiline = matches!(content, Content::Text(_, true) | Content::List(_));
        let button = matches!(content, Content::Caption(_));
        let TextWidgetStyle {
            font,
            font_size,
            fill,
            inset,
        } = self;
        if sc.global_objects.forms.strict_values
            && !button
            && (fill.opacity.get() == 0. || fill.paint.is_empty_gradient())
        {
            return Err(InvalidTextAppearance("invisible field value"));
        }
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
        let clip = Rect::from_ltrb(inset, inset, w - inset, h - inset)
            .ok_or(InvalidTextAppearance("invalid content area"))?;
        let version = sc.serialize_settings().pdf_version();
        let layout = Layout::new(
            &font,
            &sc.global_objects.forms.fallback_fonts,
            &content,
            version,
        );
        let auto = font_size == 0.0;
        let font_size = if auto {
            style::fit(&layout, &content, clip)
        } else {
            font_size
        };
        let mut path = PathBuilder::new();
        path.push_rect(clip);
        let path = path
            .finish()
            .ok_or(InvalidTextAppearance("empty clip path"))?;
        let mut line_height = (layout.ascent - layout.descent) / layout.em * font_size;
        if auto && matches!(content, Content::Text(_, true)) {
            line_height = line_height.max(layout.bbox_height / layout.em * font_size);
        }
        let baseline = if multiline {
            inset + layout.ascent / layout.em * font_size
        } else if auto {
            let cap = layout.cap;
            (h + cap / layout.em * font_size) * 0.5
        } else {
            (h + (layout.ascent + layout.descent) / layout.em * font_size) * 0.5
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
                let characters = layout::comb_cells(text);
                cells = Some(comb::layout(count, characters.len(), alignment, clip)?);
                characters.into_iter().map(|s| layout.shape(s)).collect()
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
                    .map(|option| layout.shape(option.label()))
                    .collect()
            }
            Content::Text(text, true) => {
                normalized = text.replace("\r\n", "\n").replace('\t', " ");
                let flow = multiline_layout(&normalized, &layout, font_size, clip, line_height);
                if strict_fit && overflow::exceeds(flow.height, clip.height()) {
                    return Err(InvalidTextAppearance(
                        "multiline text exceeds widget height",
                    ));
                }
                flow.lines
            }
            Content::Text(text, false) | Content::Caption(text) => vec![layout.shape(text)],
        };
        let mut runs = Vec::new();
        let mut rows = Vec::new();
        for (i, line) in lines.into_iter().enumerate() {
            if line.iter().any(|r| r.text.contains(HARD_BREAKS)) {
                return Err(InvalidTextAppearance("unexpected line break"));
            }
            if line.is_empty() {
                continue;
            }
            if (sc.global_objects.forms.strict_appearances || sc.global_objects.forms.strict_values)
                && line
                    .iter()
                    .flat_map(|run| &run.glyphs)
                    .any(|g| g.glyph_id().to_u32() == 0)
            {
                return Err(InvalidTextAppearance(
                    "drawing font produced a missing glyph",
                ));
            }
            let width: f32 = line.iter().map(|run| run.width(font_size)).sum();
            let (x, y) = if let Some(cells) = &cells {
                let cell = cells[i];
                (cell.left() + (cell.width() - width) * 0.5, baseline)
            } else {
                let x = inset
                    + match alignment {
                        TextAlignment::Left => 0.,
                        TextAlignment::Center => (clip.width() - width) * 0.5,
                        TextAlignment::Right => clip.width() - width,
                    };
                (x, baseline + i as f32 * line_height)
            };
            if !width.is_finite() || !x.is_finite() || !y.is_finite() {
                return Err(InvalidTextAppearance("invalid text metrics"));
            }
            if strict_fit {
                let bounds = cells.as_ref().map_or(clip, |c| c[i]);
                let available = bounds.width();
                // The last partially visible row of a scrollable list is
                // deliberately clipped. Still check its horizontal bounds.
                let partial = matches!(content, Content::List(_))
                    && i > 0
                    && (i + 1) as f32 * line_height > clip.height();
                if overflow::exceeds(width, available) {
                    return Err(InvalidTextAppearance("text exceeds available width"));
                }
                overflow::check_line(
                    &line,
                    x,
                    y,
                    font_size,
                    bounds,
                    partial,
                    multiline.then_some(&mut rows),
                )?;
            }
            runs.push((i, x, y, line));
        }
        overflow::check_overlap(rows)?;
        let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
        let mut surface = builder.surface_with_bbox(frame.bounds);
        frame.start(&mut surface, button);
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
        for (i, mut x, y, line) in runs {
            if let Some(cells) = &cells {
                let mut cell = PathBuilder::new();
                cell.push_rect(cells[i]);
                surface.push_clip_path(&cell.finish().unwrap(), &FillRule::NonZero);
            }
            for run in line {
                let width = run.width(font_size);
                let pos = Point::from_xy(x, y);
                surface.draw_glyphs(pos, &run.glyphs, run.font, run.text, font_size, false);
                x += width;
            }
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

#[derive(Default)]
struct Flow<'a> {
    lines: Vec<Vec<Run<'a>>>,
    height: f32,
}

// Resolve the same paragraph geometry during fitting and actual drawing.
// All offsets are relative to the first baseline inside the content box.
fn multiline_layout<'a>(
    text: &'a str,
    layout: &Layout<'_>,
    size: f32,
    clip: Rect,
    line_height: f32,
) -> Flow<'a> {
    let mut flow = Flow::default();
    let limit = (clip.height() / line_height).ceil() as usize + 1;
    for segment in text.split(HARD_BREAKS) {
        wrap(segment, layout, size, clip.width(), limit, &mut flow.lines);
        if flow.lines.len() >= limit {
            flow.lines.pop();
            flow.height = f32::INFINITY;
            return flow;
        }
    }
    flow.height = flow.lines.len() as f32 * line_height;
    flow
}

// Measure the paragraph once in logical order, then reshape each visible
// line so the new line boundaries participate in shaping.
fn wrap<'a>(
    text: &'a str,
    layout: &Layout<'_>,
    size: f32,
    width: f32,
    limit: usize,
    lines: &mut Vec<Vec<Run<'a>>>,
) {
    let paragraph = ParagraphBidiInfo::new(text, None);
    let mut glyphs = Vec::new();
    for run in layout.shape_line(&paragraph, 0..text.len()) {
        for mut glyph in run.glyphs {
            glyph.text_range.start += run.offset;
            glyph.text_range.end += run.offset;
            let advance = glyph.x_advance(size);
            glyphs.push((glyph.text_range(), advance));
        }
    }
    let push = |lines: &mut Vec<Vec<Run<'a>>>, start: usize, end: usize| {
        let line = text[start..end].trim_end_matches(' ');
        lines.push(layout.shape_line(&paragraph, start..start + line.len()));
    };
    glyphs.sort_by_key(|g| g.0.start);
    let mut breaks = unicode_linebreak::linebreaks(text).peekable();
    let mut start = 0;
    let mut used = 0.0;
    let mut last_break = None;
    for cluster in glyphs.chunk_by(|a, b| a.0 == b.0) {
        let range = cluster[0].0.clone();
        let advance: f32 = cluster.iter().map(|g| g.1).sum();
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
            push(lines, start, end);
            if lines.len() >= limit {
                return;
            }
            start = end;
            used -= consumed;
            // A word can exceed a whole line even after moving it.
            if used + advance > width && start < pos {
                push(lines, start, pos);
                if lines.len() >= limit {
                    return;
                }
                start = pos;
                used = 0.0;
            }
        }
        used += advance;
    }
    push(lines, start, text.len());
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
                    FieldKind::Signature(f) => f.identifier,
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
            let strict = sc.global_objects.forms.strict_values;
            if style.is_none() && !strict {
                continue;
            }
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
            if strict {
                values::check_value(widget, field, style.is_some())?;
            }
            let Some(style) = style else {
                continue;
            };
            let inherit = matches!(style, Automatic::Inherit);
            let style = match style {
                Automatic::Inherit => style::inherit(field)?,
                style => style,
            };
            let rect = widget.rect();
            match (widget, style, field) {
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Signature(label, style),
                    FieldKind::Signature(_),
                ) => {
                    let frame = Frame::new(rect, w)?;
                    w.set_normal_stream(style.draw(
                        Content::Caption(&label),
                        TextAlignment::Center,
                        false,
                        frame,
                        sc,
                        chunks,
                    )?);
                }
                (
                    WidgetAnnotationKind::Named(w),
                    Automatic::Button(style),
                    FieldKind::PushButton(_),
                ) => {
                    let frame = Frame::new(rect, w)?;
                    if w.has_icons() {
                        return Err(crate::error::KrillaError::InvalidWidget(
                            "button icons require a manual appearance",
                        ));
                    }
                    w.set_normal_stream(style.draw(
                        Content::Caption(w.normal_caption().unwrap_or_default()),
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
                    let frame = Frame::new(rect, w)?;
                    w.set_normal_stream(field.draw_appearance(*style, inherit, frame, sc, chunks)?)
                }
                (
                    WidgetAnnotationKind::Simple(w),
                    Automatic::Text(style),
                    FieldKind::ListBox(field),
                ) => {
                    let frame = Frame::new(rect, w)?;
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
                    let frame = Frame::new(rect, w)?;
                    let combo = &field.kind;
                    let text = combo.visible_value();
                    w.set_normal_stream(style.draw(
                        Content::Text(text, false),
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
                    let frame = Frame::new(rect, w)?;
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
