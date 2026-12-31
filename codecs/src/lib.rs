//! The formats that neither a browser nor every system reads or writes by itself.

#[cfg(feature = "bmp")]
mod bmp;
#[cfg(any(feature = "gif", feature = "png-colours"))]
mod colours;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "ico")]
mod ico;
#[cfg(feature = "png-colours")]
mod png;
#[cfg(feature = "tiff-read")]
mod tiff_read;
#[cfg(feature = "tiff-write")]
mod tiff_write;

#[cfg(feature = "bmp")]
pub use bmp::write_bmp;
#[cfg(feature = "gif")]
pub use gif::write_gif;
#[cfg(feature = "ico")]
pub use ico::write_ico;
#[cfg(feature = "png-colours")]
pub use png::write_png_with;
#[cfg(feature = "tiff-read")]
pub use tiff_read::read_tiff;
#[cfg(feature = "tiff-write")]
pub use tiff_write::write_tiff;

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum Refused {
    /// Not a format we read, or a rare kind of it.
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
