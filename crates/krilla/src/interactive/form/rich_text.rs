//! Safe, structured rich text for PDF 1.5 and later.
//!
//! The same spans supply the XHTML value (`/RV`), its plain fallback (`/V`)
//! and automatic widget artwork. The default style (`/DS`) starts with the
//! resolved editing appearance and alignment. [RichText::with_default_style]
//! can override them for rich text. Custom artwork remains the caller's responsibility.
//!
//! Newlines start paragraphs. [RichText::push_line_break] continues the
//! current paragraph on a fresh line. Both require a multiline field.
//! Spans may override the face, point size, baseline, RGB color and decoration.
//! The first span of each paragraph may override the alignment. Raw XML,
//! CSS, external resources and scripts are not accepted.
//!
//! ```
//! use krilla::color::rgb;
//! use krilla::form::{FormField, rich_text::{RichText, RichTextStyle, TextDecoration}};
//!
//! let value = RichText::new()
//!     .with_span("Total: ", RichTextStyle::default())
//!     .with_span("42", RichTextStyle::default()
//!         .with_color(rgb::Color::new(0, 64, 128))
//!         .with_decoration(TextDecoration::Underline));
//! let field = FormField::text("total".into()).with_rich_value(Some(value));
//! ```

mod defaults;
mod lists;

use std::fmt::Write;
use std::sync::Arc;

use pdf_writer::types::FieldFlags;
use skrifa::{attribute::Style, charmap::Charmap, raw::types::NameId, MetadataProvider};
use tiny_skia_path::FiniteF32;
use unicode_segmentation::UnicodeSegmentation;

use super::{kind, variable_text, FormField};
use crate::color::rgb;
use crate::configure::PdfVersion;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::form::variable_text::TextAlignment;
use crate::text::Font;

pub(super) use defaults::RichValue;
pub use lists::{ListMarker, ListStyle, RichTextList, RichTextListItem};

// PDF 1.7 §12.7.3.4 defines a local formatting subset. PDF 2.0
// §12.7.4.3, Table 228 refers to XFA 3.3 for /DS and /RV. Use the same
// boundary for validation, XML generation and the initial widget layout.
pub(super) fn uses_xfa_33(version: PdfVersion) -> bool {
    version >= PdfVersion::Pdf20
}

/// Horizontal kerning in XFA rich text (PDF 2.0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KerningMode {
    /// Suppress pair kerning. This is the XFA default.
    #[default]
    None,
    /// Use the face's kerning data for adjacent glyphs.
    Pair,
}

/// Decoration applied to a span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextDecoration {
    /// A line below the text.
    Underline,
    /// A line through the text.
    LineThrough,
}

/// Underline styles from XFA 3.3, chapter 27.
/// Only a single continuous underline is available before PDF 2.0.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnderlineStyle {
    /// One continuous line.
    Single,
    /// Two continuous lines.
    Double,
    /// One line interrupted at spaces.
    Word,
    /// Two lines interrupted at spaces.
    DoubleWord,
}

// Paragraph properties are set on the first span. They apply to all wrapped
// lines and explicit line breaks until the next paragraph separator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Paragraph {
    pub margins: Option<[FiniteF32; 4]>,
    pub indent: Option<FiniteF32>,
    pub leading: Option<FiniteF32>,
    pub justify: Option<bool>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Spacing {
    Points(FiniteF32),
    Em(FiniteF32),
}

/// Inline formatting. Unspecified properties use the field's editing style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RichTextStyle {
    pub(super) color: Option<rgb::Color>,
    pub(super) underline: Option<UnderlineStyle>,
    pub(super) line_through: bool,
    pub(super) size: Option<FiniteF32>,
    pub(super) spacing: Option<Spacing>,
    pub(super) scale: Option<[FiniteF32; 2]>,
    pub(super) kerning: Option<KerningMode>,
    pub(super) shift: Option<FiniteF32>,
    pub(super) alignment: Option<TextAlignment>,
    pub(super) paragraph: Paragraph,
}

impl RichTextStyle {
    /// Use a fixed, positive size in points. Auto-fitting only scales text
    /// without an explicit size. Oversized fixed runs are clipped to the widget.
    pub fn with_font_size(mut self, points: f32) -> KrillaResult<Self> {
        self.size = Some(
            FiniteF32::new(points)
                .filter(|n| n.get() > 0.0)
                .ok_or(InvalidTextAppearance("invalid rich text font size"))?,
        );
        Ok(self)
    }

