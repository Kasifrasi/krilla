//! Evidence for the value in the normal appearance. Never infer text by
//! parsing the final stream or trusting an arbitrary glyph-to-text mapping.

use pdf_writer::types::FieldFlags;

use super::{overflow, Run};
use crate::annotation::WidgetAnnotationKind;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::form::kind::ComboBox;
use crate::form::rich_text::RichTextStyle;
use crate::form::{FieldKind, HARD_BREAKS};
use crate::geom::{Point, Rect};
use crate::text::Font;
use crate::text::KrillaGlyph;

impl ComboBox {
    pub(super) fn visible_value(&self) -> &str {
        self.custom_value
            .as_deref()
            .unwrap_or_else(|| self.value.map_or("", |i| self.options[i].label()))
    }
}

pub(super) fn check_value(
    widget: &WidgetAnnotationKind,
    field: &FieldKind,
    automatic: bool,
) -> KrillaResult<()> {
    let expected = match field {
        FieldKind::Text(f) => {
            let value = f.kind.value.as_deref().unwrap_or_default();
            if f.kind.display_value.as_deref().is_some_and(|s| s != value) {
                return Err(InvalidTextAppearance(
                    "display override differs from field value",
                ));
            }
            if f.flags.intersects(FieldFlags::COMB | FieldFlags::RICH_TEXT) {
                None
            } else {
                Some(value)
            }
        }
        FieldKind::ComboBox(f) => Some(f.kind.visible_value()),
        FieldKind::ListBox(_) | FieldKind::Checkbox(_) | FieldKind::Radio(_) => None,
        FieldKind::PushButton(_) | FieldKind::Signature(_) => return Ok(()),
    };
    if automatic {
        return Ok(());
    }
    let WidgetAnnotationKind::Simple(widget) = widget else {
        return Err(InvalidTextAppearance("cannot verify manual button states"));
    };
    let Some((actual, expected)) = widget.checked_text().zip(expected) else {
        return Err(InvalidTextAppearance(
            "cannot verify manual field appearance",
        ));
    };
    if actual != expected {
        return Err(InvalidTextAppearance("appearance differs from field value"));
    }
    Ok(())
}

// The byte offset is used only to detect intervening drawing operations.
// It is updated at the boundaries of /Tx and a single high-level draw_text.
// No other operation is allowed to contribute to or cover the value.
pub(crate) struct ValueTrace {
    pub(crate) offset: usize,
    bounds: Rect,
    text: Option<String>,
}

impl ValueTrace {
    pub(crate) fn new(offset: usize, bounds: Rect) -> Self {
        Self {
            offset,
            bounds,
            text: None,
        }
    }

    pub(crate) fn record(
        &mut self,
        start: Point,
        font: &Font,
        size: f32,
        text: &str,
        glyphs: &[KrillaGlyph],
    ) -> bool {
        if self.text.is_some()
            || !size.is_finite()
            || size <= 0.
            || text.contains(HARD_BREAKS)
            || (!text.is_empty() && glyphs.is_empty())
        {
            return false;
        }
        let run = Run {
            font: font.clone(),
            text,
            glyphs: glyphs.to_vec(),
            offset: 0,
            style: RichTextStyle::default(),
            track_next: false,
        };
        if overflow::check_line(&[run], start.x, start.y, size, self.bounds, false, None).is_err() {
            return false;
        }
        self.text = Some(text.to_owned());
        true
    }

    pub(crate) fn into_text(self) -> String {
        self.text.unwrap_or_default()
    }
}
