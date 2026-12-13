//! Safe, structured rich text for PDF 1.5 and later.
//!
//! The same spans supply the XHTML value (`/RV`), its plain fallback (`/V`)
//! and automatic widget artwork. Alignment comes from the field's resolved
//! quadding (`/Q`, also written to `/DS`). The normal text appearance controls
//! font, size and default paint. Custom artwork remains the caller's responsibility.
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

use super::*;
use crate::color::rgb;
use crate::error::KrillaError::InvalidTextAppearance;
use crate::text::Font;
use skrifa::{attribute::Style, charmap::Charmap, raw::types::NameId, MetadataProvider};
use std::fmt::Write;
use tiny_skia_path::FiniteF32;
use unicode_segmentation::UnicodeSegmentation;

/// Decoration applied to a span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextDecoration {
    /// A line below the text.
    Underline,
    /// A line through the text.
    LineThrough,
}

// Paragraph properties are set on the first span. They apply to all wrapped
// lines and explicit line breaks until the next paragraph separator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Paragraph {
    pub margins: [FiniteF32; 4],
    pub indent: FiniteF32,
    pub leading: Option<FiniteF32>,
    pub justify: Option<bool>,
}

/// Inline formatting. Unspecified properties use the field's editing style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RichTextStyle {
    pub(super) color: Option<rgb::Color>,
    pub(super) decoration: Option<TextDecoration>,
    pub(super) size: Option<FiniteF32>,
    pub(super) spacing: FiniteF32,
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
        self.paragraph.indent = FiniteF32::new(points)
            .ok_or(InvalidTextAppearance("invalid rich text first line indent"))?;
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
        self.spacing = FiniteF32::new(points)
            .ok_or(InvalidTextAppearance("invalid rich text letter spacing"))?;
        Ok(self)
    }

    /// Select a text color.
    pub fn with_color(mut self, color: rgb::Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Underline or strike through this text.
    pub fn with_decoration(mut self, decoration: TextDecoration) -> Self {
        self.decoration = Some(decoration);
        self
    }
}

/// Marker style for a simple rich text list (XFA 3.3, chapter 27).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListStyle {
    /// Decimal numbers beginning at one.
    Ordered,
    /// Bullet markers.
    Unordered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SpanKind {
    Text,
    LineBreak,
    // A block boundary in /V. The XHTML block tags already imply this break.
    Separator,
    List(ListStyle),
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
        matches!(self.kind, SpanKind::List(_)) || self.style.spacing.get() != 0.
    }
}

/// A sequence of styled text spans. Text is escaped during XML generation.
#[derive(Clone, Debug, Default)]
pub struct RichText {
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

    /// Start a new line in this paragraph (`<br/>`), keeping its margins,
    /// indentation rules and alignment. The plain fallback uses a newline.
    /// Requires multiline text and PDF 1.6 or later.
    pub fn push_line_break(&mut self) {
        self.after_list();
        self.special("\n", SpanKind::LineBreak);
    }

    /// Append a block of single-line list items. The plain value and normal
    /// drawing include the markers, while XHTML uses native list elements.
    /// Requires a multiline PDF 2.0 field. Raw markup is escaped.
    pub fn push_list(&mut self, kind: ListStyle, items: &[&str]) -> KrillaResult<()> {
        if items.is_empty() || items.iter().any(|s| s.contains(super::HARD_BREAKS)) {
            return Err(InvalidTextAppearance(
                "expected a nonempty list of single-line items",
            ));
        }
        if !self.text.is_empty() {
            self.special("\n", SpanKind::Separator);
        }
        let mut block = String::new();
        for (i, item) in items.iter().enumerate() {
            if i != 0 {
                block.push('\n');
            }
            match kind {
                ListStyle::Ordered => write!(block, "{}. ", i + 1).unwrap(),
                ListStyle::Unordered => block.push_str("• "),
            }
            block.push_str(&item.replace('\t', " "));
        }
        self.special(&block, SpanKind::List(kind));
        Ok(())
    }

    fn after_list(&mut self) {
        if self
            .spans
            .last()
            .is_some_and(|s| matches!(s.kind, SpanKind::List(_)))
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

    /// Append a [span](Self::push_span).
    pub fn with_span(mut self, text: &str, style: RichTextStyle) -> Self {
        self.push_span(text, style);
        self
    }

    /// Return the normalized plain-text fallback.
    pub fn plain_text(&self) -> &str {
        &self.text
    }
}

impl FormField<kind::Text> {
    /// Set structured rich text and its plain fallback. This replaces any
    /// existing value and display override. `None` clears the value and flag.
    /// Requires PDF 1.5 or later. Password and comb fields are unsupported.
    pub fn set_rich_value(&mut self, value: Option<RichText>) {
        self.set_value(None);
        if let Some(RichText { text, spans }) = value {
            self.kind.value = Some(text);
            self.kind.rich_spans = Some(spans);
            self.flags.insert(FieldFlags::RICH_TEXT);
        }
    }

