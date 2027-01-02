use std::io::Write;

use crop_top_core::Picture;
use png::{BitDepth, ColorType, Compression, Encoder, EncodingError, Info, PixelDimensions, Unit};

use crate::NotWritten;

/// A PNG that keeps every pixel, and says how large to print it.
pub fn write_png(picture: &Picture, dpi: Option<u16>) -> Result<Vec<u8>, NotWritten> {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let solid = pixels.iter().all(|p| p[3] == 255);
    let grey = pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2]);
    let (colour, channels): (_, &[usize]) = match (grey, solid) {
        (true, true) => (ColorType::Grayscale, &[0]),
        (true, false) => (ColorType::GrayscaleAlpha, &[0, 3]),
        (false, true) => (ColorType::Rgb, &[0, 1, 2]),
        (false, false) => (ColorType::Rgba, &[0, 1, 2, 3]),
    };
    let write = || {
        let mut file = Vec::new();
        let mut info = Info::with_size(picture.width, picture.height);
        info.color_type = colour;
        info.bit_depth = BitDepth::Eight;
        info.pixel_dims = dpi.map(|dpi| {
            // PNG counts in metres.
            let per_metre = (f64::from(dpi) / 0.0254).round() as u32;
            PixelDimensions { xppu: per_metre, yppu: per_metre, unit: Unit::Meter }
        });
        let mut encoder = Encoder::with_info(&mut file, info)?;
        encoder.set_compression(Compression::Balanced);
        let mut writer = encoder.write_header()?;
        // A few rows at a time, so that a large picture isn't in memory twice.
        let mut stream = writer.stream_writer()?;
        let mut row = Vec::with_capacity(picture.width as usize * channels.len());
        for pixels in pixels.chunks_exact(picture.width as usize) {
            row.clear();
            row.extend(pixels.iter().flat_map(|p| channels.iter().map(|c| p[*c])));
            stream.write_all(&row)?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok(file)
    };
    write().map_err(|error: EncodingError| NotWritten::because(error))
}
