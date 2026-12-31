use crop_top_core::Picture;
use png::{BitDepth, ColorType, Compression, Encoder, EncodingError};

use crate::NotWritten;
use crate::colours::reduce;

/// A PNG with at most `colours` colours, 2 to 256, which makes it a fraction of the size. Nothing for a
/// picture with soft edges into transparency, which would get hard ones.
pub fn write_png_with(picture: &Picture, colours: u16) -> Result<Option<Vec<u8>>, NotWritten> {
    if picture.rgba.as_chunks::<4>().0.iter().any(|p| !matches!(p[3], 0 | 255)) {
        return Ok(None);
    }
    let indexed = reduce(picture, colours);
    // As many bits for a pixel as the colours need: 1, 2, 4 or 8.
    let (depth, bits) = match indexed.colours.len() {
        0..=2 => (BitDepth::One, 1),
        3..=4 => (BitDepth::Two, 2),
        5..=16 => (BitDepth::Four, 4),
        _ => (BitDepth::Eight, 8),
    };
    let packed: Vec<u8> = indexed.pixels
        .chunks_exact(picture.width as usize)
        .flat_map(|row| row.chunks(8 / bits))
        .map(|together| together.iter().enumerate().fold(0, |byte, (n, place)| byte | place << (8 - bits * (n + 1))))
        .collect();
    let write = || {
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, picture.width, picture.height);
        encoder.set_color(ColorType::Indexed);
        encoder.set_depth(depth);
        encoder.set_compression(Compression::High);
        if let Some(clear) = indexed.clear {
            encoder.set_trns((0..=clear).map(|place| if place == clear { 0 } else { 255 }).collect::<Vec<u8>>());
        }
        encoder.set_palette(indexed.colours.as_flattened().to_vec());
        encoder.write_header()?.write_image_data(&packed)?;
        Ok(Some(file))
    };
    write().map_err(|error: EncodingError| NotWritten::because(error))
}