    /// Raise (positive) or lower (negative) the baseline by a finite number of points.
    pub fn with_baseline_shift(mut self, points: f32) -> KrillaResult<Self> {
        self.shift = Some(
            FiniteF32::new(points)
                .ok_or(InvalidTextAppearance("invalid rich text baseline shift"))?,
        );
        Ok(self)
    }

    /// Override the field alignment for every paragraph starting in this span.
    /// A conflicting setting in the middle of a paragraph is an error.
    pub fn with_paragraph_alignment(mut self, alignment: TextAlignment) -> Self {
        self.paragraph.justify = None;
        self.alignment = Some(alignment);
        self
    }

    /// Set nonnegative top, right, bottom and left paragraph margins in points.
    /// Requires a multiline field and PDF 1.6 or later.
    pub fn with_margins(
        mut self,
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
    ) -> KrillaResult<Self> {
        for (slot, value) in self
            .paragraph
            .margins
            .get_or_insert_with(Default::default)
            .iter_mut()
            .zip([top, right, bottom, left])
        {
            *slot = FiniteF32::new(value)
                .filter(|n| n.get() >= 0.)
                .ok_or(InvalidTextAppearance("invalid rich text paragraph margin"))?;
        }
        Ok(self)
    }

    /// Adjust the first line's left margin in points. A negative indent
    /// produces a hanging paragraph. Requires multiline text and PDF 1.6+.
    pub fn with_first_line_indent(mut self, points: f32) -> KrillaResult<Self> {
        self.paragraph.indent = Some(
            FiniteF32::new(points)
                .ok_or(InvalidTextAppearance("invalid rich text first line indent"))?,
        );
        Ok(self)
    }

    /// Set the baseline distance between lines within a paragraph in points.
    /// Requires multiline text and PDF 1.6+. Small values may cause overlap.
    pub fn with_line_height(mut self, points: f32) -> KrillaResult<Self> {
        self.paragraph.leading = Some(
            FiniteF32::new(points)
                .filter(|n| n.get() > 0.)
                .ok_or(InvalidTextAppearance("invalid rich text line height"))?,
        );
        Ok(self)
    }

    /// Justify a paragraph by distributing extra width across word spaces.
    /// Optionally justify the final line too. Requires multiline text and PDF 1.6+.
    pub fn with_justification(mut self, include_last_line: bool) -> Self {
        self.alignment = None;
        self.paragraph.justify = Some(include_last_line);
        self
    }

    /// Add tracking in points between shaped clusters. Requires PDF 2.0.
    /// Combining marks and glyphs inside a ligature stay together.
    pub fn with_letter_spacing(mut self, points: f32) -> KrillaResult<Self> {
        self.spacing = Some(Spacing::Points(
            FiniteF32::new(points)
                .ok_or(InvalidTextAppearance("invalid rich text letter spacing"))?,
        ));
        Ok(self)
    }

    /// Add tracking in ems, relative to the resolved point size of the run.
    /// This also follows automatic fitting. Requires PDF 2.0.
    pub fn with_letter_spacing_em(mut self, em: f32) -> KrillaResult<Self> {
        self.spacing = Some(Spacing::Em(
            FiniteF32::new(em).ok_or(InvalidTextAppearance("invalid rich text letter spacing"))?,
        ));
        Ok(self)
    }

    /// Scale glyphs horizontally and vertically about their baseline.
    /// Both values are positive percentages (100 is the natural size).
    /// Letter spacing and baseline shifts stay in points. Requires PDF 2.0.
    pub fn with_font_scale(mut self, horizontal: f32, vertical: f32) -> KrillaResult<Self> {
        let percent = |value| {
            FiniteF32::new(value)
                .filter(|n| n.get() / 100. > 0.)
                .ok_or(InvalidTextAppearance("invalid rich text font scale"))
        };
        self.scale = Some([percent(horizontal)?, percent(vertical)?]);
        Ok(self)
    }

    /// Select pair kerning for this span. Requires PDF 2.0.
    pub fn with_kerning(mut self, mode: KerningMode) -> Self {
        self.kerning = Some(mode);
        self
    }

