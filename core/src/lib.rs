//! What Crop Top does to a picture, without a screen: fit it into a frame, meet a file size
//! exactly, and tell what a file says about its owner. Decoding is the platform's job, so pictures
//! come in as rows of RGBA pixels.

mod fill;
mod heic;
mod hidden;
mod jpeg;
mod meet;
mod place;
mod png;
mod scale;

pub use fill::fill;
pub use heic::{Heic, Tile, read_heic};
pub use hidden::{Hidden, read_hidden};
pub use jpeg::{Encoded, FileUnit, Limits, TooSmall, encode_to_fit, encode_within};
pub use meet::{Encode, Met, Qualities, meet};
pub use place::{Crop, Placement, read_rows};
pub use png::set_png_resolution;
pub use scale::{Scaler, resize};

/// Pixels in rows without padding: red, green, blue and alpha, not premultiplied.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
