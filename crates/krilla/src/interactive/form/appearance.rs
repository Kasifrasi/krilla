//! Automatic normal appearances for single-line text widgets.
//!
//! The widget draws the final value at export. The field's default appearance
//! controls subsequent edits. To use the same static TrueType font and color
//! for both, set the editing appearance explicitly:
//!
//! ```
//! # use krilla::{Document, text::Font, geom::Rect, form::{FieldTree, FormField}};
//! # fn draw(font: Font, rect: Rect) -> krilla::error::KrillaResult<Vec<u8>> {
//! use krilla::form::appearance::{FontSize, TextWidgetStyle};
//!
//! let mut doc = Document::new();
//! let mut page = doc.start_page();
//! let style = TextWidgetStyle::new(font, FontSize::Auto);
//! let mut field = FormField::text("city".into())
//!     .with_value(Some("Köln".into()))
//!     .with_appearance(style.editing_appearance()?);
//! let widget = field.new_widget_auto(rect, style);
//! page.add_widget_annotation(&mut field, widget.into());
//! page.finish();
//!
//! let mut tree = FieldTree::new();
//! tree.push(field);
//! doc.set_field_tree(tree);
//! doc.finish()
//! # }
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use pdf_writer::{types::FieldFlags, Ref};
use unicode_segmentation::UnicodeSegmentation;

use super::variable_text::{FormFont, TextAlignment, VariableAppearance, VariableAppearanceData};
use super::{kind::Text, FieldKind, FormField, Node};
use crate::annotation::{
    AnnotationType, SimpleAppearanceStream, WidgetAnnotation, WidgetAnnotationKind,
};
use crate::chunk_container::ChunkContainer;
use crate::color::{rgb, Color};
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::geom::{PathBuilder, Point, Rect, Transform};
use crate::page::InternalPage;
use crate::paint::{Fill, FillRule, InnerPaint, Paint};
use crate::serialize::{SerializeContext, STR_LEN};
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

    /// Use this widget's font, size, solid color and opacity for editing.
    ///
    /// Pass the result to [FormField::set_appearance](FormField::<Text>::set_appearance).
    /// This opts into full embedding and the restrictions of [FormFont::Embedded].
    /// For different drawing and editing settings, construct [VariableAppearance] directly.
    pub fn editing_appearance(&self) -> KrillaResult<VariableAppearance> {
        if !matches!(self.fill.paint.0, InnerPaint::Color(_)) {
            return Err(InvalidTextAppearance("editing requires a solid color"));
        }
        let font_size = match self.font_size {
            FontSize::Auto => 0.0,
            FontSize::Fixed(size) if size.is_finite() && size > 0.0 => size,
            FontSize::Fixed(_) => return Err(InvalidTextAppearance("invalid fixed size")),
        };
        Ok(VariableAppearance {
            font: FormFont::Embedded(self.font.clone()),
            font_size,
            paint: Some(
                solid_rgb(&self.fill.paint).map_or_else(|| self.fill.paint.clone(), Paint::from),
            ),
            opacity: self.fill.opacity,
        })
    }
}

