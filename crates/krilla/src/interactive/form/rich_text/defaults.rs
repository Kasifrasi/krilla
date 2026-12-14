//! Resolve rich text defaults once, after field inheritance and before layout.

use std::fmt::Write;

use tiny_skia_path::FiniteF32;

use super::{
    family, font_css, paragraph_css, uses_xfa_33, xml, Paragraph, RichText, RichTextStyle, Span,
    SpanKind,
};
use crate::color::{luma, rgb, RegularColor};
use crate::configure::PdfVersion;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::form::text_stream;
use crate::form::variable_text::{FormFont, VariableAppearanceData, VariableText};
use crate::paint::{InnerPaint, Paint};

/// The authored spans supply /RV. The initial drawing uses their resolved styles.
#[derive(Clone, Debug)]
pub(in crate::interactive::form) struct RichValue {
    pub(in crate::interactive::form) spans: Vec<Span>,
    pub(in crate::interactive::form) css: String,
    pub(in crate::interactive::form) xml: String,
    defaults: RichTextStyle,
}

impl RichText {
    /// Set the default formatting for this rich text field (PDF /DS).
    ///
    /// The field supplies the font family, weight, slant, stretch, alignment,
    /// fixed size and RGB or grayscale color. This style overrides the defaults
    /// for the rich value only. Per-span and paragraph settings take precedence.
    /// The default size is omitted when the editing size is automatic.
    ///
    /// Use the field's editing appearance to choose the default font face.
    /// For CMYK, supply an explicit RGB equivalent here if one is needed.
    pub fn with_default_style(mut self, style: RichTextStyle) -> Self {
        self.defaults = style;
        self
    }
}

impl RichValue {
    pub(super) fn new(spans: Vec<Span>, defaults: RichTextStyle) -> Self {
        Self {
            spans,
            defaults,
            css: String::new(),
            xml: String::new(),
        }
    }

    pub(in crate::interactive::form) fn prepare(
        &mut self,
        text: &str,
        variable: &VariableText,
        version: PdfVersion,
        multiline: bool,
    ) -> KrillaResult<()> {
        let defaults = self.defaults;
        if defaults.needs_xfa_33() && !uses_xfa_33(version) {
            return Err(InvalidTextAppearance(
                "extended rich text defaults require PDF 2.0",
            ));
        }
        if defaults.paragraph != Paragraph::default() && (!multiline || version < PdfVersion::Pdf16)
        {
            return Err(InvalidTextAppearance(
                "paragraph defaults require multiline text and PDF 1.6",
            ));
        }
        self.css = default_style(variable, defaults)?;
        // Keep authored spans sparse. A later change of /DS must still
        // apply to every property the author left unspecified in /RV.
        self.xml = xml(text, &self.spans, version);
        for span in &mut self.spans {
            span.style.inherit(defaults);
            if matches!(span.kind, SpanKind::Marker { .. }) {
                span.style.paragraph.indent = None;
            }
        }
        Ok(())
    }
}

impl RichTextStyle {
    fn inherit(&mut self, parent: Self) {
        self.color = self.color.or(parent.color);
        self.size = self.size.or(parent.size);
        self.shift = self.shift.or(parent.shift);
        self.spacing = self.spacing.or(parent.spacing);
        self.scale = self.scale.or(parent.scale);
        self.kerning = self.kerning.or(parent.kerning);
        if self.underline.is_none() && !self.line_through {
            self.underline = parent.underline;
            self.line_through = parent.line_through;
        }
        if self.alignment.is_none() && self.paragraph.justify.is_none() {
            self.alignment = parent.alignment;
            self.paragraph.justify = parent.paragraph.justify;
        }
        let p = &mut self.paragraph;
        p.margins = p.margins.or(parent.paragraph.margins);
        p.indent = p.indent.or(parent.paragraph.indent);
        p.leading = p.leading.or(parent.paragraph.leading);
    }
}

// Use the same typed serializers for /DS and /RV. Never put the resource
// alias from /DA or an unvalidated font metadata string into CSS.
fn default_style(variable: &VariableText, mut style: RichTextStyle) -> KrillaResult<String> {
    let VariableAppearanceData::Value(appearance) = &variable.appearance else {
        return Err(InvalidTextAppearance(
            "missing rich text editing appearance",
        ));
    };
    if style.paragraph.justify.is_none() {
        style.alignment.get_or_insert(variable.text_alignment);
    }
    let mut css = String::new();
    paragraph_css(&mut css, style);
    css.push(';');
    match &appearance.font {
        FormFont::Embedded(font) => {
            if family(font).is_some() {
                font_css(&mut css, font, None);
            }
        }
        FormFont::Standard(font) => {
            let name = font.base_font();
            let family = name.split('-').next().unwrap();
            let weight = if name.contains("Bold") { 700 } else { 400 };
            let slant = if name.contains("Italic") || name.contains("Oblique") {
                "italic"
            } else {
                "normal"
            };
            write!(css, "font-family:'{family}';font-weight:{weight};font-style:{slant};font-stretch:normal;").unwrap();
        }
    }
    if style.size.is_none() && appearance.font_size > 0. {
        style.size = FiniteF32::new(appearance.font_size);
    }
    if style.color.is_none() {
        style.color = match &appearance.paint {
            None => Some(rgb::Color::black()),
            Some(Paint(InnerPaint::Color(c))) => match c.to_regular() {
                RegularColor::Rgb(rgb) => Some(rgb),
                RegularColor::Luma(luma::Color(g)) => Some(rgb::Color::new(g, g, g)),
                RegularColor::Cmyk(_) => None,
            },
            _ => return Err(InvalidTextAppearance("rich text needs a solid color")),
        };
    }
    style.inline_css(&mut css);
    // A style string cannot be represented by an indirect text stream.
    if !text_stream::inline(&css) {
        return Err(InvalidTextAppearance("rich text default style is too long"));
    }
    Ok(css)
}
