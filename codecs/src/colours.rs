use std::collections::HashMap;

use crop_top_core::Picture;
use quantette::deps::palette::{Srgb, cast};
use quantette::{ImageRef, PaletteSize, Pipeline};

/// A picture as a list of colours, and for each pixel its place in the list.
pub struct Indexed {
    pub colours: Vec<[u8; 3]>,
    pub pixels: Vec<u8>,
    /// The place in the list that stands for no colour at all.
    pub clear: Option<u8>,
}

/// With at most `most` colours, 2 to 256. Exact when the picture has no more than that. A pixel is either
/// there or clear, whichever is nearer.
pub fn reduce(picture: &Picture, most: u16) -> Indexed {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let there = |p: &[u8; 4]| p[3] >= 128;
    let any_clear = !pixels.iter().all(there);
    let most = most.clamp(2, 256) - u16::from(any_clear);
    let mut indexed = exact(pixels, there, most).unwrap_or_else(|| {
        // Clear pixels take the colour of the one before, so that they ask for none of their own.
        let mut last = [255; 3];
        let solid: Vec<[u8; 3]> = pixels.iter().map(|p| {
            if there(p) {
                last = [p[0], p[1], p[2]];
            }
            last
        }).collect();
        let solid: &[Srgb<u8>] = cast::from_array_slice(&solid);
        let image = ImageRef::new(picture.width, picture.height, solid).expect("a pixel for each place");
        let size = PaletteSize::try_from_u16(most).expect("2 to 256 colours, or one less beside a clear one");
        let found = Pipeline::new().palette_size(size).input_image(image).output_srgb8_indexed_image();
        Indexed { colours: found.palette().iter().map(|c| [c.red, c.green, c.blue]).collect(), pixels: found.indices().to_vec(), clear: None }
    });
    if any_clear {
        let clear = indexed.colours.len() as u8;
        indexed.colours.push([255; 3]);
        indexed.clear = Some(clear);
        for (at, _) in pixels.iter().enumerate().filter(|(_, p)| !there(p)) {
            indexed.pixels[at] = clear;
        }
    }
    indexed
}

fn exact(pixels: &[[u8; 4]], there: impl Fn(&[u8; 4]) -> bool, most: u16) -> Option<Indexed> {
    let mut places = HashMap::new();
    let mut colours = Vec::new();
    let mut indices = Vec::with_capacity(pixels.len());
    for p in pixels {
        if !there(p) {
            indices.push(0);
            continue;
        }
        let colour = [p[0], p[1], p[2]];
        let place = *places.entry(colour).or_insert_with(|| {
            colours.push(colour);
            colours.len() - 1
        });
        if colours.len() > most.into() {
            return None;
        }
        indices.push(place as u8);
    }
    Some(Indexed { colours, pixels: indices, clear: None })
}
