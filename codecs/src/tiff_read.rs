use std::borrow::Cow;
use std::io::Cursor;

use crop_top_core::Picture;
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;
use tiff::{ColorType, TiffError};

use crate::Refused;

/// What the pixels may take while they're as the file has them: 178 megapixels of colour in 16 bits. A browser
/// gives WebAssembly 4 GB at most, which also has to hold the file and the result.
const MOST_BYTES: usize = 1 << 30;

/// Opens the first page of a TIFF: grey, colour, CMYK or with a list of colours, in 1 to 16 bits or as
/// numbers with a point, however it's compressed except as WebP or Zstandard. Refused as unknown are Lab,
/// whole numbers of more than 16 bits, and lists of more than 256 colours or in files made for more than 4 GB.
///
/// `fits` is asked before memory is taken for the pixels. They come out upright and in sRGB.
pub fn read_tiff(file: &[u8], fits: impl Fn(u32, u32) -> Result<(), Refused>) -> Result<Picture, Refused> {
    let (file, listed) = as_grey(file);
    let mut limits = Limits::default();
    limits.decoding_buffer_size = MOST_BYTES;
    limits.intermediate_buffer_size = MOST_BYTES;
    let mut decoder = Decoder::new(Cursor::new(&*file)).map_err(refused)?.with_limits(limits);
    let (width, height) = decoder.dimensions().map_err(refused)?;
    fits(width, height)?;
    let kind = decoder.colortype().map_err(refused)?;
    let mut numbers = |tag| decoder.find_tag(tag).ok().flatten();
    let list = numbers(Tag::ColorMap).and_then(|v| v.into_u16_vec().ok()).filter(|_| listed);
    let profile = numbers(Tag::IccProfile).and_then(|v| v.into_u8_vec().ok());
    let orientation = numbers(Tag::Orientation).and_then(|v| v.into_u16().ok()).unwrap_or(1);
    // 1 is whole numbers from 0, which is also what it means to say nothing, and 3 numbers with a point.
    let numbering = numbers(Tag::SampleFormat).and_then(|v| v.into_u16_vec().ok()).and_then(|v| v.first().copied()).unwrap_or(1);
    let extra = numbers(Tag::ExtraSamples).and_then(|v| v.into_u16_vec().ok()).unwrap_or_default();
    match (numbering, kind.bit_depth()) {
        (1, 9..) if listed => return Err(Refused::Unknown),
        (1, ..=16) | (3, 32) => {}
        _ => return Err(Refused::Unknown),
    }
    // Asked here as well, because the library takes the first plane alone when all of them are over its limit.
    if decoder.image_buffer_layout().map_err(refused)?.complete_len > MOST_BYTES {
        return Err(Refused::TooLarge);
    }
    let mut found = DecodingResult::U8(Vec::new());
    let layout = decoder.read_image_to_buffer(&mut found).map_err(refused)?;

    let all = width as usize * height as usize;
    let samples: Vec<u8> = match found {
        DecodingResult::U8(v) if kind.bit_depth() < 8 => unpacked(&v, width as usize, kind.bit_depth(), list.is_none()),
        DecodingResult::U8(v) => v,
        DecodingResult::U16(v) => v.into_iter().map(|n| (n >> 8) as u8).collect(),
        DecodingResult::F32(v) => v.into_iter().map(|n| (n * 255.0).round() as u8).collect(),
        _ => return Err(Refused::Unknown),
    };
    let each = samples.len() / all.max(1);
    let planes = layout.planes > 1;
    let sample = |pixel: usize, n: usize| samples[if planes { n * all + pixel } else { pixel * each + n }];

    let colours = match kind {
        ColorType::Gray(_) | ColorType::GrayA(_) | ColorType::Multiband { .. } => 1,
        ColorType::RGB(_) | ColorType::RGBA(_) | ColorType::YCbCr(_) => 3,
        ColorType::CMYK(_) | ColorType::CMYKA(_) => 4,
        _ => return Err(Refused::Unknown),
    };
    if each < colours || samples.len() < all * each {
        return Err(Refused::Broken);
    }
    // 1 is transparency already mixed into the colours, 2 is one that isn't. Anything else is no transparency.
    let alpha = extra.first().filter(|_| each > colours).copied().unwrap_or(0);

    let mut rgba = Vec::with_capacity(all * 4);
    for i in 0..all {
        let [r, g, b] = match (&list, colours) {
            // Three lists one after the other, in 16 bits.
            (Some(list), _) => [0, 1, 2].map(|n| list.get(n * list.len() / 3 + sample(i, 0) as usize).map_or(0, |v| (v >> 8) as u8)),
            (None, 1) => [sample(i, 0); 3],
            (None, _) if matches!(kind, ColorType::YCbCr(_)) => from_ycbcr([0, 1, 2].map(|n| sample(i, n))),
            // What the inks leave of white. The profile, if there is one, does better below.
            (None, 4) => [0, 1, 2].map(|n| ((255 - sample(i, n) as u16) * (255 - sample(i, 3) as u16) / 255) as u8),
            _ => [0, 1, 2].map(|n| sample(i, n)),
        };
        let a = if matches!(alpha, 1 | 2) { sample(i, colours) } else { 255 };
        let clear = |c: u8| if alpha == 1 && a > 0 { (c as u16 * 255 / a as u16).min(255) as u8 } else { c };
        rgba.extend([clear(r), clear(g), clear(b), a]);
    }
    if let Some(profile) = profile {
        let inks = (colours == 4).then(|| (0..all).flat_map(|i| [0, 1, 2, 3].map(|n| sample(i, n))).collect::<Vec<u8>>());
        to_srgb(&mut rgba, inks, &profile);
    }
    Ok(upright(Picture { width, height, rgba }, orientation))
}

