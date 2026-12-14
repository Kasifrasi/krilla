//! Map local drawing coordinates to the physical annotation rectangle.
use super::*;
use crate::annotation::{BorderStyle, WidgetRotation, WidgetStyle};
use crate::color::rgb;
use crate::paint::{Stroke, StrokeDash};
use crate::surface::Surface;

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub bounds: Rect,
    pub local: Rect,
    style: WidgetStyle,
    transform: Option<Transform>,
}

impl Frame {
    pub fn new(rect: Rect, style: WidgetStyle) -> KrillaResult<Self> {
        style.validate(rect)?;
        let (w, h) = (rect.width(), rect.height());
        let bounds =
            Rect::from_xywh(0., 0., w, h).ok_or(InvalidTextAppearance("invalid bounds"))?;
        let (width, height, transform) = match style.rotation {
            WidgetRotation::None => (w, h, None),
            WidgetRotation::Deg90 => (h, w, Some(Transform::from_row(0., -1., 1., 0., 0., h))),
            WidgetRotation::Deg180 => (w, h, Some(Transform::from_row(-1., 0., 0., -1., w, h))),
            WidgetRotation::Deg270 => (h, w, Some(Transform::from_row(0., 1., -1., 0., w, 0.))),
        };
        let local = Rect::from_xywh(0., 0., width, height)
            .ok_or(InvalidTextAppearance("invalid bounds"))?;
        Ok(Self {
            bounds,
            local,
            style,
            transform,
        })
    }

    pub fn border_width(self) -> f32 {
        self.style.border.map_or(0., |b| b.width)
    }

    pub fn start(self, surface: &mut Surface<'_>, button: bool) {
        if let Some(transform) = self.transform {
            surface.push_transform(&transform);
        }
        if let Some(color) = self
            .style
            .background
            .or_else(|| button.then_some(rgb::Color::new(222, 229, 238)))
        {
            let mut background = PathBuilder::new();
            background.push_rect(self.local);
            surface.set_fill(Some(Fill {
                paint: color.into(),
                ..Fill::default()
            }));
            surface.draw_path(&background.finish().unwrap());
        }
        // A zero-width stroke would draw a device hairline.
        if let Some(border) = self.style.visible_border() {
            let d = border.width * 0.5;
            let (w, h) = (self.local.width(), self.local.height());
            let mut line = PathBuilder::new();
            if border.style == BorderStyle::Underline {
                line.move_to(0., h - d);
                line.line_to(w, h - d);
            } else {
                line.push_rect(Rect::from_ltrb(d, d, w - d, h - d).unwrap());
            }
            surface.set_fill(None);
            surface.set_stroke(Some(Stroke {
                paint: border.color.into(),
                width: border.width,
                dash: (border.style == BorderStyle::Dashed).then(|| StrokeDash {
                    array: vec![3., 3.],
                    offset: 0.,
                }),
                ..Stroke::default()
            }));
            surface.draw_path(&line.finish().unwrap());
            surface.set_stroke(None);
        }
    }

    pub fn end(self, surface: &mut Surface<'_>) {
        if self.transform.is_some() {
            surface.pop();
        }
    }
}
