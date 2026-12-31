use std::io::Cursor;

use crop_top_core::Picture;
use tiff::encoder::{Compression, ImageEncoder, Predictor, Rational, TiffEncoder, TiffKindStandard, colortype::{ColorType, RGB8, RGBA8}};
use tiff::tags::{ExtraSamples, ResolutionUnit, Tag};
use tiff::TiffResult;

use crate::NotWritten;

/// Keeps every pixel. LZW, since scanners and printing programs of every age read it.
pub fn write_tiff(picture: &Picture, dpi: Option<u16>) -> Result<Vec<u8>, NotWritten> {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let write = || -> TiffResult<Vec<u8>> {
        let mut file = Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut file)?.with_compression(Compression::Lzw).with_predictor(Predictor::Horizontal);
        let (width, height) = (picture.width, picture.height);
        if pixels.iter().all(|p| p[3] == 255) {
            let rgb: Vec<u8> = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            let mut image = encoder.new_image::<RGB8>(width, height)?;
            note_resolution(&mut image, dpi);
            image.write_data(&rgb)?;
        } else {
            let mut image = encoder.new_image::<RGBA8>(width, height)?;
            // By hand: with the library's own way to say it, 0.11 mixes up the channels of a predicted row.
            image.encoder().write_tag(Tag::ExtraSamples, ExtraSamples::UnassociatedAlpha.to_u16())?;
            note_resolution(&mut image, dpi);
            image.write_data(&picture.rgba)?;
        }
        Ok(file.into_inner())
    };
    write().map_err(NotWritten::because)
}

fn note_resolution<C: ColorType>(image: &mut ImageEncoder<'_, &mut Cursor<Vec<u8>>, C, TiffKindStandard>, dpi: Option<u16>) {
    if let Some(dpi) = dpi {
        image.resolution(ResolutionUnit::Inch, Rational { n: dpi.into(), d: 1 });
    }
}
