//! Safe, structured rich text for PDF 1.5 and later.
//!
//! The same spans supply the XHTML value (`/RV`), its plain fallback (`/V`)
//! and automatic widget artwork. Alignment comes from the field's resolved
//! quadding (`/Q`, also written to `/DS`). The normal text appearance controls
//! font, size and default paint. Custom artwork remains the caller's responsibility.
//!
//! Each line break starts a new paragraph and requires a multiline field.
//! This subset supports RGB colors and text decorations. It accepts neither
//! raw XML nor CSS, external resources or scripts.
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
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

/// Decoration applied to a span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextDecoration {
    /// A line below the text.
    Underline,
    /// A line through the text.
    LineThrough,
}

/// Inline formatting. Unspecified properties use the field's editing style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RichTextStyle {
    pub(super) color: Option<rgb::Color>,
    pub(super) decoration: Option<TextDecoration>,
}

impl RichTextStyle {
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

#[derive(Clone, Debug)]
pub(super) struct Span {
    pub(super) end: usize,
    pub(super) style: RichTextStyle,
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
        if text.is_empty() {
            return;
        }
        let text = text
            .replace("\r\n", "\n")
            .replace(['\r', '\u{85}', '\u{2028}', '\u{2029}'], "\n")
            .replace('\t', " ");
        self.text.push_str(&text);
        let end = self.text.len();
        if let Some(last) = self.spans.last_mut().filter(|s| s.style == style) {
            last.end = end;
        } else {
            self.spans.push(Span { end, style });
        }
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
        for span in spans {
            if !boundaries.any(|i| i == span.end) {
                return Err(InvalidTextAppearance("rich text style splits a grapheme"));
            }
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

// ISO 32000-1, §12.7.3.4, Tables 223–225. Use the same restricted vocabulary
// in every version. No interpolated user data is allowed in attributes.
pub(super) fn xml(text: &str, spans: &[Span], version: PdfVersion) -> String {
    let spec = match version {
        PdfVersion::Pdf14 => unreachable!("checked in field preflight"),
        PdfVersion::Pdf15 => "2.0",
        PdfVersion::Pdf16 => "2.2",
        PdfVersion::Pdf17 | PdfVersion::Pdf20 => "2.4",
    };
    let api = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".",
        env!("CARGO_PKG_VERSION_MINOR"),
        ".",
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let mut out = format!(
        r#"<body xmlns="http://www.w3.org/1999/xhtml" xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/" xfa:contentType="text/html" xfa:APIVersion="krilla:{api}" xfa:spec="{spec}"><p>"#
    );
    let mut start = 0;
    for span in spans {
        let mut css = String::new();
        if let Some(rgb::Color(r, g, b)) = span.style.color {
            write!(css, "color:#{r:02x}{g:02x}{b:02x};").unwrap();
        }
        if let Some(decoration) = span.style.decoration {
            css.push_str(match decoration {
                TextDecoration::Underline => "text-decoration:underline;",
                TextDecoration::LineThrough => "text-decoration:line-through;",
            });
        }
        for (index, part) in text[start..span.end].split('\n').enumerate() {
            if index != 0 {
                out.push_str("</p><p>");
            }
            if part.is_empty() {
                continue;
            }
            if !css.is_empty() {
                write!(out, r#"<span style="{css}">"#).unwrap();
            }
            for c in part.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    _ => out.push(c),
                }
            }
            if !css.is_empty() {
                out.push_str("</span>");
            }
        }
        start = span.end;
    }
    out.push_str("</p></body>");
    out
}