    /// Select a text color.
    pub fn with_color(mut self, color: rgb::Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Replace the decoration with a single underline or strikethrough.
    pub fn with_decoration(mut self, decoration: TextDecoration) -> Self {
        self.underline =
            (decoration == TextDecoration::Underline).then_some(UnderlineStyle::Single);
        self.line_through = decoration == TextDecoration::LineThrough;
        self
    }

    /// Set the underline without changing the strikethrough. Double lines,
    /// word-only lines and combining both decorations require PDF 2.0.
    pub fn with_underline(mut self, style: UnderlineStyle) -> Self {
        self.underline = Some(style);
        self
    }

    /// Set a continuous strikethrough without changing the underline.
    /// Combining both decorations requires PDF 2.0.
    pub fn with_line_through(mut self, enabled: bool) -> Self {
        self.line_through = enabled;
        self
    }

    #[cfg(feature = "simple-text")]
    pub(super) fn spacing(&self, size: f32) -> f32 {
        match self.spacing {
            Some(Spacing::Points(n)) => n.get(),
            Some(Spacing::Em(n)) => n.get() * size,
            None => 0.,
        }
    }

    #[cfg(feature = "simple-text")]
    pub(super) fn scale_x(&self) -> f32 {
        self.scale.map_or(1., |s| s[0].get() / 100.)
    }

    #[cfg(feature = "simple-text")]
    pub(super) fn scale_y(&self) -> f32 {
        self.scale.map_or(1., |s| s[1].get() / 100.)
    }

    pub(super) fn needs_xfa_33(&self) -> bool {
        self.spacing.is_some()
            || self.scale.is_some()
            || self.kerning.is_some()
            || self.needs_extended_decoration()
    }

    // XFA 3.3, chapter 27. All three properties first appeared in XFA 2.8.
    pub(super) fn write_spacing_css(&self, css: &mut String) {
        if let Some(spacing) = self.spacing {
            let (n, unit) = match spacing {
                Spacing::Points(n) => (n, "pt"),
                Spacing::Em(n) => (n, "em"),
            };
            write!(css, "letter-spacing:{}{unit};", n.get()).unwrap();
        }
        if let Some([x, y]) = self.scale {
            write!(
                css,
                "xfa-font-horizontal-scale:{}%;xfa-font-vertical-scale:{}%;",
                x.get(),
                y.get()
            )
            .unwrap();
        }
        if let Some(mode) = self.kerning {
            css.push_str(match mode {
                KerningMode::None => "kerning-mode:none;",
                KerningMode::Pair => "kerning-mode:pair;",
            });
        }
    }

    fn inline_css(self, css: &mut String) {
        self.write_spacing_css(css);
        if let Some(size) = self.size {
            write!(css, "font-size:{}pt;", size.get()).unwrap();
        }
        if let Some(shift) = self.shift {
            write!(css, "vertical-align:{}pt;", shift.get()).unwrap();
        }
        if let Some(rgb::Color(r, g, b)) = self.color {
            write!(css, "color:#{r:02x}{g:02x}{b:02x};").unwrap();
        }
        self.write_decoration(css);
    }

    // ISO 32000-1, Table 225 permits just one of underline and line-through.
    pub(super) fn needs_extended_decoration(self) -> bool {
        self.underline
            .is_some_and(|style| style != UnderlineStyle::Single || self.line_through)
    }

    pub(super) fn write_decoration(self, css: &mut String) {
        if self.underline.is_none() && !self.line_through {
            return;
        }
        css.push_str("text-decoration:");
        if self.line_through {
            css.push_str("line-through");
        }
        if let Some(style) = self.underline {
            if self.line_through {
                css.push(' ');
            }
            css.push_str(match style {
                UnderlineStyle::Single => "underline",
                UnderlineStyle::Double => "double",
                UnderlineStyle::Word => "word",
                UnderlineStyle::DoubleWord => "double word",
            });
        }
        css.push(';');
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SpanKind {
    Text,
    LineBreak,
    // A block boundary in /V. The XHTML block tags already imply this break.
    Separator,
    // Structural tags have zero width. Only the marker contributes text to /V.
    ListStart(lists::ListOptions),
    Marker { depth: u8, value: Option<i32> },
    ItemEnd,
    ListEnd(ListStyle),
}

#[derive(Clone, Debug)]
pub(super) struct Span {
    pub(super) end: usize,
    pub(super) kind: SpanKind,
    pub(super) style: RichTextStyle,
    pub(super) font: Option<Font>,
    families: Option<Arc<[String]>>,
}

impl Span {
    fn needs_xfa_33(&self) -> bool {
        matches!(self.kind, SpanKind::ListStart(_)) || self.style.needs_xfa_33()
    }
}

/// A sequence of styled text spans. Text is escaped during XML generation.
#[derive(Clone, Debug, Default)]
pub struct RichText {
    defaults: RichTextStyle,
    text: String,
    spans: Vec<Span>,
}

impl RichText {
    /// Create an empty value.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append text. Tabs become spaces and paragraph breaks become line feeds.
    /// The boundary between different styles must not split a grapheme.
    pub fn push_span(&mut self, text: &str, style: RichTextStyle) {
        self.append(text, style, None, None);
    }

    /// Append text with a specific OpenType face. Supply the actual bold,
    /// italic or stretched face to draw. The rich value describes its family,
    /// weight, slant and width using the closest keywords in PDF Table 225.
    /// The face must cover the span. Readers may substitute fonts when editing,
    /// since the appearance font is separate from the field's editing resources.
    pub fn push_font_span(&mut self, text: &str, style: RichTextStyle, font: Font) {
        self.append(text, style, Some(font), None);
    }

    /// Append a [span with its own face](Self::push_font_span).
    pub fn with_font_span(mut self, text: &str, style: RichTextStyle, font: Font) -> Self {
        self.push_font_span(text, style, font);
        self
    }

    /// Append a span with an ordered font-family list (ISO 32000-1, Table 225).
    /// Each grapheme uses the first face covering the entire cluster for
    /// drawing and style metrics. Keep every family name in the rich value.
    /// Fails without modifying the value on invalid names or missing coverage.
    pub fn push_font_list_span(
        &mut self,
        text: &str,
        style: RichTextStyle,
        fonts: &[Font],
    ) -> KrillaResult<()> {
        if fonts.is_empty() {
            return Err(InvalidTextAppearance("empty rich text font list"));
        }
        let names = fonts
            .iter()
            .map(family)
            .collect::<Option<Arc<[_]>>>()
            .ok_or(InvalidTextAppearance("invalid rich text font family"))?;
        let maps: Vec<_> = fonts.iter().map(|font| font.font_ref().charmap()).collect();
        // Resolve all clusters before appending anything, including a possible
        // paragraph separator after a list. Coalesce adjacent equal faces.
        let mut runs = Vec::new();
        for (start, cluster) in text.grapheme_indices(true) {
            let face = maps
                .iter()
                .position(|map| covers(map, cluster))
                .ok_or(InvalidTextAppearance("no rich text font covers a grapheme"))?;
            if !matches!(runs.last(), Some((_, last)) if *last == face) {
                runs.push((start, face));
            }
        }
        for (i, &(start, face)) in runs.iter().enumerate() {
            let end = runs.get(i + 1).map_or(text.len(), |r| r.0);
            self.append(
                &text[start..end],
                style,
                Some(fonts[face].clone()),
                Some(names.clone()),
            );
        }
        Ok(())
    }

    /// Start a new line in this paragraph (`<br/>`), keeping its margins,
    /// indentation rules and alignment. The plain fallback uses a newline.
    /// Requires multiline text and PDF 1.6 or later.
    pub fn push_line_break(&mut self) {
        self.after_list();
        self.special("\n", SpanKind::LineBreak);
    }

    /// Append a [span](Self::push_span).
    pub fn with_span(mut self, text: &str, style: RichTextStyle) -> Self {
        self.push_span(text, style);
        self
    }

    /// Return the normalized plain-text fallback.
    pub fn plain_text(&self) -> &str {
        &self.text
    }

    fn append(
        &mut self,
        text: &str,
        style: RichTextStyle,
        font: Option<Font>,
        families: Option<Arc<[String]>>,
    ) {
        if text.is_empty() {
            return;
        }
        let text = text
            .replace("\r\n", "\n")
            .replace(['\r', '\u{85}', '\u{2028}', '\u{2029}'], "\n")
            .replace('\t', " ");
        self.after_list();
        self.text.push_str(&text);
        let end = self.text.len();
        if let Some(last) = self.spans.last_mut().filter(|s| {
            s.kind == SpanKind::Text && s.style == style && s.font == font && s.families == families
        }) {
            last.end = end;
        } else {
            self.spans.push(Span {
                end,
                kind: SpanKind::Text,
                style,
                font,
                families,
            });
        }
    }

    fn after_list(&mut self) {
        if self
            .spans
            .last()
            .is_some_and(|s| matches!(s.kind, SpanKind::ListEnd(_)))
        {
            self.special("\n", SpanKind::Separator);
        }
    }

    fn special(&mut self, text: &str, kind: SpanKind) {
        self.text.push_str(text);
        self.spans.push(Span {
            end: self.text.len(),
            kind,
            style: RichTextStyle::default(),
            font: None,
            families: None,
        });
    }
}

impl FormField<kind::Text> {
    /// Set structured rich text and its plain fallback. This replaces any
    /// existing value and display override. `None` clears the value and flag.
    /// Requires PDF 1.5 or later. Password and comb fields are unsupported.
    pub fn set_rich_value(&mut self, value: Option<RichText>) {
        self.set_value(None);
        if let Some(RichText {
            text,
            spans,
            defaults,
        }) = value
        {
            self.kind.value = Some(text);
            self.kind.rich = Some(Box::new(RichValue::new(spans, defaults)));
            self.flags.insert(FieldFlags::RICH_TEXT);
        }
    }

    /// Set a [rich text value](Self::set_rich_value).
    pub fn with_rich_value(mut self, value: Option<RichText>) -> Self {
        self.set_rich_value(value);
        self
    }

    pub(super) fn validate_rich_text(&self, version: PdfVersion) -> KrillaResult<()> {
        let Some(rich) = &self.kind.rich else {
            return Ok(());
        };
        let spans = &rich.spans;
        if version < PdfVersion::Pdf15 {
            return Err(InvalidTextAppearance("rich text requires PDF 1.5 or later"));
        }
        if self
            .flags
            .intersects(FieldFlags::PASSWORD | FieldFlags::COMB | FieldFlags::FILE_SELECT)
        {
            return Err(InvalidTextAppearance("incompatible rich text field flags"));
        }
        #[cfg(feature = "simple-text")]
        if self.kind.display_value.is_some() {
            return Err(InvalidTextAppearance(
                "rich text cannot have a display override",
            ));
        }
        let text = self.kind.value.as_deref().unwrap_or_default();
        if !self.flags.contains(FieldFlags::MULTILINE) && text.contains('\n') {
            return Err(InvalidTextAppearance(
                "rich text paragraphs require a multiline field",
            ));
        }
        if text
            .chars()
            .any(|c| (c < ' ' && c != '\n') || matches!(c, '\u{fffe}' | '\u{ffff}'))
        {
            return Err(InvalidTextAppearance("invalid XML character in rich text"));
        }
        let mut boundaries = text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([text.len()]);
        let mut start = 0;
        let mut paragraph = None;
        for span in spans {
            if start != span.end && !boundaries.any(|i| i == span.end) {
                return Err(InvalidTextAppearance("rich text style splits a grapheme"));
            }
            let part = &text[start..span.end];
            let style = span.style;
            let extended = style.paragraph != Paragraph::default();
            if span.needs_xfa_33() && !uses_xfa_33(version) {
                return Err(InvalidTextAppearance(
                    "extended rich text formatting and lists require PDF 2.0",
                ));
            }
            if (extended || span.kind != SpanKind::Text)
                && (version < PdfVersion::Pdf16 || !self.flags.contains(FieldFlags::MULTILINE))
            {
                return Err(InvalidTextAppearance(
                    "rich paragraph layout requires a multiline field and PDF 1.6 or later",
                ));
            }
            if matches!(
                span.kind,
                SpanKind::ListStart(_) | SpanKind::ItemEnd | SpanKind::ListEnd(_)
            ) {
                continue;
            }
            let first = *paragraph.get_or_insert(style);
            if (style.alignment.is_some() && style.alignment != first.alignment)
                || (extended && style.paragraph != first.paragraph)
            {
                return Err(InvalidTextAppearance(
                    "conflicting rich text paragraph settings",
                ));
            }
            if span.kind != SpanKind::LineBreak && part.contains('\n') {
                paragraph = (!part.ends_with('\n')).then_some(style);
            }
            if let Some(font) = &span.font {
                if family(font).is_none() {
                    return Err(InvalidTextAppearance("invalid rich text font family"));
                }
                if !covers(&font.font_ref().charmap(), part) {
                    return Err(InvalidTextAppearance(
                        "rich text font lacks a required glyph",
                    ));
                }
            }
            start = span.end;
        }
        Ok(())
    }
}

fn alignment_css(alignment: TextAlignment) -> &'static str {
    match alignment {
        TextAlignment::Left => "text-align:left",
        TextAlignment::Center => "text-align:center",
        TextAlignment::Right => "text-align:right",
    }
}

pub(super) fn covers(map: &Charmap<'_>, text: &str) -> bool {
    text.chars().all(|c| {
        let c = if c == '\t' { ' ' } else { c };
        !variable_text::needs_glyph(c) || map.map(c).is_some_and(|g| g.to_u32() != 0)
    })
}

// Font names are untrusted metadata. Use a quoted CSS string with a restricted
// alphabet, so neither the CSS string nor the XML attribute can be escaped.
fn family(font: &Font) -> Option<String> {
    [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME]
        .into_iter()
        .find_map(|id| {
            font.font_ref()
                .localized_strings(id)
                .english_or_first()
                .map(|s| s.to_string())
        })
        .filter(|s| {
            !s.trim().is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        })
}

fn font_css(css: &mut String, font: &Font, families: Option<&[String]>) {
    let source = font.font_ref();
    let axis = |key: &[u8; 4]| {
        let axis = source.axes().get_by_tag(skrifa::Tag::new(key))?;
        let value = font
            .variation_coordinates()
            .iter()
            .rev()
            .find(|(tag, _)| tag.get() == key)
            .map_or(axis.default_value(), |(_, n)| n.get());
        Some(value.max(axis.min_value()).min(axis.max_value()))
    };
    let weight = (axis(b"wght").unwrap_or(font.weight()) / 100.)
        .round()
        .clamp(1., 9.) as u16
        * 100;
    let italic = axis(b"ital").map_or(source.attributes().style != Style::Normal, |n| n >= 0.5)
        || axis(b"slnt").is_some_and(|n| n != 0.);
    let width = axis(b"wdth").unwrap_or(font.stretch() * 100.);
    let stretch = [
        (50., "ultra-condensed"),
        (62.5, "extra-condensed"),
        (75., "condensed"),
        (87.5, "semi-condensed"),
        (100., "normal"),
        (112.5, "semi-expanded"),
        (125., "expanded"),
        (150., "extra-expanded"),
        (200., "ultra-expanded"),
    ]
    .into_iter()
    .min_by(|a, b| (a.0 - width).abs().total_cmp(&(b.0 - width).abs()))
    .unwrap()
    .1;
    let family = match families {
        Some(names) => names.join("','"),
        None => family(font).expect("checked in field preflight"),
    };
    let style = if italic { "italic" } else { "normal" };
    write!(
        css,
        "font-family:'{family}';font-weight:{weight};font-style:{style};font-stretch:{stretch};"
    )
    .unwrap();
}

fn paragraph(out: &mut String, style: Option<RichTextStyle>) {
    out.push_str("<p");
    block_style(out, style.unwrap_or_default());
}

// Finish the opening tag of a paragraph or list item.
fn block_style(out: &mut String, style: RichTextStyle) {
    let p = style.paragraph;
    if style.alignment.is_none() && p == Paragraph::default() {
        out.push('>');
        return;
    }
    out.push_str(r#" style=""#);
    paragraph_css(out, style);
    out.push_str("\">");
}

fn paragraph_css(out: &mut String, style: RichTextStyle) {
    let p = style.paragraph;
    if let Some(alignment) = style.alignment {
        out.push_str(alignment_css(alignment));
    } else if let Some(all) = p.justify {
        out.push_str(if all {
            "text-align:justify-all"
        } else {
            "text-align:justify"
        });
    }
    let [top, right, bottom, left] = p.margins.map_or([None; 4], |m| m.map(Some));
    for (name, value) in [
        ("margin-top", top),
        ("margin-right", right),
        ("margin-bottom", bottom),
        ("margin-left", left),
        ("text-indent", p.indent),
        ("line-height", p.leading),
    ] {
        if let Some(value) = value {
            if !out.is_empty() && !out.ends_with('"') {
                out.push(';');
            }
            write!(out, "{name}:{}pt", value.get()).unwrap();
        }
    }
}

// Map the target PDF edition to the formatting version written in xfa:spec.
pub(super) fn xml(text: &str, spans: &[Span], version: PdfVersion) -> String {
    let spec = match version {
        PdfVersion::Pdf14 => unreachable!("checked in field preflight"),
        PdfVersion::Pdf15 => "2.0",
        PdfVersion::Pdf16 => "2.2",
        PdfVersion::Pdf17 => "2.4",
        PdfVersion::Pdf20 => "3.3",
    };
    // ISO 32000-1 Table 224 requires a product prefix. XFA 3.3 (PDF
    // 2.0 Table 228) permits omission and treats numeric versions as
    // compatibility hints. Krilla's package version is not an XFA level.
    let extended = uses_xfa_33(version);
    let api = if extended {
        ""
    } else {
        concat!(
            r#" xfa:APIVersion="krilla:"#,
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            ".",
            env!("CARGO_PKG_VERSION_PATCH"),
            '"'
        )
    };
    let mut out = format!(
        r#"<body xmlns="http://www.w3.org/1999/xhtml" xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/" xfa:contentType="text/html"{api} xfa:spec="{spec}">"#
    );
    let mut start = 0;
    let mut in_paragraph = false;
    let mut list_depth = 0;
    if spans.is_empty() {
        out.push_str("<p></p>");
    }
    for (i, span) in spans.iter().enumerate() {
        let part = &text[start..span.end];
        start = span.end;
        match span.kind {
            SpanKind::Separator => {
                if in_paragraph {
                    out.push_str("</p>");
                    in_paragraph = false;
                }
                continue;
            }
            SpanKind::ListStart(options) => {
                options.open(&mut out);
                list_depth += 1;
                continue;
            }
            SpanKind::Marker { value, .. } => {
                out.push_str("<li");
                if let Some(value) = value {
                    write!(out, r#" value="{value}""#).unwrap();
                }
                block_style(&mut out, span.style);
                continue;
            }
            SpanKind::ItemEnd => {
                out.push_str("</li>");
                continue;
            }
            SpanKind::ListEnd(kind) => {
                write!(out, "</{}>", kind.tag()).unwrap();
                list_depth -= 1;
                continue;
            }
            _ => {}
        }
        if !in_paragraph && list_depth == 0 {
            paragraph(&mut out, Some(span.style));
            in_paragraph = true;
        }
        if span.kind == SpanKind::LineBreak {
            out.push_str("<br/>");
            continue;
        }
        let mut css = String::new();
        if let Some(font) = &span.font {
            font_css(&mut css, font, span.families.as_deref());
        }
        span.style.inline_css(&mut css);
        let mut parts = part.split('\n').enumerate().peekable();
        while let Some((index, part)) = parts.next() {
            if index != 0 {
                out.push_str("</p>");
                let next = if part.is_empty() && parts.peek().is_none() {
                    spans.get(i + 1)
                } else {
                    Some(span)
                };
                paragraph(&mut out, next.map(|s| s.style));
            }
            if part.is_empty() {
                continue;
            }
            escape(&mut out, part, &css, extended);
        }
    }
    if in_paragraph {
        out.push_str("</p>");
    }
    out.push_str("</body>");
    out
}

// XFA 3.3, chapter 27. Protect runs and boundary spaces (including
// runs split by a style change). Leave genuine nonbreaking spaces alone.
fn escape(out: &mut String, part: &str, css: &str, preserve: bool) {
    // XFA forbids nested spans. Space runs are siblings with the same
    // formatting, so a word underline still breaks at the original spaces.
    let mut in_span = false;
    let mut chars = part.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == ' ' && preserve {
            let mut end = i + 1;
            while chars.next_if(|&(_, ch)| ch == ' ').is_some() {
                end += 1;
            }
            if end - i > 1 || i == 0 || end == part.len() {
                if in_span {
                    out.push_str("</span>");
                    in_span = false;
                }
                write!(out, r#"<span style="{css}xfa-spacerun:yes">"#).unwrap();
                for _ in i..end {
                    out.push_str("&#160;");
                }
                out.push_str("</span>");
                continue;
            }
        }
        if !css.is_empty() && !in_span {
            write!(out, r#"<span style="{css}">"#).unwrap();
            in_span = true;
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    if in_span {
        out.push_str("</span>");
    }
}
