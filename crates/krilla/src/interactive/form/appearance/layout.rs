//! Shared itemization for fitting, line breaking and drawing form text.
use super::*;
use crate::text::{cid::can_draw_fallback, KrillaGlyph};
use skrifa::{charmap::Charmap, MetadataProvider};
use std::ops::Range;
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_script::{Script, UnicodeScript};

pub(super) struct Run<'a> {
    pub font: Font,
    pub text: &'a str,
    pub glyphs: Vec<KrillaGlyph>,
    pub offset: usize,
    pub style: RichTextStyle,
}

impl Run<'_> {
    pub fn size(&self, default: f32) -> f32 {
        self.style.size.map_or(default, |size| size.get())
    }

    pub fn width(&self, size: f32) -> f32 {
        let size = self.size(size);
        self.glyphs.iter().map(|g| g.x_advance(size)).sum::<f32>() + self.tracking()
    }

    pub fn tracking(&self) -> f32 {
        if self.style.spacing.get() == 0. {
            return 0.;
        }
        let gaps = self
            .glyphs
            .windows(2)
            .filter(|pair| pair[0].text_range != pair[1].text_range)
            .count();
        gaps as f32 * self.style.spacing.get()
    }

    // Positions are stored in ems, whereas the requested tracking is absolute.
    // Adjust only the final glyph of a shaped cluster.
    pub fn apply_tracking(&mut self, size: f32) {
        let spacing = self.style.spacing.get();
        if spacing == 0. {
            return;
        }
        let delta = spacing / self.size(size);
        for i in 1..self.glyphs.len() {
            if self.glyphs[i - 1].text_range != self.glyphs[i].text_range {
                self.glyphs[i - 1].x_advance += delta;
            }
        }
        self.style.spacing = Default::default();
    }
}

pub(super) struct Layout<'f> {
    styles: &'f [rich_text::Span],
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
            styles: match content {
                Content::Text(_, _, styles) => styles,
                _ => &[],
            },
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
                Content::Text(s, _, spans) if !spans.is_empty() => {
                    // Explicit faces have their own metrics in extents(). An unused
                    // document fallback must not shrink a styled paragraph.
                    let mut start = 0;
                    for span in *spans {
                        if span.font.is_none() {
                            include(&s[start..span.end]);
                        }
                        start = span.end;
                    }
                }
                Content::Text(s, _, _) | Content::Comb(s, _) | Content::Caption(s) => include(s),
            }
        }
        layout
    }

    pub fn has_rich_metrics(&self) -> bool {
        self.styles.iter().any(|s| {
            s.font.is_some()
                || s.style.size.is_some()
                || s.style.shift.is_some()
                || s.style.spacing.get() != 0.
        })
    }

    // Use the same conservative leading for all rows, including wrapped rows.
    // The inherited size remains a minimum for blank lines.
    pub fn extents(&self, size: f32) -> (f32, f32) {
        let mut top = self.ascent / self.em * size;
        let mut bottom = self.descent / self.em * size;
        for span in self.styles {
            let (ascent, descent, em) = span
                .font
                .as_ref()
                .map_or((self.ascent, self.descent, self.em), |f| {
                    (f.ascent(), f.descent(), f.units_per_em())
                });
            let scale = span.style.size.map_or(size, |v| v.get()) / em;
            let shift = span.style.shift.map_or(0., |v| v.get());
            top = top.max(ascent * scale + shift);
            bottom = bottom.min(descent * scale + shift);
        }
        (top, bottom)
    }

    fn select(&self, grapheme: &str) -> usize {
        if self.fonts.len() == 1 {
            return 0;
        }
        self.fonts
            .iter()
            .position(|(_, map)| rich_text::covers(map, grapheme))
            .unwrap_or(0)
    }

    pub fn span_at(&self, index: usize) -> Option<&rich_text::Span> {
        self.styles
            .get(self.styles.partition_point(|s| s.end <= index))
    }

    pub fn shape<'a>(&self, text: &'a str) -> Vec<Run<'a>> {
        self.shape_line(&ParagraphBidiInfo::new(text, None), 0, 0..text.len())
    }

    // Resolve levels once per paragraph. A wrapped line starting in a number
    // or a neutral must not guess a new paragraph direction.
    pub fn shape_line<'a>(
        &self,
        para: &ParagraphBidiInfo<'a>,
        offset: usize,
        line: Range<usize>,
    ) -> Vec<Run<'a>> {
        if line.is_empty() {
            return vec![];
        }
        let text = &para.text[line.clone()];
        let levels = para.has_rtl().then(|| para.reordered_levels(line.clone()));
        let mut spans: Vec<Span> = Vec::new();
        let base = offset + line.start;
        let mut styles = &self.styles[self.styles.partition_point(|s| s.end <= base)..];
        for (start, cluster) in text.grapheme_indices(true) {
            while styles.first().is_some_and(|s| s.end <= base + start) {
                styles = &styles[1..];
            }
            // Paragraph settings affect line placement, not shaping. Keep
            // joining and ligatures intact across paragraph-only style changes.
            let style = styles
                .first()
                .map_or_else(RichTextStyle::default, |s| RichTextStyle {
                    alignment: None,
                    paragraph: Default::default(),
                    ..s.style
                });
            let font = styles
                .first()
                .and_then(|s| s.font.as_ref())
                .unwrap_or_else(|| self.fonts[self.select(cluster)].0);
            let level = levels
                .as_ref()
                .map_or(Level::ltr(), |v| v[line.start + start]);
            let script = cluster
                .chars()
                .map(|ch| ch.script())
                .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown));
            if let Some(span) = spans.last_mut() {
                if span.font == font
                    && span.style == style
                    && span.level == level
                    && (span.script.is_none() || script.is_none() || span.script == script)
                {
                    span.range.end += cluster.len();
                    span.script = span.script.or(script);
                    continue;
                }
            }
            spans.push(Span {
                style,
                range: start..start + cluster.len(),
                font,
                level,
                script,
            });
        }
        // Reorder whole spans. The shaper handles glyph order, ligatures
        // and mirrored characters inside each span.
        let levels: Vec<_> = spans.iter().map(|s| s.level).collect();
        ParagraphBidiInfo::reorder_visual(&levels)
            .into_iter()
            .map(|i| {
                let span = &spans[i];
                let font = span.font;
                let direction = if span.level.is_rtl() {
                    TextDirection::RightToLeft
                } else {
                    TextDirection::LeftToRight
                };
                let text = &text[span.range.clone()];
                Run {
                    style: span.style,
                    text,
                    font: font.clone(),
                    glyphs: naive_shape(text, font.clone(), direction),
                    offset: span.range.start,
                }
            })
            .collect()
    }
}

struct Span<'f> {
    style: RichTextStyle,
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
    use super::*;

    #[test]
    fn comb_reorders_clusters_without_reversing_digits() {
        assert_eq!(comb_cells("عَ12ب"), ["ب", "1", "2", "عَ"]);
        assert_eq!(comb_cells("a\u{301}בג"), ["a\u{301}", "ג", "ב"]);
        assert!(comb_cells("").is_empty());
    }
}
