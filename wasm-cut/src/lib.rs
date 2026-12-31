//! Taking a background away, for the browser. A file of its own, since most people never need it.

use crop_top_core as core;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Cutout(core::Cutout);

#[wasm_bindgen]
impl Cutout {
    /// Both `small`, the whole photo as RGBA, and `alpha`, the mask, have `width` × `height` pixels.
    #[wasm_bindgen(constructor)]
    pub fn new(small: Vec<u8>, alpha: Vec<u8>, width: u32, height: u32, shape: f32) -> Self {
        Self(core::Cutout::new(&core::Picture { width, height, rgba: small }, &core::Mask { width, height, alpha }, shape))
    }

    /// `points` are across and down in turn.
    pub fn draw(&mut self, keep: bool, radius: f32, points: &[f32]) {
        let points = points.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).collect();
        self.0.draw(&core::Stroke { keep, radius, points });
    }

    pub fn wipe(&mut self) {
        self.0.wipe();
    }

    /// Changes a picture `across` pixels wide. `x`, `y`, `width` and `height` are the part of the photo it shows, in
    /// shares of its sides once it's turned. The colour behind is 0xRRGGBB, or transparent without one.
    #[expect(clippy::too_many_arguments, reason = "JavaScript would have to free an object for them")]
    pub fn apply(&self, rgba: Vec<u8>, across: u32, x: f64, y: f64, width: f64, height: f64, turns: u8, behind: Option<u32>) -> Vec<u8> {
        let behind = behind.map(|colour| { let [_, r, g, b] = colour.to_be_bytes(); [r, g, b] });
        let mut picture = core::Picture { width: across, height: rgba.len() as u32 / 4 / across, rgba };
        self.0.apply(&mut picture, core::Part { x, y, width, height }, turns, behind);
        picture.rgba
    }
}
