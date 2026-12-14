//! Blending.

/// How to blend source and backdrop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
#[allow(missing_docs)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    // Widget annotation dictionaries take a name directly. The pdf-writer
    // blend mode setter is specific to graphics state dictionaries.
    pub(crate) fn to_pdf_name(self) -> pdf_writer::Name<'static> {
        use pdf_writer::Name;
        match self {
            Self::Normal => Name(b"Normal"),
            Self::Multiply => Name(b"Multiply"),
            Self::Screen => Name(b"Screen"),
            Self::Overlay => Name(b"Overlay"),
            Self::Darken => Name(b"Darken"),
            Self::Lighten => Name(b"Lighten"),
            Self::ColorDodge => Name(b"ColorDodge"),
            Self::ColorBurn => Name(b"ColorBurn"),
            Self::HardLight => Name(b"HardLight"),
            Self::SoftLight => Name(b"SoftLight"),
            Self::Difference => Name(b"Difference"),
            Self::Exclusion => Name(b"Exclusion"),
            Self::Hue => Name(b"Hue"),
            Self::Saturation => Name(b"Saturation"),
            Self::Color => Name(b"Color"),
            Self::Luminosity => Name(b"Luminosity"),
        }
    }

    pub(crate) fn to_pdf(self) -> pdf_writer::types::BlendMode {
        match self {
            BlendMode::Normal => pdf_writer::types::BlendMode::Normal,
            BlendMode::Multiply => pdf_writer::types::BlendMode::Multiply,
            BlendMode::Screen => pdf_writer::types::BlendMode::Screen,
            BlendMode::Overlay => pdf_writer::types::BlendMode::Overlay,
            BlendMode::Darken => pdf_writer::types::BlendMode::Darken,
            BlendMode::Lighten => pdf_writer::types::BlendMode::Lighten,
            BlendMode::ColorDodge => pdf_writer::types::BlendMode::ColorDodge,
            BlendMode::ColorBurn => pdf_writer::types::BlendMode::ColorBurn,
            BlendMode::HardLight => pdf_writer::types::BlendMode::HardLight,
            BlendMode::SoftLight => pdf_writer::types::BlendMode::SoftLight,
            BlendMode::Difference => pdf_writer::types::BlendMode::Difference,
            BlendMode::Exclusion => pdf_writer::types::BlendMode::Exclusion,
            BlendMode::Hue => pdf_writer::types::BlendMode::Hue,
            BlendMode::Saturation => pdf_writer::types::BlendMode::Saturation,
            BlendMode::Color => pdf_writer::types::BlendMode::Color,
            BlendMode::Luminosity => pdf_writer::types::BlendMode::Luminosity,
        }
    }
}
