use std::io::Cursor;

use crop_top_core::{Picture, Placement};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::Refused;

/// A file's pixels, in sRGB.
pub struct Opened {
    pub picture: Picture,
    /// How to show it upright.
    pub placement: Placement,
    /// The end of the file is missing, and with it the lower part of the picture.
    pub is_cut_short: bool,
}

impl Opened {
    pub(crate) fn upright(picture: Picture) -> Self {
        Self { picture, placement: Placement::default(), is_cut_short: false }
    }
}

/// Opens a file, and the first picture of one that moves. Refuses one with more pixels than `most` before
/// it takes memory for them.
pub fn read(file: &[u8], most: u64) -> Result<Opened, Refused> {
    read_after(file, most, |_| ())
}

/// The same, and tells `begins` how many pixels it will be before it takes memory for them. That may wait until there is some.
pub fn read_after(file: &[u8], most: u64, begins: impl Fn(u64)) -> Result<Opened, Refused> {
    let fits = |width: u32, height: u32| {
        let pixels = width as u64 * height as u64;
        if pixels > most {
            return Err(Refused::TooLarge);
        }
        begins(pixels);
        Ok(())
    };
    match kind(file).ok_or(Refused::Unknown)? {
        Kind::Known(ImageFormat::Jpeg) => read_jpeg(file, fits),
        Kind::Known(format) => read_known(file, format, fits),
        #[cfg(feature = "avif")]
        Kind::Avif => crate::avif::read(file, fits),
        #[cfg(feature = "jxl")]
        Kind::Jxl => crate::jxl::read(file, fits),
        #[cfg(feature = "svg")]
        Kind::Svg => {
            // Whatever its own size, there can be a photo inside.
            begins(most);
            Ok(Opened::upright(crate::svg::read(file, most)?))
        }
        #[cfg(feature = "tiff-read")]
        Kind::Tiff => Ok(Opened::upright(crate::read_tiff(file, fits)?)),
    }
}

enum Kind {
    Known(ImageFormat),
    #[cfg(feature = "avif")]
    Avif,
    #[cfg(feature = "jxl")]
    Jxl,
    #[cfg(feature = "svg")]
    Svg,
    #[cfg(feature = "tiff-read")]
    Tiff,
}

/// By the first bytes, since names lie.
fn kind(file: &[u8]) -> Option<Kind> {
    #[cfg(feature = "avif")]
    if is_avif(file) {
        return Some(Kind::Avif);
    }
    #[cfg(feature = "jxl")]
    if file.starts_with(b"\xff\x0a") || file.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n") {
        return Some(Kind::Jxl);
    }
    #[cfg(feature = "tiff-read")]
    if file.starts_with(b"II\x2a\0") || file.starts_with(b"MM\0\x2a") {
        return Some(Kind::Tiff);
    }
    #[cfg(feature = "svg")]
    if crate::svg::is_svg(file) {
        return Some(Kind::Svg);
    }
    let format = image::guess_format(file).ok()?;
    let read_here =
        [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp, ImageFormat::Ico];
    read_here.contains(&format).then_some(Kind::Known(format))
}

/// By the kinds in the first box: the main one, or for a file that only calls itself a picture, one of those after it.
#[cfg(feature = "avif")]
fn is_avif(file: &[u8]) -> bool {
    let Some((length, rest)) = file.split_first_chunk() else { return false };
    let Some(kinds) = rest.strip_prefix(b"ftyp") else { return false };
    let kinds = &kinds[..kinds.len().min((u32::from_be_bytes(*length) as usize).saturating_sub(8))];
    kinds.as_chunks().0.iter().any(|kind| matches!(kind, b"avif" | b"avis"))
}

/// By itself and not through `image`, which has no way to RGBA without a second copy of the photo.
fn read_jpeg(file: &[u8], fits: impl Fn(u32, u32) -> Result<(), Refused>) -> Result<Opened, Refused> {
    // The format's own limit. The library would stop at 16,384.
    let options = DecoderOptions::default()
        .set_max_width(65_535)
        .set_max_height(65_535)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
    decoder.decode_headers().map_err(|_| Refused::Broken)?;
    let (width, height) = decoder.dimensions().ok_or(Refused::Broken)?;
    let (width, height) = (width as u32, height as u32);
    fits(width, height)?;
    let orientation = decoder.exif().and_then(|exif| orientation(exif));
    let profile = decoder.icc_profile();
    let rgba = decoder.decode().map_err(|_| Refused::Broken)?;
    let mut picture = Picture { width, height, rgba };
    if let Some(profile) = profile {
        to_srgb(&mut picture, &profile);
    }
    let placement = Placement::from_exif(orientation.unwrap_or(1));
    Ok(Opened { picture, placement, is_cut_short: is_cut_short(file) })
}

/// Whether a JPEG ends within its picture, as after a download that broke off. The decoder doesn't tell: it fills up
/// with grey. All others refuse such a file.
fn is_cut_short(jpeg: &[u8]) -> bool {
    let last = |marker: u8| jpeg.array_windows().rposition(|w| *w == [0xff, marker]);
    // DA: where the last part of a picture starts. D9: the end of one. A small preview in the file has both, too.
    last(0xda) > last(0xd9)
}

fn read_known(
    file: &[u8],
    format: ImageFormat,
    fits: impl Fn(u32, u32) -> Result<(), Refused>,
) -> Result<Opened, Refused> {
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    // `fits` is the limit. The library's own is below what a large photo needs.
    reader.no_limits();
    let mut decoder = reader.into_decoder().map_err(|_| Refused::Broken)?;
    let (width, height) = decoder.dimensions();
    fits(width, height)?;
    let profile = decoder.icc_profile().ok().flatten();
    let orientation = decoder.orientation().map_or(1, |o| o.to_exif());
    let rgba = DynamicImage::from_decoder(decoder).map_err(|_| Refused::Broken)?.into_rgba8().into_raw();
    let mut picture = Picture { width, height, rgba };
    if let Some(profile) = profile {
        to_srgb(&mut picture, &profile);
    }
    Ok(Opened { picture, placement: Placement::from_exif(orientation.into()), is_cut_short: false })
}

fn orientation(exif: &[u8]) -> Option<u32> {
    let exif = exif::Reader::new().read_raw(exif.to_vec()).ok()?;
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0)
}

/// Screens and other programs take a file without a profile for sRGB, and ours have none. A profile that can't be
/// used leaves the pixels as they are, as a browser would.
pub fn to_srgb(picture: &mut Picture, profile: &[u8]) {
    // The name in the one that most files with a profile have. Going from sRGB to sRGB changes nothing.
    if profile.windows(17).any(|w| w == b"sRGB IEC61966-2.1") {
        return;
    }
    let Ok(profile) = ColorProfile::new_from_slice(profile) else { return };
    // One for CMYK or grey belongs to the pixels before the decoder made them RGB.
    if profile.color_space != DataColorSpace::Rgb {
        return;
    }
    let transform =
        profile.create_in_place_transform_8bit(Layout::Rgba, &ColorProfile::new_srgb(), TransformOptions::default());
    if let Ok(transform) = transform {
        // Only the length can be wrong, and the picture has whole pixels.
        let _ = transform.transform(&mut picture.rgba);
    }
}
