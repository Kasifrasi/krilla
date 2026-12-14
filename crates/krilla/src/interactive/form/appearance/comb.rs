//! Cell layout for comb text widgets.

use super::{
    FieldFlags, FormField, InvalidTextAppearance, KrillaResult, Rect, Text, TextAlignment,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn validate(field: &FormField<Text>) -> KrillaResult<usize> {
    // ISO 32000-1, Table 228, Comb.
    if field
        .flags
        .intersects(FieldFlags::MULTILINE | FieldFlags::PASSWORD | FieldFlags::FILE_SELECT)
    {
        return Err(InvalidTextAppearance("incompatible comb field flags"));
    }
    let count = field
        .kind
        .max_length
        .filter(|&n| n > 0)
        .ok_or(InvalidTextAppearance(
            "comb fields require a positive MaxLen",
        ))? as usize;
    for value in field
        .kind
        .value
        .iter()
        .chain(&field.kind.default_value)
        .chain(&field.kind.display_value)
    {
        if value.contains(super::HARD_BREAKS) || value.graphemes(true).count() > count {
            return Err(InvalidTextAppearance("comb value does not fit the field"));
        }
    }
    Ok(count)
}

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
