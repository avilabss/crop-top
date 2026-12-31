//! Opens a TIFF. A file of its own, because only Safari can do it by itself, and few people have one.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(getter_with_clone)]
pub struct Opened {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The first page. `most` is in pixels, and stops before memory is taken for more.
#[wasm_bindgen]
pub fn read_tiff(file: &[u8], most: f64) -> Result<Opened, JsError> {
    let fits = |width, height| if f64::from(width) * f64::from(height) <= most { Ok(()) } else { Err(crop_top_codecs::Refused::TooLarge) };
    let picture = crop_top_codecs::read_tiff(file, fits)?;
    Ok(Opened { width: picture.width, height: picture.height, rgba: picture.rgba })
}
