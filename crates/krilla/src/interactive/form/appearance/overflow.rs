//! Optional fit checks for the final shaped artwork in widget coordinates.

use super::{Glyph, InvalidTextAppearance, KrillaResult, Point, Rect, Run};
use crate::form::variable_text::needs_glyph;
use crate::text::glyph::should_outline;

// A fitted line can differ from its target by a few rounding errors.
pub(super) fn exceeds(value: f32, limit: f32) -> bool {
    value > limit + 0.001
}

// Within a line, overlapping marks, joining glyphs and strikethrough are
// intentional. Across lines, compare the individual ink boxes, not the
// empty space between words, list labels, or the two lines of an underline.
pub(super) struct Ink {
    bounds: Rect,
    boxes: Vec<Rect>,
}

pub(super) fn check_overlap(mut rows: Vec<Ink>) -> KrillaResult<()> {
    // A shifted run can reach past the adjacent line. Sweep from the top
    // of the ink instead of assuming that baselines determine ink order.
    rows.sort_unstable_by(|a, b| a.bounds.top().total_cmp(&b.bounds.top()));
    for (i, row) in rows.iter().enumerate() {
        for next in &rows[i + 1..] {
            if !exceeds(row.bounds.bottom(), next.bounds.top()) {
                break;
            }
            if row.intersects(next) {
                return Err(InvalidTextAppearance("text overlaps another line"));
            }
        }
    }
    Ok(())
}

impl Ink {
    fn intersects(&self, next: &Self) -> bool {
        // Both slices are sorted by visual x, including RTL runs.
        let mut candidates = next.boxes.as_slice();
        for a in &self.boxes {
            while candidates
                .first()
                .is_some_and(|b| !exceeds(b.right(), a.left()))
            {
                candidates = &candidates[1..];
            }
            for b in candidates {
                if !exceeds(a.right(), b.left()) {
                    break;
                }
                if exceeds(b.right(), a.left())
                    && exceeds(a.bottom(), b.top())
                    && exceeds(b.bottom(), a.top())
                {
                    return true;
                }
            }
        }
        false
    }
}

pub(super) fn check_line(
    line: &[Run<'_>],
    mut x: f32,
    baseline: f32,
    size: f32,
    bounds: Rect,
    partial: bool,
    rows: Option<&mut Vec<Ink>>,
) -> KrillaResult<()> {
    let mut boxes = Vec::new();
    let mut record = |b: Rect| {
        if rows.is_some() {
            boxes.push(b);
        }
        exceeds(bounds.left(), b.left())
            || exceeds(b.right(), bounds.right())
            || exceeds(bounds.top(), b.top())
            || (!partial && exceeds(b.bottom(), bounds.bottom()))
    };
    for run in line {
        let font_size = run.size(size);
        let mut y = baseline - run.style.shift.map_or(0., |v| v.get());
        let sx = font_size * run.scale_x();
        let sy = font_size * run.scale_y();
        let mut clipped = false;
        super::decoration_rects(run, Point::from_xy(x, y), font_size, run.width(size), |b| {
            clipped |= record(b);
        });
        if clipped {
            return Err(InvalidTextAppearance(
                "text decoration exceeds widget bounds",
            ));
        }

        let em = run.font.units_per_em();
        let metrics = run.font.glyph_metrics();
        let mut left = x;
        for cluster in run.glyphs.chunk_by(|a, b| a.text_range() == b.text_range()) {
            let text = &run.text[cluster[0].text_range()];
            let visible = text
                .chars()
                .any(|c| needs_glyph(c) && !c.is_whitespace() && c != '\u{ad}');
            let mut ink = false;
            for glyph in cluster {
                let id = glyph.glyph_id();
                if visible && id.to_u32() == 0 {
                    return Err(InvalidTextAppearance(
                        "drawing font produced a missing glyph",
                    ));
                }
                // Color layers, bitmaps and SVG artwork can extend outside
                // the fallback outline. Its metrics cannot establish fit.
                let b = metrics.bounds(id.to_skrifa());
                if visible && (b.is_none() || !should_outline(&run.font, id)) {
                    return Err(InvalidTextAppearance("cannot verify glyph bounds"));
                }
                if let Some(b) = b.filter(|b| b.x_max > b.x_min && b.y_max > b.y_min) {
                    let ox = left + glyph.x_offset(sx);
                    let oy = y - glyph.y_offset(sy);
                    let rect = Rect::from_ltrb(
                        ox + b.x_min * sx / em,
                        oy - b.y_max * sy / em,
                        ox + b.x_max * sx / em,
                        oy - b.y_min * sy / em,
                    )
                    .filter(|r| r.width() > 0. && r.height() > 0.)
                    .ok_or(InvalidTextAppearance("cannot verify glyph bounds"))?;
                    if record(rect) {
                        return Err(InvalidTextAppearance("glyph exceeds widget bounds"));
                    }
                    ink = true;
                }
                left += glyph.x_advance(sx);
                y -= glyph.y_advance(sy);
            }
            // A cluster may contain an empty glyph for a joining control
            // or variation selector as well as a visible base glyph.
            if visible && !ink {
                return Err(InvalidTextAppearance("cannot verify glyph bounds"));
            }
        }
        x += run.width(size);
    }
    if let Some(rows) = rows {
        if let Some(bounds) = boxes.iter().copied().reduce(|mut a, b| {
            a.expand(&b);
            a
        }) {
            boxes.sort_unstable_by(|a, b| a.left().total_cmp(&b.left()));
            rows.push(Ink { bounds, boxes });
        }
    }
    Ok(())
}
