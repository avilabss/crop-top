//! Writes WebP for browsers that can't, which is Safari.

use wasm_bindgen::prelude::*;
use webp_lossy::{Config, Encoder};

/// `quality` is on the scale browsers use, 0 to 100.
#[wasm_bindgen]
pub fn write_webp(rgba: &[u8], width: u32, height: u32, quality: f32) -> Result<Vec<u8>, JsError> {
    // Over 3 photos of 1200 × 900 at 50 and 120 KB this method scored 1 to 2 points more on SSIMULACRA2 than
    // the encoder in Chrome, and no less than method 4, which takes over twice the time.
    Ok(Encoder::new(Config::new(quality).with_method(2)).encode_rgba(width, height, rgba)?)
}
