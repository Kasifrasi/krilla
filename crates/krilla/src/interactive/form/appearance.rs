//! Automatic normal appearances for form widgets.

mod comb;
mod frame;
mod layout;
use frame::Frame;
use layout::{Layout, Run};
use unicode_bidi::ParagraphBidiInfo;
mod style;
mod toggle;
use super::kind::{ComboBox, ListBox};
use super::rich_text::{self, RichTextStyle, TextDecoration};
pub use style::{FontSize, TextFieldStyle};
pub use toggle::ToggleSymbol;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) enum Automatic {
    Text(Box<TextWidgetStyle>),
    Inherit,
    Toggle(ToggleSymbol),
    Button(Box<TextWidgetStyle>),
    Signature(String, Box<TextWidgetStyle>),
}

use std::collections::HashMap;

use pdf_writer::{types::FieldFlags, Ref};

use super::{
    kind::Text, variable_text::TextAlignment, FieldKind, FieldTree, FormField, Node, HARD_BREAKS,
};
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
            Content::Text(
                text,
                multiline,
                self.kind.rich_spans.as_deref().unwrap_or_default(),
            )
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
    Text(&'a str, bool, &'a [rich_text::Span]),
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
        let multiline = matches!(content, Content::Text(_, true, _) | Content::List(_));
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
        let clip = Rect::from_ltrb(inset, inset, w - inset, h - inset)
            .ok_or(InvalidTextAppearance("invalid content area"))?;
        let version = sc.serialize_settings().pdf_version();
        if let Content::Text(_, _, spans) = &content {
            if spans
                .iter()
                .filter_map(|s| s.font.as_ref())
                .any(|f| !crate::text::cid::can_draw_fallback(f, version))
            {
                return Err(InvalidTextAppearance("rich text font cannot be embedded"));
            }
        }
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
        let rich = layout.has_rich_metrics().then(|| layout.extents(font_size));
        let mut line_height = rich.map_or_else(
            || (layout.ascent - layout.descent) / layout.em * font_size,
            |(top, bottom)| top - bottom,
        );
        if auto && matches!(content, Content::Text(_, true, _)) {
            line_height = line_height.max(layout.bbox_height / layout.em * font_size);
        }
        let baseline = if multiline {
            inset + rich.map_or(layout.ascent / layout.em * font_size, |(top, _)| top)
        } else if let Some((top, bottom)) = rich {
            (h + top + bottom) * 0.5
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
        let mut positions = Vec::new();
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
            Content::Text(text, true, _) => {
                normalized = text.replace("\r\n", "\n").replace('\t', " ");
                let flow = multiline_layout(&normalized, &layout, font_size, clip, line_height)?;
                positions = flow.positions;
                flow.lines
            }
            Content::Text(text, false, _) | Content::Caption(text) => vec![layout.shape(text)],
        };
        let mut runs = Vec::new();
        for (i, mut line) in lines.into_iter().enumerate() {
            if line.iter().any(|r| r.text.contains(HARD_BREAKS)) {
                return Err(InvalidTextAppearance("unexpected line break"));
            }
            if line.is_empty() {
                continue;
            }
            if sc.global_objects.forms.strict_appearances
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
            let position = positions.get(i);
            let (x, y) = if let Some(cells) = &cells {
                let cell = cells[i];
                (cell.left() + (cell.width() - width) * 0.5, baseline)
            } else {
                let (left, available, dy, align) = if let Some(pos) = position {
                    if pos.justify && pos.width > width {
                        justify(&mut line, font_size, pos.width - width);
                    }
                    (pos.left, pos.width, pos.y, pos.alignment)
                } else {
                    (
                        0.,
                        clip.width(),
                        i as f32 * line_height,
                        // Paragraph properties belong to the first logical
                        // span, which can be painted last in an RTL line.
                        layout.span_at(0).and_then(|span| span.style.alignment),
                    )
                };
                let x = inset
                    + left
                    + match align.unwrap_or(alignment) {
                        TextAlignment::Left => 0.,
                        TextAlignment::Center => (available - width) * 0.5,
                        TextAlignment::Right => available - width,
                    };
                (x, baseline + dy)
            };
            if !width.is_finite() || !x.is_finite() || !y.is_finite() {
                return Err(InvalidTextAppearance("invalid text metrics"));
            }
            runs.push((i, x, y, line));
        }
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
        // A single editing color inside every BT would override span colors.
        let styled = matches!(content, Content::Text(_, _, spans) if !spans.is_empty());
        if inherit && (!styled || runs.is_empty()) {
            surface.set_widget_text(&font, font_size, &fill, runs.is_empty());
        }
        surface.set_fill(Some(fill.clone()));
        let mut current_color = None;
        for (i, mut x, y, line) in runs {
            if let Some(cells) = &cells {
                let mut cell = PathBuilder::new();
                cell.push_rect(cells[i]);
                surface.push_clip_path(&cell.finish().unwrap(), &FillRule::NonZero);
            }
            for mut run in line {
                run.apply_tracking(font_size);
                if !run.width(font_size).is_finite() {
                    return Err(InvalidTextAppearance("invalid rich text spacing"));
                }
                if current_color != run.style.color {
                    current_color = run.style.color;
                    let mut styled = fill.clone();
                    if let Some(color) = current_color {
                        styled.paint = color.into();
                    }
                    surface.set_fill(Some(styled));
                }
                let y = y - run.style.shift.map_or(0., |v| v.get());
                let pos = Point::from_xy(x, y);
                let width = run.width(font_size);
                let font_size = run.size(font_size);
                if let Some(line) = run.style.decoration {
                    let shift = match line {
                        TextDecoration::Underline => 0.1,
                        TextDecoration::LineThrough => -0.3,
                    };
                    if let Some(rect) =
                        Rect::from_xywh(x, y + shift * font_size, width, font_size * 0.05)
                    {
                        let mut path = PathBuilder::new();
                        path.push_rect(rect);
                        if let Some(path) = path.finish() {
                            surface.draw_path(&path);
                        }
                    }
                }
                x += width;
                surface.draw_glyphs(pos, &run.glyphs, run.font, run.text, font_size, false);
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

struct LinePosition {
    left: f32,
    width: f32,
    y: f32,
    alignment: Option<TextAlignment>,
    justify: bool,
}

#[derive(Default)]
struct Flow<'a> {
    lines: Vec<Vec<Run<'a>>>,
    positions: Vec<LinePosition>,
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
) -> KrillaResult<Flow<'a>> {
    let mut flow = Flow::default();
    let mut offset = 0;
    let mut style = RichTextStyle::default();
    let mut continuation = false;
    let mut y = 0.;
    for segment in text.split(HARD_BREAKS) {
        if !continuation {
            style = layout.span_at(offset).map(|s| s.style).unwrap_or_default();
            y += style.paragraph.margins[0].get();
        }
        let p = style.paragraph;
        let [_, right, bottom, left] = p.margins.map(|n| n.get());
        let indent = if continuation { 0. } else { p.indent.get() };
        let available = clip.width() - left - right;
        if available <= 0. || available <= indent || left + indent < 0. {
            return Err(InvalidTextAppearance(
                "rich text margins or indent exceed widget",
            ));
        }
        let step = p.leading.map_or(line_height, |n| n.get());
        let start = flow.lines.len();
        if y >= clip.height() {
            flow.height = f32::INFINITY;
            break;
        }
        let remaining = ((clip.height() - y) / step).ceil() as usize;
        let limit = start.saturating_add(remaining).saturating_add(1);
        wrap(
            segment,
            offset,
            layout,
            size,
            [available - indent, available],
            limit,
            &mut flow.lines,
        );
        let end = offset + segment.len();
        let soft = layout
            .span_at(end)
            .is_some_and(|s| s.kind == rich_text::SpanKind::LineBreak);
        for i in start..flow.lines.len() {
            let first = if i == start { indent } else { 0. };
            let last = i + 1 == flow.lines.len() && !soft;
            flow.positions.push(LinePosition {
                left: left + first,
                width: available - first,
                alignment: p.justify.map(|_| TextAlignment::Left).or(style.alignment),
                justify: p.justify.is_some_and(|all| all || !last),
                y,
            });
            flow.height = y + line_height;
            y = if last { flow.height + bottom } else { y + step };
        }
        if !soft {
            flow.height = y;
        }
        if flow.lines.len() == limit {
            // The extra row detects overflow during fitting. Do not write
            // this invisible text to the widget's appearance stream.
            flow.lines.pop();
            flow.positions.pop();
            flow.height = f32::INFINITY;
            break;
        }
        continuation = soft;
        offset = end + text[end..].chars().next().map_or(0, char::len_utf8);
    }
    Ok(flow)
}

