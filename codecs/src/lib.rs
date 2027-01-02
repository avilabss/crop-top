//! Files to pixels and back, for the apps, and for the website what no browser does by itself.
//!
//! HEIC isn't here and won't be: its video codec is covered by patents, so only the system may open it.

#[cfg(feature = "avif")]
mod avif;
#[cfg(feature = "bmp")]
mod bmp;
#[cfg(any(feature = "gif", feature = "png-colours"))]
mod colours;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "ico")]
mod ico;
#[cfg(feature = "jxl")]
mod jxl;
#[cfg(feature = "png-colours")]
mod png;
#[cfg(feature = "read")]
mod png_exact;
#[cfg(feature = "read")]
mod read;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "tiff-read")]
mod tiff_read;
#[cfg(feature = "tiff-write")]
mod tiff_write;
#[cfg(feature = "webp")]
mod webp;

#[cfg(feature = "avif")]
pub use avif::Avif;
#[cfg(feature = "bmp")]
pub use bmp::write_bmp;
#[cfg(feature = "gif")]
pub use gif::write_gif;
#[cfg(feature = "ico")]
pub use ico::write_ico;
#[cfg(feature = "jxl")]
pub use jxl::JpegXl;
#[cfg(feature = "png-colours")]
pub use png::write_png_with;
#[cfg(feature = "read")]
pub use png_exact::write_png;
#[cfg(feature = "read")]
pub use read::{Opened, read, read_after, to_srgb};
#[cfg(feature = "tiff-read")]
pub use tiff_read::read_tiff;
#[cfg(feature = "tiff-write")]
pub use tiff_write::write_tiff;
#[cfg(feature = "webp")]
pub use webp::WebP;

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum Refused {
    /// Not a format we read, or a rare kind of it. The system may know it.
    #[error("the format isn't known")]
    Unknown,
    #[error("the file is damaged")]
    Broken,
    #[error("the picture has too many pixels")]
    TooLarge,
}

/// An encoder gave up, for lack of memory or because the format can't hold so many pixels.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("the picture couldn't be written: {0}")]
pub struct NotWritten(pub String);

impl NotWritten {
    #[allow(dead_code, reason = "a build with only the reader has no use for it")]
    fn because(error: impl std::fmt::Display) -> Self {
        Self(error.to_string())
    }
}
