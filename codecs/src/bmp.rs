use crop_top_core::Picture;
use image::ExtendedColorType;
use image::codecs::bmp::BmpEncoder;

use crate::NotWritten;

/// 24 bits for a pixel and not compressed, which every program reads. That has no transparency, so the
/// picture should come without.
pub fn write_bmp(picture: &Picture, dpi: Option<u16>) -> Result<Vec<u8>, NotWritten> {
    let rgb: Vec<u8> = picture.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut file = Vec::new();
    BmpEncoder::new(&mut file)
        .encode(&rgb, picture.width, picture.height, ExtendedColorType::Rgb8)
        .map_err(NotWritten::because)?;
    if let Some(dpi) = dpi {
        // Pixels for each metre, across and down, which the library leaves empty.
        let per_metre = ((f64::from(dpi) / 0.0254).round() as u32).to_le_bytes();
        file[38..42].copy_from_slice(&per_metre);
        file[42..46].copy_from_slice(&per_metre);
    }
    Ok(file)
}