    /// Set a [rich text value](Self::set_rich_value).
    pub fn with_rich_value(mut self, value: Option<RichText>) -> Self {
        self.set_rich_value(value);
        self
    }

    pub(super) fn validate_rich_text(&self, version: PdfVersion) -> KrillaResult<()> {
        let Some(spans) = &self.kind.rich_spans else {
            return Ok(());
        };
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
            if !boundaries.any(|i| i == span.end) {
                return Err(InvalidTextAppearance("rich text style splits a grapheme"));
            }
            let part = &text[start..span.end];
            let style = span.style;
            let extended = style.paragraph != Paragraph::default();
            if span.needs_xfa_33() && version < PdfVersion::Pdf20 {
                return Err(InvalidTextAppearance(
                    "rich text lists and letter spacing require PDF 2.0",
                ));
            }
            if (extended || span.kind != SpanKind::Text)
                && (version < PdfVersion::Pdf16 || !self.flags.contains(FieldFlags::MULTILINE))
            {
                return Err(InvalidTextAppearance(
                    "rich paragraph layout requires a multiline field and PDF 1.6 or later",
                ));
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

pub(super) fn default_style(alignment: TextAlignment) -> &'static str {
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
    let style = style.unwrap_or_default();
    let p = style.paragraph;
    if style.alignment.is_none() && p == Paragraph::default() {
        out.push_str("<p>");
        return;
    }
    out.push_str(r#"<p style=""#);
    if let Some(alignment) = style.alignment {
        out.push_str(default_style(alignment));
    } else if let Some(all) = p.justify {
        out.push_str(if all {
            "text-align:justify-all"
        } else {
            "text-align:justify"
        });
    }
    let [top, right, bottom, left] = p.margins;
    for (name, value) in [
        ("margin-top", top),
        ("margin-right", right),
        ("margin-bottom", bottom),
        ("margin-left", left),
        ("text-indent", p.indent),
        ("line-height", p.leading.unwrap_or_default()),
    ] {
        if value.get() != 0. {
            if !out.ends_with('"') {
                out.push(';');
            }
            write!(out, "{name}:{}pt", value.get()).unwrap();
        }
    }
    out.push_str("\">");
}

// ISO 32000-1, §12.7.3.4, Tables 223–225.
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
    let api = if version == PdfVersion::Pdf20 {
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
            SpanKind::List(kind) => {
                let tag = if kind == ListStyle::Ordered {
                    "ol"
                } else {
                    "ul"
                };
                write!(out, "<{tag}>").unwrap();
                for item in part.split('\n') {
                    // Strip only the marker inserted by push_list.
                    let (_, content) = item.split_once(' ').unwrap();
                    out.push_str("<li>");
                    escape(&mut out, content, true);
                    out.push_str("</li>");
                }
                write!(out, "</{tag}>").unwrap();
                continue;
            }
            _ => {}
        }
        if !in_paragraph {
            paragraph(&mut out, Some(span.style));
            in_paragraph = true;
        }
        if span.kind == SpanKind::LineBreak {
            out.push_str("<br/>");
            continue;
        }
        let mut css = String::new();
        if span.style.spacing.get() != 0. {
            write!(css, "letter-spacing:{}pt;", span.style.spacing.get()).unwrap();
        }
        if let Some(font) = &span.font {
            font_css(&mut css, font, span.families.as_deref());
        }
        if let Some(size) = span.style.size {
            write!(css, "font-size:{}pt;", size.get()).unwrap();
        }
        if let Some(shift) = span.style.shift {
            write!(css, "vertical-align:{}pt;", shift.get()).unwrap();
        }
        if let Some(rgb::Color(r, g, b)) = span.style.color {
            write!(css, "color:#{r:02x}{g:02x}{b:02x};").unwrap();
        }
        if let Some(decoration) = span.style.decoration {
            css.push_str(match decoration {
                TextDecoration::Underline => "text-decoration:underline;",
                TextDecoration::LineThrough => "text-decoration:line-through;",
            });
        }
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
            if !css.is_empty() {
                write!(out, r#"<span style="{css}">"#).unwrap();
            }
            escape(&mut out, part, version == PdfVersion::Pdf20);
            if !css.is_empty() {
                out.push_str("</span>");
            }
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
fn escape(out: &mut String, part: &str, preserve: bool) {
    let mut chars = part.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            ' ' if preserve => {
                let mut end = i + 1;
                while chars.next_if(|&(_, ch)| ch == ' ').is_some() {
                    end += 1;
                }
                if end - i > 1 || i == 0 || end == part.len() {
                    out.push_str(r#"<span style="xfa-spacerun:yes">"#);
                    for _ in i..end {
                        out.push_str("&#160;");
                    }
                    out.push_str("</span>");
                } else {
                    out.push(' ');
                }
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}
