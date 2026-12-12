//! Vector-only button states. No symbol font or reader synthesis required.

use super::*;
use crate::annotation::DualStateAppearanceStream;
use crate::form::kind::{Checkbox, Radio};

impl FormField<Checkbox> {
    /// Create a checkbox with an outlined box and a check mark for the on state.
    pub fn new_widget_auto(&self, rect: Rect) -> WidgetAnnotation<DualStateAppearanceStream> {
        let mut widget = self.new_widget(rect, Stream::empty(), Stream::empty());
        widget.auto_style = Some(Automatic::Toggle);
        widget
    }
}

impl FormField<Radio> {
    /// Create a radio button with a ring and a solid dot for the on state.
    /// Use a distinct value for each button. The name `Off` is reserved.
    pub fn new_widget_auto(
        &self,
        rect: Rect,
        value: String,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        let mut widget = self.new_widget(rect, value, Stream::empty(), Stream::empty());
        widget.auto_style = Some(Automatic::Toggle);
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
        if checked {
            circle(&mut path, w * 0.5, h * 0.5, 0.26 * size);
        }
    } else {
        for inset in [0.04, 0.11] {
            let d = inset * size;
            path.push_rect(
                Rect::from_xywh(x + d, y + d, size - 2.0 * d, size - 2.0 * d)
                    .ok_or(InvalidTextAppearance("invalid checkbox dimensions"))?,
            );
        }
        if checked {
            path.move_to(x + 0.18 * size, y + 0.53 * size);
            for (dx, dy) in [
                (0.27, 0.44),
                (0.43, 0.60),
                (0.74, 0.24),
                (0.83, 0.32),
                (0.44, 0.78),
            ] {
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
