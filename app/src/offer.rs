use crate::{Format, MOST_ZOOM, SHAPES, Shape};

/// What there is to choose from, for the systems that can't see Rust's constants.
#[derive(uniffi::Record)]
pub struct Offer {
    pub shapes: Vec<Shape>,
    pub formats: Vec<FormatOffer>,
    /// How many of the formats stand in front, the rest behind "More".
    pub common_formats: u32,
    /// The least is 1.
    pub most_zoom: f64,
}

#[derive(uniffi::Record)]
pub struct FormatOffer {
    pub format: Format,
    pub name: String,
    /// Of its files, without the dot.
    pub ending: String,
}

#[uniffi::export]
pub fn offer() -> Offer {
    let formats =
        Format::ALL.map(|format| FormatOffer { format, name: format.name().into(), ending: format.ending().into() });
    Offer {
        shapes: SHAPES.into(),
        formats: formats.into(),
        common_formats: Format::COMMON as u32,
        most_zoom: MOST_ZOOM,
    }
}
