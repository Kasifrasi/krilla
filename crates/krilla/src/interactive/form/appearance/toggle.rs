//! Vector-only button states. No symbol font or reader synthesis required.

use super::{Automatic, Frame};
use crate::annotation::DualStateAppearanceStream;
use crate::annotation::WidgetAnnotation;
use crate::chunk_container::ChunkContainer;
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::form::kind::{Checkbox, Radio};
use crate::form::FormField;
use crate::geom::{PathBuilder, Rect, Transform};
use crate::paint::{Fill, FillRule};
use crate::serialize::SerializeContext;
use crate::stream::{Stream, StreamBuilder};

/// Vector artwork for the selected state. No symbol font is required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleSymbol {
    /// A check mark.
    Check,
    /// A solid disk.
    Circle,
    /// A solid square.
    Square,
    /// Two crossing diagonal strokes.
    Cross,
    /// A solid diamond.
    Diamond,
}

impl FormField<Checkbox> {
    /// Create a checkbox with an outlined box and a check mark for the on state.
    pub fn new_widget_auto(&self, rect: Rect) -> WidgetAnnotation<DualStateAppearanceStream> {
        self.new_widget_with_symbol(rect, ToggleSymbol::Check)
    }

    /// Choose the mark drawn in the checked state.
    pub fn new_widget_with_symbol(
        &self,
        rect: Rect,
        symbol: ToggleSymbol,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        let mut widget = self.new_widget(rect, Stream::empty(), Stream::empty());
        widget.auto_style = Some(Automatic::Toggle(symbol));
        widget
    }
}

impl FormField<Radio> {
    /// Create a radio button with a ring and a solid dot for the on state.
    /// Use a distinct value for each button unless
    /// [radios in unison](Self::set_radios_in_unison) is enabled.
    /// The name `Off` is reserved.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        value: String,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        self.new_widget_with_symbol(rect, value, ToggleSymbol::Circle)
    }

    /// Choose the mark drawn in the selected state.
    pub fn new_widget_with_symbol(
        &self,
        rect: Rect,
        value: String,
        symbol: ToggleSymbol,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        let mut widget = self.new_widget(rect, value, Stream::empty(), Stream::empty());
        widget.auto_style = Some(Automatic::Toggle(symbol));
        widget
    }
}

fn circle(path: &mut PathBuilder, x: f32, y: f32, r: f32) {
    // Cubic approximation of four quarter circles.
    let k = 0.5522848 * r;
    path.move_to(x + r, y);
    path.cubic_to(x + r, y + k, x + k, y + r, x, y + r);
    path.cubic_to(x - k, y + r, x - r, y + k, x - r, y);
    path.cubic_to(x - r, y - k, x - k, y - r, x, y - r);
    path.cubic_to(x + k, y - r, x + r, y - k, x + r, y);
    path.close();
}

pub(super) fn draw(
    frame: Frame,
    radio: bool,
    symbol: ToggleSymbol,
    checked: bool,
    sc: &mut SerializeContext,
    chunks: &mut ChunkContainer,
) -> KrillaResult<Stream> {
    let (w, h) = (frame.local.width(), frame.local.height());
    let size = w.min(h) - 2.0 * frame.border_width();
    let (x, y) = ((w - size) * 0.5, (h - size) * 0.5);
    let mut path = PathBuilder::new();
    if radio {
        for r in [0.48, 0.41] {
            circle(&mut path, w * 0.5, h * 0.5, r * size);
        }
    } else {
        for inset in [0.04, 0.11] {
            let d = inset * size;
            path.push_rect(
                Rect::from_xywh(x + d, y + d, size - 2.0 * d, size - 2.0 * d)
                    .ok_or(InvalidTextAppearance("invalid checkbox dimensions"))?,
            );
        }
    }
    if checked {
        let points: &[(f32, f32)] = match symbol {
            ToggleSymbol::Check => &[
                (0.18, 0.53),
                (0.27, 0.44),
                (0.43, 0.60),
                (0.74, 0.24),
                (0.83, 0.32),
                (0.44, 0.78),
            ],
            ToggleSymbol::Square => &[(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)],
            ToggleSymbol::Diamond => &[(0.5, 0.17), (0.83, 0.5), (0.5, 0.83), (0.17, 0.5)],
            ToggleSymbol::Cross => &[
                (0.23, 0.32),
                (0.32, 0.23),
                (0.50, 0.41),
                (0.68, 0.23),
                (0.77, 0.32),
                (0.59, 0.50),
                (0.77, 0.68),
                (0.68, 0.77),
                (0.50, 0.59),
                (0.32, 0.77),
                (0.23, 0.68),
                (0.41, 0.50),
            ],
            ToggleSymbol::Circle => {
                circle(&mut path, w * 0.5, h * 0.5, 0.26 * size);
                &[]
            }
        };
        if let Some((&(first_x, first_y), rest)) = points.split_first() {
            path.move_to(x + first_x * size, y + first_y * size);
            for &(dx, dy) in rest {
                path.line_to(x + dx * size, y + dy * size);
            }
            path.close();
        }
    }
    let path = path
        .finish()
        .ok_or(InvalidTextAppearance("empty button outline"))?;
    let mut builder = StreamBuilder::new(sc, chunks, Transform::identity());
    let mut surface = builder.surface_with_bbox(frame.bounds);
    frame.start(&mut surface, false);
    surface.set_fill(Some(Fill {
        rule: FillRule::EvenOdd,
        ..Default::default()
    }));
    surface.draw_path(&path);
    frame.end(&mut surface);
    surface.finish();
    let mut stream = builder.finish();
    stream.bbox = frame.bounds;
    Ok(stream)
}
