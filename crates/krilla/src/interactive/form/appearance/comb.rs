//! Cell layout for comb text widgets.

use super::{InvalidTextAppearance, KrillaResult, Rect, TextAlignment};

pub(super) fn layout(
    count: usize,
    used: usize,
    alignment: TextAlignment,
    bounds: Rect,
) -> KrillaResult<Vec<Rect>> {
    if used > count {
        return Err(InvalidTextAppearance("comb text exceeds available cells"));
    }
    // Match PDFBox's whole-cell offset, including odd amounts of free space.
    let first = match alignment {
        TextAlignment::Left => 0,
        TextAlignment::Center => (count - used) / 2,
        TextAlignment::Right => count - used,
    };
    // Allocate only occupied cells, even when MaxLen is very large.
    // Use the same inset box as fitting and clipping, including its origin.
    let edge =
        |i: usize| (bounds.left() as f64 + bounds.width() as f64 * i as f64 / count as f64) as f32;
    (first..first + used)
        .map(|i| {
            Rect::from_ltrb(edge(i), bounds.top(), edge(i + 1), bounds.bottom())
                .ok_or(InvalidTextAppearance("comb cell is too narrow"))
        })
        .collect()
}
