//! Cell layout for comb text widgets.

use super::{InvalidTextAppearance, KrillaResult, Rect, TextAlignment};

pub(super) fn layout(
    count: usize,
    used: usize,
    alignment: TextAlignment,
    bounds: Rect,
) -> KrillaResult<Vec<Rect>> {
    // Match PDFBox's whole-cell offset, including odd amounts of free space.
    let first = match alignment {
        TextAlignment::Left => 0,
        TextAlignment::Center => (count - used) / 2,
        TextAlignment::Right => count - used,
    };
    // Allocate only occupied cells, even when MaxLen is very large.
    let edge = |i: usize| (bounds.width() as f64 * i as f64 / count as f64) as f32;
    (first..first + used)
        .map(|i| {
            Rect::from_ltrb(edge(i), 0.0, edge(i + 1), bounds.height())
                .filter(|cell| cell.width() > 0.0)
                .ok_or(InvalidTextAppearance("comb cell is too narrow"))
        })
        .collect()
}
