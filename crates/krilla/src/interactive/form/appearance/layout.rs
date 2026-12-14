//! Shared itemization for fitting, line breaking and drawing form text.

use std::ops::Range;

use skrifa::{charmap::Charmap, MetadataProvider};
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use super::Content;
use crate::text::{
    cid::can_draw_fallback, shape::naive_shape, Font, Glyph, KrillaGlyph, TextDirection,
};

pub(super) struct Run<'a> {
    pub font: Font,
    pub text: &'a str,
    pub glyphs: Vec<KrillaGlyph>,
    pub offset: usize,
}

impl Run<'_> {
    pub fn width(&self, size: f32) -> f32 {
        self.glyphs.iter().map(|g| g.x_advance(size)).sum()
    }
}

pub(super) struct Layout<'f> {
    fonts: Vec<(&'f Font, Charmap<'f>)>,
    // All metrics use the primary font's units, including fallback extents.
    pub em: f32,
    pub ascent: f32,
    pub descent: f32,
    pub cap: f32,
    pub fit_height: f32,
    pub bbox_height: f32,
}

impl<'f> Layout<'f> {
    pub fn new(
        primary: &'f Font,
        fallback: &'f [Font],
        content: &Content<'f>,
        version: crate::configure::PdfVersion,
    ) -> Self {
        let fonts = std::iter::once(primary)
            .chain(
                fallback
                    .iter()
                    .filter(|font| can_draw_fallback(font, version)),
            )
            .map(|font| (font, font.font_ref().charmap()))
            .collect();
        let mut layout = Self {
            fonts,
            em: primary.units_per_em(),
            ascent: primary.ascent(),
            descent: primary.descent(),
            fit_height: primary.cap_height().unwrap_or(primary.ascent()) - primary.descent(),
            cap: primary.cap_height().unwrap_or(primary.ascent()),
            bbox_height: primary.bbox().height(),
        };
        // An unused fallback must not change the PDFBox-compatible size.
        if layout.fonts.len() > 1 {
            let mut include = |text: &str| {
                for cluster in text.graphemes(true) {
                    let i = layout.select(cluster);
                    if i != 0 {
                        let font = layout.fonts[i].0;
                        let scale = layout.em / font.units_per_em();
                        layout.ascent = layout.ascent.max(font.ascent() * scale);
                        layout.descent = layout.descent.min(font.descent() * scale);
                        layout.bbox_height = layout.bbox_height.max(font.bbox().height() * scale);
                        // Scripts without Latin capitals can use the full ascender.
                        layout.cap = layout.ascent + layout.descent;
                        layout.fit_height = layout.ascent - layout.descent;
                    }
                }
            };
            match content {
                Content::List(list) => list.options.iter().for_each(|o| include(o.label())),
                Content::Text(s, _) | Content::Comb(s, _) | Content::Caption(s) => include(s),
            }
        }
        layout
    }

    pub fn shape<'a>(&self, text: &'a str) -> Vec<Run<'a>> {
        self.shape_line(&ParagraphBidiInfo::new(text, None), 0..text.len())
    }

    // Resolve levels once per paragraph. A wrapped line starting in a number
    // or a neutral must not guess a new paragraph direction.
    pub fn shape_line<'a>(&self, para: &ParagraphBidiInfo<'a>, line: Range<usize>) -> Vec<Run<'a>> {
        if line.is_empty() {
            return vec![];
        }
        let text = &para.text[line.clone()];
        let levels = para.has_rtl().then(|| para.reordered_levels(line.clone()));
        let mut spans: Vec<Span> = Vec::new();
        for (start, cluster) in text.grapheme_indices(true) {
            let font = self.fonts[self.select(cluster)].0;
            let level = levels
                .as_ref()
                .map_or(Level::ltr(), |v| v[line.start + start]);
            let script = cluster
                .chars()
                .map(|ch| ch.script())
                .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown));
            if let Some(span) = spans.last_mut() {
                if span.font == font
                    && span.level == level
                    && (span.script.is_none() || script.is_none() || span.script == script)
                {
                    span.range.end += cluster.len();
                    span.script = span.script.or(script);
                    continue;
                }
            }
            spans.push(Span {
                range: start..start + cluster.len(),
                font,
                level,
                script,
            });
        }
        // Reorder whole spans. The shaper handles glyph order, ligatures
        // and mirrored characters inside each span.
        let levels: Vec<_> = spans.iter().map(|s| s.level).collect();
        let order = ParagraphBidiInfo::reorder_visual(&levels);
        order
            .iter()
            .map(|&i| {
                let span = &spans[i];
                let font = span.font;
                let direction = if span.level.is_rtl() {
                    TextDirection::RightToLeft
                } else {
                    TextDirection::LeftToRight
                };
                let text = &text[span.range.clone()];
                Run {
                    text,
                    font: font.clone(),
                    glyphs: naive_shape(text, font.clone(), direction),
                    offset: span.range.start,
                }
            })
            .collect()
    }

    fn select(&self, grapheme: &str) -> usize {
        if self.fonts.len() == 1 {
            return 0;
        }
        self.fonts
            .iter()
            .position(|(_, map)| {
                grapheme.chars().all(|c| {
                    let c = if c == '\t' { ' ' } else { c };
                    !crate::form::variable_text::needs_glyph(c)
                        || map.map(c).is_some_and(|g| g.to_u32() != 0)
                })
            })
            .unwrap_or(0)
    }
}

struct Span<'f> {
    range: Range<usize>,
    font: &'f Font,
    level: Level,
    script: Option<Script>,
}

// Comb widgets need one physical cell per grapheme, in visual order.
pub(super) fn comb_cells(text: &str) -> Vec<&str> {
    let para = ParagraphBidiInfo::new(text, None);
    let clusters: Vec<_> = text.grapheme_indices(true).collect();
    let levels: Vec<_> = clusters.iter().map(|(i, _)| para.levels[*i]).collect();
    ParagraphBidiInfo::reorder_visual(&levels)
        .into_iter()
        .map(|i| clusters[i].1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::comb_cells;

    #[test]
    fn comb_reorders_clusters_without_reversing_digits() {
        assert_eq!(comb_cells("عَ12ب"), ["ب", "1", "2", "عَ"]);
        assert_eq!(comb_cells("a\u{301}בג"), ["a\u{301}", "ג", "ב"]);
        assert!(comb_cells("").is_empty());
    }
}