fn refused(error: TiffError) -> Refused {
    match error {
        TiffError::UnsupportedError(_) => Refused::Unknown,
        TiffError::LimitsExceeded => Refused::TooLarge,
        _ => Refused::Broken,
    }
}

/// The library doesn't read pictures with a list of colours. To it, the places in the list look like
/// shades of grey once the file says so. Also says whether it was one.
fn as_grey(file: &[u8]) -> (Cow<'_, [u8]>, bool) {
    const PHOTOMETRIC: u16 = 262;
    const LISTED: u16 = 3;
    const DARK_IS_ZERO: u16 = 1;
    let little = file.starts_with(b"II*\0");
    let two = |at: usize| -> Option<u16> {
        let bytes = [*file.get(at)?, *file.get(at + 1)?];
        Some(if little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    };
    let find = || {
        let (a, b) = (two(4)? as usize, two(6)? as usize);
        let first = if little { b << 16 | a } else { a << 16 | b };
        // Each entry has 12 bytes: what it is, its type, how many, and at 8 the value.
        (0..two(first)? as usize).map(|n| first + 2 + 12 * n).find(|at| two(*at) == Some(PHOTOMETRIC) && two(at + 8) == Some(LISTED))
    };
    let known = little || file.starts_with(b"MM\0*");
    match known.then(find).flatten() {
        Some(entry) => {
            let mut changed = file.to_vec();
            changed[entry + 8..entry + 10].copy_from_slice(&if little { DARK_IS_ZERO.to_le_bytes() } else { DARK_IS_ZERO.to_be_bytes() });
            (changed.into(), true)
        }
        None => (file.into(), false),
    }
}

/// Of rows with several pixels in a byte, one byte for each pixel; as a shade from 0 to 255 or as it is.
fn unpacked(packed: &[u8], width: usize, bits: u8, shades: bool) -> Vec<u8> {
    let highest = (1u8 << bits) - 1;
    packed
        .chunks_exact((width * bits as usize).div_ceil(8))
        .flat_map(|row| (0..width).map(move |x| {
            let at = x * bits as usize;
            let value = row[at / 8] >> (8 - bits as usize - at % 8) & highest;
            if shades { value * (255 / highest) } else { value }
        }))
        .collect()
}

/// As JPEG has it (ITU-R BT.601, all 256 values).
fn from_ycbcr([y, cb, cr]: [u8; 3]) -> [u8; 3] {
    let (y, cb, cr) = (f32::from(y), f32::from(cb) - 128.0, f32::from(cr) - 128.0);
    [y + 1.402 * cr, y - 0.344_136 * cb - 0.714_136 * cr, y + 1.772 * cb].map(|v| v.round() as u8)
}

/// A profile that can't be used leaves the colours as they are, as a browser would.
fn to_srgb(rgba: &mut [u8], inks: Option<Vec<u8>>, profile: &[u8]) {
    let Ok(profile) = ColorProfile::new_from_slice(profile) else { return };
    let fits = match profile.color_space {
        DataColorSpace::Rgb => inks.is_none(),
        DataColorSpace::Cmyk => inks.is_some(),
        _ => false,
    };
    if !fits {
        return;
    }
    let from = inks.unwrap_or_else(|| rgba.to_vec());
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let mut rgb = vec![0; rgba.len() / 4 * 3];
    let Ok(transform) = profile.create_transform_8bit(Layout::Rgba, &srgb, Layout::Rgb, options) else { return };
    if transform.transform(&from, &mut rgb).is_ok() {
        for (to, from) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(rgb.as_chunks::<3>().0) {
            to[..3].copy_from_slice(from);
        }
    }
}

/// As the file says it was held: 1 to 8, as in EXIF.
fn upright(picture: Picture, orientation: u16) -> Picture {
    let (w, h) = (picture.width as usize, picture.height as usize);
    // For a place in the upright picture, the one in the file.
    let from: fn(usize, usize, usize, usize) -> (usize, usize) = match orientation {
        2 => |x, y, w, _| (w - 1 - x, y),
        3 => |x, y, w, h| (w - 1 - x, h - 1 - y),
        4 => |x, y, _, h| (x, h - 1 - y),
        5 => |x, y, _, _| (y, x),
        6 => |x, y, _, h| (y, h - 1 - x),
        7 => |x, y, w, h| (w - 1 - y, h - 1 - x),
        8 => |x, y, w, _| (w - 1 - y, x),
        _ => return picture,
    };
    let (across, down) = if orientation > 4 { (h, w) } else { (w, h) };
    let pixels = picture.rgba.as_chunks::<4>().0;
    let rgba = (0..down).flat_map(|y| (0..across).flat_map(move |x| {
        let (x, y) = from(x, y, w, h);
        pixels[y * w + x]
    })).collect();
    Picture { width: across as u32, height: down as u32, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_brings_the_colours_to_srgb() {
        let wide = ColorProfile::new_adobe_rgb().encode().unwrap();
        let mut rgba = [100, 200, 100, 255, 128, 128, 128, 7];
        to_srgb(&mut rgba, None, &wide);
        // The same green needs less red in the smaller space. Grey stays grey, and transparency isn't a colour.
        assert!(rgba[0] < 60 && rgba[1].abs_diff(200) < 5, "{rgba:?}");
        assert!(rgba[4].abs_diff(rgba[6]) <= 1 && rgba[7] == 7, "{rgba:?}");
        let before = rgba;
        to_srgb(&mut rgba, None, b"not a profile");
        assert_eq!(rgba, before);
    }
}