// Expand only space glyphs, leaving shaped clusters and text extraction intact.
fn justify(line: &mut [Run<'_>], size: f32, extra: f32) {
    let count = line
        .iter()
        .map(|r| r.text.matches(' ').count())
        .sum::<usize>();
    if count == 0 {
        return;
    }
    for run in line {
        let delta = extra / count as f32 / run.size(size);
        for glyph in &mut run.glyphs {
            if &run.text[glyph.text_range()] == " " {
                glyph.x_advance += delta;
            }
        }
    }
}

// Measure the paragraph once in logical order, then reshape each visible
// line so the new line boundaries participate in shaping.
fn wrap<'a>(
    text: &'a str,
    offset: usize,
    layout: &Layout<'_>,
    size: f32,
    widths: [f32; 2],
    limit: usize,
    lines: &mut Vec<Vec<Run<'a>>>,
) {
    let mut width = widths[0];
    let paragraph = ParagraphBidiInfo::new(text, None);
    let mut glyphs = Vec::new();
    for mut run in layout.shape_line(&paragraph, offset, 0..text.len()) {
        run.apply_tracking(size);
        let size = run.size(size);
        for mut glyph in run.glyphs {
            glyph.text_range.start += run.offset;
            glyph.text_range.end += run.offset;
            let advance = glyph.x_advance(size);
            glyphs.push((glyph.text_range(), advance));
        }
    }
    let push = |lines: &mut Vec<Vec<Run<'a>>>, start: usize, end: usize| {
        let line = text[start..end].trim_end_matches(' ');
        lines.push(layout.shape_line(&paragraph, offset, start..start + line.len()));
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
            width = widths[1];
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
                    let text = combo
                        .custom_value
                        .as_deref()
                        .unwrap_or_else(|| combo.value.map_or("", |i| combo.options[i].label()));
                    w.set_normal_stream(style.draw(
                        Content::Text(text, false, &[]),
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
