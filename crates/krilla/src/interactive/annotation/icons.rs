//! Push-button icon resources (ISO 32000-1, Tables 189 and 247).

use pdf_writer::Ref;

use super::{
    register_appearance_entry, NamedAppearanceStream, SimpleAppearanceStream, WidgetAnnotation,
    WidgetAnnotationKind, WidgetOptions,
};
use crate::chunk_container::ChunkContainer;
use crate::configure::PdfVersion;
use crate::error::KrillaResult;
use crate::geom::Rect;
use crate::num::NormalizedF32;
use crate::serialize::SerializeContext;
use crate::stream::Stream;

pub use pdf_writer::types::{IconScale, IconScaleType, TextPosition as ButtonTextPosition};

/// Artwork used by a reader when rebuilding a push button. The normal
/// icon is required. Rollover and pressed icons default to the normal one.
/// For authored appearances, supply matching artwork in the appearance
/// streams too. See [crate::form::FormField::new_widget_icon] for icon-only buttons.
pub struct ButtonIcons {
    normal: Stream,
    rollover: Option<Stream>,
    down: Option<Stream>,
    layout: Layout,
}

struct Layout {
    position: ButtonTextPosition,
    scale: IconScale,
    kind: IconScaleType,
    x: NormalizedF32,
    y: NormalizedF32,
    bounds: bool,
}

impl ButtonIcons {
    /// Center the icon, preserving its aspect ratio. Hide any caption.
    pub fn new(normal: Stream) -> Self {
        Self {
            normal,
            rollover: None,
            down: None,
            layout: Layout {
                position: ButtonTextPosition::IconOnly,
                scale: IconScale::Always,
                kind: IconScaleType::Proportional,
                x: NormalizedF32::new(0.5).unwrap(),
                y: NormalizedF32::new(0.5).unwrap(),
                bounds: false,
            },
        }
    }

    /// The icon shown while hovering over the button.
    pub fn with_rollover(mut self, icon: Stream) -> Self {
        self.rollover = Some(icon);
        self
    }

    /// The icon shown while pressing the button.
    pub fn with_down(mut self, icon: Stream) -> Self {
        self.down = Some(icon);
        self
    }

    /// Set the caption's position relative to the icon.
    pub fn with_text_position(mut self, position: ButtonTextPosition) -> Self {
        self.layout.position = position;
        self
    }

    /// Specify when and how to scale the icon.
    pub fn with_scaling(mut self, scale: IconScale, kind: IconScaleType) -> Self {
        self.layout.scale = scale;
        self.layout.kind = kind;
        self
    }

    /// Fractions of the leftover width and height placed to the left
    /// and below the icon respectively.
    pub fn with_alignment(mut self, x: NormalizedF32, y: NormalizedF32) -> Self {
        self.layout.x = x;
        self.layout.y = y;
        self
    }

    /// Include the border in the fitting rectangle (requires PDF 1.5).
    pub fn with_fit_bounds(mut self, bounds: bool) -> Self {
        self.layout.bounds = bounds;
        self
    }
}

impl WidgetAnnotation<NamedAppearanceStream> {
    /// Set the icon resources of a push button with manual appearances.
    /// This does not paint over the supplied appearance streams.
    pub fn with_button_icons(mut self, icons: ButtonIcons) -> Self {
        self.options.icons = Some(Box::new(icons));
        self
    }

    #[cfg(feature = "simple-text")]
    pub(crate) fn has_icons(&self) -> bool {
        self.options.icons.is_some()
    }
}

impl WidgetAnnotationKind {
    // Validate before registration: an object number from another document
    // could otherwise alias a local resource or even the widget itself.
    pub(crate) fn validate_streams(&self, sc: &SerializeContext) -> KrillaResult<()> {
        let settings = sc.serialize_settings();
        let check = |normal: &Stream, rollover: &Option<Stream>, down: &Option<Stream>| {
            if std::iter::once(normal)
                .chain(rollover)
                .chain(down)
                .all(|stream| stream.can_use_in(&settings))
            {
                Ok(())
            } else {
                Err(crate::error::KrillaError::InvalidWidget(
                    "widget appearance or icon uses resources from another document",
                ))
            }
        };
        let appearance = |a: &SimpleAppearanceStream| check(&a.normal, &a.rollover, &a.down);
        match self {
            Self::Simple(w) => appearance(&w.appearance),
            Self::Named(w) => {
                if let Some(icons) = &w.options.icons {
                    check(&icons.normal, &icons.rollover, &icons.down)?;
                }
                appearance(&w.appearance.appearance)
            }
            Self::DualState(w) => {
                appearance(&w.appearance.off.appearance)?;
                appearance(&w.appearance.on.appearance)
            }
        }
    }
}

impl crate::form::FormField<crate::form::kind::PushButton> {
    /// Use the same artwork for /AP and the icon-only /MK entry.
    /// Author the stream with the same aspect ratio as the widget.
    pub fn new_widget_icon(
        &self,
        rect: Rect,
        icon: Stream,
    ) -> WidgetAnnotation<NamedAppearanceStream> {
        self.new_widget(rect, icon.clone())
            .with_button_icons(ButtonIcons::new(icon))
    }
}

pub(super) struct RegisteredIcons {
    normal: Ref,
    rollover: Option<Ref>,
    down: Option<Ref>,
    layout: Layout,
}

impl WidgetOptions {
    pub(super) fn register_icons(
        mut self,
        sc: &mut SerializeContext,
        chunks: &mut ChunkContainer,
    ) -> KrillaResult<Self> {
        if let Some(icons) = self.icons.take() {
            if icons.layout.bounds && sc.serialize_settings().pdf_version() < PdfVersion::Pdf15 {
                return Err(crate::error::KrillaError::InvalidWidget(
                    "icon fit bounds require PDF 1.5",
                ));
            }
            let mut register = |stream| register_appearance_entry(sc, chunks, stream);
            self.captions.get_or_insert_with(Default::default).icons =
                Some(Box::new(RegisteredIcons {
                    normal: register(icons.normal),
                    rollover: icons.rollover.map(&mut register),
                    down: icons.down.map(register),
                    layout: icons.layout,
                }));
        }
        Ok(self)
    }
}

impl RegisteredIcons {
    pub(super) fn write(&self, mk: &mut pdf_writer::writers::AppearanceCharacteristics<'_>) {
        mk.normal_icon(self.normal);
        if let Some(icon) = self.rollover {
            mk.rollover_icon(icon);
        }
        if let Some(icon) = self.down {
            mk.alternate_icon(icon);
        }
        let layout = &self.layout;
        mk.text_position(layout.position);
        let mut fit = mk.icon_fit();
        fit.scale(layout.scale).scale_type(layout.kind);
        if layout.kind == IconScaleType::Proportional {
            fit.leftover_space(layout.x.get(), layout.y.get());
        }
        if layout.bounds {
            fit.fit_bounds(true);
        }
    }
}
