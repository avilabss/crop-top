use avif_decode::{Decoder, Image};
use crop_top_core::{Encode, Picture, Qualities};
use ravif::{BitDepth, Encoder, Img};
use rgb::FromSlice;

use crate::{NotWritten, Opened, Refused};

pub(crate) fn read(file: &[u8], fits: impl Fn(u32, u32) -> Result<(), Refused>) -> Result<Opened, Refused> {
    // The library only takes files that call themselves AVIF first of all, and not those that do so further on. One that moves
    // has its first picture in it like any other.
    let mut file = file.to_vec();
    if let Some(kind) = file.get_mut(8..12) {
        kind.copy_from_slice(b"avif");
    }
    let parts = avif_parse::read_avif(&mut &file[..]).map_err(|_| Refused::Broken)?;
    let sizes = [parts.primary_item_metadata().map(Some), parts.alpha_item_metadata()];
    for size in sizes {
        if let Some(size) = size.map_err(|_| Refused::Broken)? {
            fits(size.max_frame_width.get(), size.max_frame_height.get())?;
        }
    }
    drop(parts);
    let image = Decoder::from_avif(&file).and_then(Decoder::to_image).map_err(|_| Refused::Broken)?;
    // The 8 high bits of 16.
    let high = |v: u16| (v >> 8) as u8;
    let (width, height, rgba) = match image {
        Image::Rgb8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, 255]).collect()),
        Image::Rgba8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()),
        Image::Gray8(i) => {
            (i.width(), i.height(), i.pixels().flat_map(|p| [p.value(), p.value(), p.value(), 255]).collect())
        }
        Image::Rgb16(i) => {
            (i.width(), i.height(), i.pixels().flat_map(|p| [high(p.r), high(p.g), high(p.b), 255]).collect())
        }
        Image::Rgba16(i) => {
            (i.width(), i.height(), i.pixels().flat_map(|p| [high(p.r), high(p.g), high(p.b), high(p.a)]).collect())
        }
        Image::Gray16(i) => (
            i.width(),
            i.height(),
            i.pixels()
                .flat_map(|p| {
                    let v = high(p.value());
                    [v, v, v, 255]
                })
                .collect::<Vec<u8>>(),
        ),
    };
    let (width, height) = (width as u32, height as u32);
    Ok(Opened::upright(Picture { width, height, rgba }))
}

pub struct Avif;

impl Encode for Avif {
    type Error = NotWritten;

    fn qualities(&self) -> Option<Qualities> {
        // 80 is the library's usual one. On a photo, 65 is 2 dB further from the original in three quarters of the bytes, and
        // 20 is 8 dB further in a fifth of them.
        Some(Qualities { lowest: 20, good: 65, usual: 80, highest: 100 })
    }

    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, NotWritten> {
        let pixels = Img::new(picture.rgba.as_rgba(), picture.width as usize, picture.height as usize);
        // Twice as fast as 8, for files that are 1 to 8 % larger. 10 takes 5 % more again and is hardly faster.
        let encoder = Encoder::new().with_quality(quality.into()).with_speed(9).with_bit_depth(BitDepth::Eight);
        let file = encoder.encode_rgba(pixels).map_err(NotWritten::because)?;
        Ok(file.avif_file)
    }
}
