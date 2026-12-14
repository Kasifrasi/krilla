//! Map local drawing coordinates to the physical annotation rectangle.

use crate::annotation::{BorderStyle, WidgetAnnotation, WidgetRotation, WidgetStyle};
use crate::color::{rgb, Color, RegularColor};
use crate::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use crate::geom::{PathBuilder, Rect, Transform};
use crate::paint::{Fill, Stroke, StrokeDash};
use crate::surface::Surface;

#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    pub bounds: Rect,
    pub local: Rect,
    style: WidgetStyle,
    background: Option<Option<RegularColor>>,
    border_color: Option<RegularColor>,
    dashes: Option<&'a [f32]>,
    transform: Option<Transform>,
}

impl<'a> Frame<'a> {
    pub fn new<T>(rect: Rect, widget: &'a WidgetAnnotation<T>) -> KrillaResult<Self> {
        let style = widget.style;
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
            dashes: widget.border_dashes()?,
            background: widget.frame_background(),
            border_color: widget.frame_border_color(),
        })
    }

    pub fn border_width(self) -> f32 {
        self.style.border.map_or(0., |b| b.inset())
    }

    pub fn start(self, surface: &mut Surface<'_>, button: bool) {
        if let Some(transform) = self.transform {
            surface.push_transform(&transform);
        }
        let background = self
            .background
            .unwrap_or_else(|| button.then_some(rgb::Color::new(222, 229, 238).into()));
        if let Some(color) = background {
            let mut background = PathBuilder::new();
            background.push_rect(self.local);
            surface.set_fill(Some(Fill {
                paint: Color::from(color).into(),
                ..Fill::default()
            }));
            surface.draw_path(&background.finish().unwrap());
        }
        // A zero-width stroke would draw a device hairline.
        if let (Some(border), Some(color)) = (self.style.visible_border(), self.border_color) {
            let d = border.width * 0.5;
            let (w, h) = (self.local.width(), self.local.height());
            if matches!(border.style, BorderStyle::Beveled | BorderStyle::Inset) {
                let base = match background {
                    Some(RegularColor::Rgb(c)) => c,
                    _ => rgb::Color::white(),
                };
                self.shade(
                    surface,
                    base,
                    border.width,
                    border.style == BorderStyle::Inset,
                );
            }
            let mut line = PathBuilder::new();
            if border.style == BorderStyle::Underline {
                line.move_to(0., h - d);
                line.line_to(w, h - d);
            } else {
                line.push_rect(Rect::from_ltrb(d, d, w - d, h - d).unwrap());
            }
            surface.set_fill(None);
            surface.set_stroke(Some(Stroke {
                paint: Color::from(color).into(),
                width: border.width,
                dash: self.dashes.map(|pattern| StrokeDash {
                    array: pattern.to_vec(),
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

    // Two complementary L-shaped faces inside the outline. Inset reverses
    // the lighting. Work in local coordinates so the relief rotates too.
    fn shade(self, surface: &mut Surface<'_>, base: rgb::Color, d: f32, inset: bool) {
        let (w, h) = (self.local.width(), self.local.height());
        let inner = 2. * d;
        for top_left in [true, false] {
            let tint = if top_left != inset { 128 } else { 0 };
            let mix = |component: u8| component / 2 + tint;
            let color = rgb::Color::new(mix(base.red()), mix(base.green()), mix(base.blue()));
            let mut face = PathBuilder::new();
            face.move_to(d, h - d);
            if top_left {
                face.line_to(d, d);
            } else {
                face.line_to(w - d, h - d);
            }
            face.line_to(w - d, d);
            face.line_to(w - inner, inner);
            if top_left {
                face.line_to(inner, inner);
            } else {
                face.line_to(w - inner, h - inner);
            }
            face.line_to(inner, h - inner);
            face.close();
            surface.set_fill(Some(Fill {
                paint: color.into(),
                ..Fill::default()
            }));
            surface.draw_path(&face.finish().unwrap());
        }
    }
}
