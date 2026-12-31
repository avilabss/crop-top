//! Reads the layout of a HEIC photo. A file of its own, because only browsers that can't open HEIC
//! need it, and the format's parser is larger than everything else together.

use crop_top_core as core;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(getter_with_clone)]
pub struct Heic {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    /// Offset and length of each tile, one after the other.
    pub tiles: Vec<f64>,
    pub codec: String,
    pub description: Vec<u8>,
    pub turns: u8,
    /// Numbered as in ITU-T H.273.
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

#[wasm_bindgen]
pub fn read_heic(file: &[u8]) -> Option<Heic> {
    let h = core::read_heic(file)?;
    Some(Heic {
        width: h.width,
        height: h.height,
        tile_width: h.tile_width,
        tile_height: h.tile_height,
        tiles: h.tiles.iter().flat_map(|t| [t.offset as f64, t.length as f64]).collect(),
        codec: h.codec,
        description: h.description,
        turns: h.turns,
        primaries: h.colour.0,
        transfer: h.colour.1,
        matrix: h.colour.2,
        full_range: h.colour.3,
    })
}
