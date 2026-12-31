//! The core for the browser. No logic here.

use crop_top_core as core;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Scaler(core::Scaler);

#[wasm_bindgen]
impl Scaler {
    #[wasm_bindgen(constructor)]
    pub fn new(source_width: u32, source_height: u32, width: u32, height: u32, on_white: bool) -> Self {
        Self(core::Scaler::new((source_width, source_height), (width, height), on_white))
    }

    pub fn push(&mut self, rgba: &[u8]) {
        self.0.push(rgba);
    }

    pub fn finish(self) -> Picture {
        Picture(self.0.finish())
    }
}

#[wasm_bindgen]
pub struct Picture(core::Picture);

#[wasm_bindgen]
impl Picture {
    #[wasm_bindgen(constructor)]
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Self {
        Self(core::Picture { width, height, rgba })
    }

    pub fn rgba(self) -> Vec<u8> {
        self.0.rgba
    }

    /// The limits are in bytes. Without a file when it can't get this small; `smallest` then says how small it got.
    pub fn jpeg_within(self, min: Option<usize>, max: Option<usize>, dpi: Option<u16>) -> Jpeg {
        Jpeg::new(core::encode_within(&self.0, core::Limits { min, max }, dpi).map(|e| (e, self.0)))
    }

    /// The same, but may make the picture smaller to meet the size.
    pub fn jpeg_to_fit(self, min: Option<usize>, max: Option<usize>, dpi: Option<u16>) -> Jpeg {
        Jpeg::new(core::encode_to_fit(self.0, core::Limits { min, max }, dpi))
    }
}

#[wasm_bindgen(getter_with_clone)]
pub struct Jpeg {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
    pub padding: usize,
    pub smallest: Option<usize>,
}

impl Jpeg {
    fn new(result: Result<(core::Encoded, core::Picture), core::TooSmall>) -> Self {
        match result {
            Ok((e, p)) => Self { width: p.width, height: p.height, bytes: e.bytes, padding: e.padding, smallest: None },
            Err(e) => Self { width: 0, height: 0, bytes: vec![], padding: 0, smallest: Some(e.smallest) },
        }
    }
}

#[wasm_bindgen(getter_with_clone)]
pub struct Hidden {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub taken: Option<String>,
    pub camera: Option<String>,
}

#[wasm_bindgen]
pub fn read_hidden(file: &[u8]) -> Hidden {
    let h = core::read_hidden(file);
    let (latitude, longitude) = h.place.unzip();
    Hidden { latitude, longitude, taken: h.taken, camera: h.camera }
}

/// Brings a finished file up to `min` bytes, see the core. As large as it was when that isn't possible.
#[wasm_bindgen]
pub fn fill(mut file: Vec<u8>, min: usize) -> Vec<u8> {
    core::fill(&mut file, min);
    file
}

#[wasm_bindgen]
pub fn set_png_resolution(mut png: Vec<u8>, dpi: u16) -> Vec<u8> {
    core::set_png_resolution(&mut png, dpi);
    png
}
