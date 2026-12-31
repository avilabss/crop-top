//! Writes the formats that are small in code but that no browser writes. A file of its own, because most
//! people never ask for them.

use crop_top_codecs as codecs;
use crop_top_core::Picture;
use wasm_bindgen::prelude::*;

fn picture(rgba: Vec<u8>, width: u32, height: u32) -> Picture {
    Picture { width, height, rgba }
}

#[wasm_bindgen]
pub fn write_gif(rgba: Vec<u8>, width: u32, height: u32, colours: u16) -> Result<Vec<u8>, JsError> {
    Ok(codecs::write_gif(&picture(rgba, width, height), colours)?)
}

#[wasm_bindgen]
pub fn write_png_with(rgba: Vec<u8>, width: u32, height: u32, colours: u16) -> Result<Option<Vec<u8>>, JsError> {
    Ok(codecs::write_png_with(&picture(rgba, width, height), colours)?)
}

#[wasm_bindgen]
pub fn write_tiff(rgba: Vec<u8>, width: u32, height: u32, dpi: Option<u16>) -> Result<Vec<u8>, JsError> {
    Ok(codecs::write_tiff(&picture(rgba, width, height), dpi)?)
}

#[wasm_bindgen]
pub fn write_bmp(rgba: Vec<u8>, width: u32, height: u32, dpi: Option<u16>) -> Result<Vec<u8>, JsError> {
    Ok(codecs::write_bmp(&picture(rgba, width, height), dpi)?)
}

#[wasm_bindgen]
pub fn write_ico(rgba: Vec<u8>, width: u32, height: u32, smaller_too: bool) -> Result<Vec<u8>, JsError> {
    Ok(codecs::write_ico(picture(rgba, width, height), smaller_too)?)
}
