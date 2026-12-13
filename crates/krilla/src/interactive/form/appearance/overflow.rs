//! Optional fit checks for the final shaped artwork in widget coordinates.
use super::{Glyph, InvalidTextAppearance, KrillaResult, Rect, Run};

// A fitted line can differ from its target by a few rounding errors.
pub(super) fn exceeds(value: f32, limit: f32) -> bool {
    value > limit + 0.001
}

pub(super) fn check_line(
    line: &[Run<'_>],
    mut x: f32,
    baseline: f32,
    size: f32,
    bounds: Rect,
    partial: bool,
) -> KrillaResult<()> {
    for run in line {
        let font_size = run.size(size);
        let mut y = baseline - run.style.shift.map_or(0., |v| v.get());
        let sx = font_size * run.scale_x();
        let sy = font_size * run.scale_y();
        if let Some(path) =
            super::decoration(run, super::Point::from_xy(x, y), font_size, run.width(size))
        {
            let b = path.0.bounds();
            if exceeds(bounds.left(), b.left())
                || exceeds(b.right(), bounds.right())
                || exceeds(bounds.top(), b.top())
                || exceeds(b.bottom(), bounds.bottom())
            {
                return Err(InvalidTextAppearance(
                    "text decoration exceeds widget bounds",
                ));
            }
        }
        let em = run.font.units_per_em();
        let metrics = run.font.glyph_metrics();
        let mut left = x;
        for glyph in &run.glyphs {
            if let Some(b) = metrics.bounds(glyph.glyph_id().to_skrifa()) {
                let ox = left + glyph.x_offset(sx);
                let oy = y - glyph.y_offset(sy);
                if exceeds(bounds.left(), ox + b.x_min * sx / em)
                    || exceeds(ox + b.x_max * sx / em, bounds.right())
                    || (!partial
                        && (exceeds(bounds.top(), oy - b.y_max * sy / em)
                            || exceeds(oy - b.y_min * sy / em, bounds.bottom())))
                {
                    return Err(InvalidTextAppearance("glyph exceeds widget bounds"));
                }
            }
            left += glyph.x_advance(sx);
            y -= glyph.y_advance(sy);
        }
        x += run.width(size);
    }
    Ok(())
}