// As in PDFBox's AppearanceGeneratorHelper, reserve room for descenders
// below the cap height. Empty text is limited by height alone.
fn fit_single_line(font: &Font, advance: f32, clip: Rect) -> (f32, f32) {
    // Some fonts report zero for an unknown cap height.
    let mut cap = font
        .cap_height()
        .filter(|h| *h > 0.0)
        .unwrap_or(font.ascent());
    let mut descent = font.descent().min(0.0);
    if cap <= 0.0 {
        cap = font.bbox().bottom();
        descent = font.bbox().top();
    }
    let mut size = clip.height() * font.units_per_em() / (cap - descent);
    if advance > 0.0 {
        size = size.min(clip.width() / advance);
    }
    let scale = size / font.units_per_em();
    let center = clip.top() + (clip.height() + cap * scale) * 0.5;
    (size, center.min(clip.bottom() + descent * scale))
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
    /// The stored and reset values must fit in an inline PDF string (32767
    /// encoded bytes). MaxLen counts extended grapheme clusters for these
    /// values and does not limit a separate display override.
    /// Overflow is clipped. Multiline, password and comb fields need a custom stream.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        style: TextWidgetStyle,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        let mut widget = WidgetAnnotation::simple(rect, Stream::empty());
        widget.auto_style = Some(Box::new(AutomaticText {
            owner: self.kind.owner.get_or_init(Arc::default).clone(),
            style,
        }));
        widget
    }

    fn validate_single_line(&self) -> KrillaResult<()> {
        if self
            .flags
            .intersects(FieldFlags::PASSWORD | FieldFlags::COMB | FieldFlags::MULTILINE)
        {
            return Err(InvalidTextAppearance(
                "expected a plain single-line text field",
            ));
        }
        const BREAKS: [char; 7] = [
            '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
        ];
        if self.kind.max_length.is_some_and(|limit| limit < 0) {
            return Err(InvalidTextAppearance("negative MaxLen"));
        }
        // A formatted label must not hide an invalid stored or reset value.
        for value in self.kind.value.iter().chain(&self.kind.default_value) {
            if value.contains(BREAKS) {
                return Err(InvalidTextAppearance("unexpected line break"));
            }
            if let Some(limit) = self.kind.max_length {
                if value.graphemes(true).nth(limit as usize).is_some() {
                    return Err(InvalidTextAppearance("text field value exceeds MaxLen"));
                }
            }
            // This API writes inline PDF strings. Match pdf_writer::TextStr,
            // including the two-byte BOM for UTF-16BE.
            let fits = if value.bytes().all(|b| matches!(b, 32..=126)) {
                value.len() <= STR_LEN
            } else {
                value.encode_utf16().nth((STR_LEN - 2) / 2).is_none()
            };
            if !fits {
                return Err(InvalidTextAppearance(
                    "value exceeds the inline string limit",
                ));
            }
        }
        if self
            .kind
            .display_value
            .as_ref()
            .is_some_and(|s| s.contains(BREAKS))
        {
            return Err(InvalidTextAppearance("unexpected line break"));
        }
        Ok(())
    }

    fn draw_appearance(
        &mut self,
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
        let (font_size, baseline) = match font_size {
            FontSize::Auto => {
                let advance = glyphs.iter().map(|g| g.x_advance(1.0)).sum();
                fit_single_line(&font, advance, clip)
            }
            FontSize::Fixed(size) => {
                let baseline =
                    (h + (font.ascent() + font.descent()) / font.units_per_em() * size) * 0.5;
                (size, baseline)
            }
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
        surface.set_widget_text(color, empty.then_some((&edit.font, size)));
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

    // Resolve the same positions as /Kids without scanning every page annotation.
    fn prepare_appearances(
        &mut self,
        pages: &mut [(Ref, InternalPage)],
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<bool> {
        let Some(owner) = self.kind.owner.get().cloned() else {
            return Ok(false);
        };
        let mut automatic = false;
        for i in 0..self.annotations.len() {
            let id = self.annotations[i];
            let Some((page, annotation)) = pages
                .get_mut(id.page_index)
                .and_then(|(page, data)| Some((*page, data.annotations.get_mut(id.annot_index)?)))
            else {
                return Err(InvalidTextAppearance("widget outside this document"));
            };
            let AnnotationType::Widget(WidgetAnnotationKind::Simple(widget)) =
                &mut annotation.annotation_type
            else {
                return Err(InvalidTextAppearance("expected a text widget"));
            };
            if widget.parent != self.identifier || widget.is_prepared() {
                return Err(InvalidTextAppearance("invalid widget reference"));
            }
            let Some(text) = widget.auto_style.take() else {
                continue;
            };
            if !Arc::ptr_eq(&owner, &text.owner) {
                return Err(InvalidTextAppearance(
                    "widget belongs to another text field",
                ));
            }
            if !automatic {
                self.validate_single_line()?;
                automatic = true;
            }
            let stream = self.draw_appearance(text.style, widget.bounds(), sc, chunks)?;
            widget.set_normal_stream(page, stream);
        }
        Ok(automatic)
    }
}

pub(crate) fn prepare_fields(
    nodes: &mut [Node],
    pages: &mut [(Ref, InternalPage)],
    sc: &mut SerializeContext,
    chunks: &mut ChunkContainer,
) -> KrillaResult<bool> {
    // Limit name checks to paths containing automatic widgets. Unrelated
    // manual fields continue to use the original serialization path.
    let mut names = HashMap::with_capacity(nodes.len());
    let mut contains_automatic = false;
    for node in nodes {
        let (name, automatic) = match node {
            Node::Group(group) => (
                &group.name,
                prepare_fields(&mut group.fields, pages, sc, chunks)?,
            ),
            Node::Leaf(FieldKind::Text(field)) => {
                let automatic = field.prepare_appearances(pages, sc, chunks)?;
                (&field.name, automatic)
            }
            Node::Leaf(FieldKind::PushButton(f)) => (&f.name, false),
            Node::Leaf(FieldKind::Checkbox(f)) => (&f.name, false),
            Node::Leaf(FieldKind::Radio(f)) => (&f.name, false),
            Node::Leaf(FieldKind::ListBox(f)) => (&f.name, false),
            Node::Leaf(FieldKind::ComboBox(f)) => (&f.name, false),
            Node::Leaf(FieldKind::Signature(f)) => (&f.name, false),
        };
        let previous = names.insert(name, automatic);
        if (automatic && (name.is_empty() || name.contains('.') || previous.is_some()))
            || previous == Some(true)
        {
            return Err(InvalidTextAppearance(
                "invalid or duplicate partial field name",
            ));
        }
        contains_automatic |= automatic;
    }
    Ok(contains_automatic)
}
