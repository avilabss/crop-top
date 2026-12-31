use mozjpeg_rs::{Encoder, PixelDensity, Preset, Subsampling, TrellisConfig};

use crate::{Picture, fill, resize};

/// The file size asked for, in bytes. Both ends are allowed values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub min: Option<usize>,
    pub max: Option<usize>,
}

/// What people count a file's size in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FileUnit {
    Kb,
    Mb,
}

impl Limits {
    /// Limits as people are given them. Some sites count 1000 bytes to a KB and some 1024, an MB
    /// accordingly, and hardly any says which, so the result has to pass under both. `None` when no
    /// size does, as with 49 to 50 KB. For the apps: the website has the same in `workbench.ts`, since it
    /// checks the fields before the core is loaded.
    pub fn asked(min: Option<f64>, max: Option<f64>, unit: FileUnit) -> Option<Self> {
        let (least, most) = match unit {
            FileUnit::Kb => (1024.0, 1000.0),
            FileUnit::Mb => (1024.0 * 1024.0, 1000.0 * 1000.0),
        };
        let limits = Self { min: min.map(|n| (n * least).ceil() as usize), max: max.map(|n| (n * most).floor() as usize) };
        (limits.min.unwrap_or(0) <= limits.max.unwrap_or(usize::MAX)).then_some(limits)
    }
}

#[derive(Clone, Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub quality: u8,
    /// Bytes added because the picture at its best was still smaller than the minimum.
    pub padding: usize,
}

/// The picture doesn't fit even at the lowest quality worth sending.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooSmall {
    pub smallest: usize,
}

/// Below this, faces break up into blocks and someone may not be recognised. The caller should
/// offer fewer pixels or a higher limit.
const LOWEST_QUALITY: u8 = 20;

/// Used without a maximum: hard to tell from the original, at about a third of the size of 100.
const DEFAULT_QUALITY: u8 = 90;

/// Scores about 75 on SSIMULACRA2 in the encoder comparison, where 70 is good and 90 is hard to tell
/// from the original.
const GOOD_QUALITY: u8 = 75;

/// Above this, trellis quantization (the slow search for cheaper coefficients, about ten times the
/// time) gains less than half a point on SSIMULACRA2, which nobody can see.
const NO_TRELLIS_FROM: u8 = 90;

/// Pixels. More than this is seen scaled down on nearly every screen, which hides the difference as well, and
/// takes many seconds on a phone.
const NO_TRELLIS_OVER: usize = 4_000_000;

fn encode(picture: &Picture, quality: u8, colour: Subsampling, trellis: bool, dpi: Option<u16>) -> Vec<u8> {
    // Baseline and not progressive, though that is a few percent larger: old upload sites are
    // often written against decoders that only read baseline.
    let mut encoder = Encoder::new(Preset::BaselineBalanced)
        .quality(quality)
        .subsampling(colour);
    if !trellis {
        encoder = encoder.trellis(TrellisConfig::disabled());
    }
    if let Some(dpi) = dpi {
        encoder = encoder.pixel_density(PixelDensity::dpi(dpi, dpi));
    }
    encoder
        .encode_rgba(&picture.rgba, picture.width, picture.height)
        .expect("the picture has pixels and fits in a JPEG")
}

/// The highest quality from `lowest` on whose file is at most `max` bytes. Every try costs an encode, so each
/// goes where the sizes so far say that the limit is.
fn best_under(max: usize, guess: u8, lowest: u8, encode: impl Fn(u8) -> Vec<u8>) -> Result<(u8, Vec<u8>), TooSmall> {
    // A file grows by about the same factor with each step of quality, so its logarithm by about the same amount.
    // How far it is from the limit:
    let off = |size: usize| (size as f64 / max as f64).ln();
    let mut fits: Option<(u8, Vec<u8>)> = None;
    let mut above: Option<(u8, usize)> = None;
    let (mut quality, mut step) = (guess, 1);
    for tries in 1.. {
        let bytes = encode(quality);
        let size = bytes.len();
        // About 20 steps for a file e times as large, between qualities 75 and 90. Elsewhere it's less even, and
        // doubling catches up when that was too short.
        step = ((off(size).abs() * 20.0) as u8).max(step);
        if size <= max {
            fits = Some((quality, bytes));
        } else {
            above = Some((quality, size));
        }
        quality = match (&fits, above) {
            (Some((best, _)), _) if *best == 100 => break,
            (None, Some((worst, size))) if worst == lowest => return Err(TooSmall { smallest: size }),
            (Some((best, _)), None) => best.saturating_add(step).min(100),
            (None, Some((worst, _))) => worst.saturating_sub(step).max(lowest),
            (Some((best, _)), Some((worst, _))) if worst - best <= 1 => break,
            // Halfway now and then, for a picture whose sizes don't follow the rule. Every fourth time is a
            // choice: rarely enough to cost the others no more than one attempt.
            (Some((best, _)), Some((worst, _))) if tries % 4 == 0 => best.midpoint(worst),
            (Some((best, bytes)), Some((worst, size))) => {
                let (low, high) = (off(bytes.len()), off(size));
                let share = -low / (high - low);
                (best + (share * f64::from(worst - best)) as u8).clamp(best + 1, worst - 1)
            }
            (None, None) => unreachable!("one of them was just set"),
        };
        step = step.saturating_mul(2);
    }
    Ok(fits.expect("the search only ends with one that fits"))
}

/// The best JPEG within the limits, at the picture's own size.
pub fn encode_within(picture: &Picture, limits: Limits, dpi: Option<u16>) -> Result<Encoded, TooSmall> {
    let Limits { min, max } = limits;
    let (quality, mut bytes) = match max {
        None => {
            let bytes = encode(picture, DEFAULT_QUALITY, Subsampling::S420, false, dpi);
            match min {
                Some(min) if bytes.len() < min => (100, encode(picture, 100, Subsampling::S444, false, dpi)),
                _ => (DEFAULT_QUALITY, bytes),
            }
        }
        Some(max) => {
            let quick = |guess, lowest, colour| best_under(max, guess, lowest, |q| encode(picture, q, colour, false, dpi));
            let best = quick(FULL_COLOUR_FROM, FULL_COLOUR_FROM, Subsampling::S444)
                .or_else(|_| quick(DEFAULT_QUALITY, LOWEST_QUALITY, Subsampling::S420));
            let large = picture.width as usize * picture.height as usize > NO_TRELLIS_OVER;
            match best {
                Ok(done) if done.0 >= NO_TRELLIS_FROM || large => done,
                // For a large picture too when nothing fits yet: this gets about a tenth smaller. When that isn't
                // enough either, it ends after one try. When it is, a tenth pays for only a few steps of quality, so
                // the search ends soon after.
                other => {
                    let guess = other.map_or(LOWEST_QUALITY, |(quality, _)| quality);
                    best_under(max, guess, LOWEST_QUALITY, |q| encode(picture, q, Subsampling::S420, true, dpi))?
                }
            }
        }
    };
    // A small signature can need this: at the best quality it may still have fewer bytes than the minimum.
    let padding = min.map_or(0, |min| fill(&mut bytes, min));
    Ok(Encoded { bytes, quality, padding })
}

/// Like `encode_within`, for when only the file size was asked for: makes the picture smaller until
/// it also looks good. Fewer pixels look better than the same bytes spread over too many.
pub fn encode_to_fit(mut picture: Picture, limits: Limits, dpi: Option<u16>) -> Result<(Encoded, Picture), TooSmall> {
    if let Some(max) = limits.max {
        loop {
            let size = encode(&picture, GOOD_QUALITY, Subsampling::S420, false, dpi).len();
            let longest = picture.width.max(picture.height);
            if size <= max || longest <= SMALLEST {
                break;
            }
            // File size follows the number of pixels a little less than evenly, hence the 0.95.
            let by = ((max as f64 / size as f64).sqrt() * 0.95).max(f64::from(SMALLEST) / f64::from(longest));
            let side = |n: u32| ((f64::from(n) * by).round() as u32).max(1);
            let target = (side(picture.width), side(picture.height));
            picture = resize(picture, target);
        }
    }
    Ok((encode_within(&picture, limits, dpi)?, picture))
}

/// Pixels on the longest side. Any smaller shows nothing, and hardly saves anything: what's left is the JPEG's own
/// tables.
const SMALLEST: u32 = 16;

/// Colour at full resolution when that leaves at least this quality, otherwise at half and with a
/// higher quality. Of the limits tried in the encoder comparison this one came closest to always
/// picking the better of the two.
const FULL_COLOUR_FROM: u8 = 94;

#[cfg(test)]
mod tests {
    use super::*;

    /// Edges, a gradient and grain, so that quality makes a real difference to the size.
    fn picture(width: u32, height: u32) -> Picture {
        let mut seed = 1u32;
        let rgba = (0..width * height)
            .flat_map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let (x, y) = (i % width, i / width);
                let base = if (x / 20 + y / 20) % 2 == 0 { 60 } else { 180 };
                let v = base + x * 40 / width + (seed >> 28);
                [v as u8, (v / 2) as u8, 255 - v as u8, 255]
            })
            .collect();
        Picture { width, height, rgba }
    }

    fn kb(min: Option<u32>, max: Option<u32>) -> Limits {
        Limits::asked(min.map(f64::from), max.map(f64::from), FileUnit::Kb).unwrap()
    }

    fn decoded_size(jpeg: &[u8]) -> (usize, usize) {
        let mut d = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(jpeg));
        d.decode().expect("a valid JPEG");
        d.dimensions().expect("a decoded picture has a size")
    }

    #[test]
    fn stays_within_the_limits() {
        for (w, h, min, max) in [(200, 230, 20, 50), (140, 60, 10, 20), (420, 525, 10, 20), (630, 810, 10, 250), (350, 350, 20, 100)] {
            let limits = kb(Some(min), Some(max));
            let out = encode_within(&picture(w, h), limits, Some(200)).unwrap();
            assert!((limits.min.unwrap()..=limits.max.unwrap()).contains(&out.bytes.len()), "{w}x{h}: {}", out.bytes.len());
            assert_eq!(decoded_size(&out.bytes), (w as usize, h as usize));
        }
    }

    #[test]
    fn no_better_quality_would_have_fit() {
        for (w, h, max) in [(200, 230, 50), (420, 525, 20), (600, 600, 50)] {
            let (picture, limits) = (picture(w, h), kb(None, Some(max)));
            let out = encode_within(&picture, limits, None).unwrap();
            let trellis = out.quality < NO_TRELLIS_FROM;
            let next = |colour| encode(&picture, out.quality + 1, colour, trellis, None).len();
            let fits = |colour| next(colour) <= limits.max.unwrap();
            assert!(out.quality == 100 || !(fits(Subsampling::S444) && fits(Subsampling::S420)), "{w}x{h} at {}", out.quality);
        }
    }

    #[test]
    fn a_plain_picture_is_padded_to_the_minimum() {
        let white = Picture { width: 140, height: 60, rgba: vec![255; 140 * 60 * 4] };
        for min in [10, 200] {
            let out = encode_within(&white, kb(Some(min), None), None).unwrap();
            assert_eq!(out.bytes.len(), min as usize * 1024);
            assert!(out.padding > 0);
            assert_eq!(decoded_size(&out.bytes), (140, 60));
        }
    }

    #[test]
    fn no_file_can_be_between_49_and_50_kb() {
        assert_eq!(Limits::asked(Some(49.0), Some(50.0), FileUnit::Kb), None);
        assert!(Limits::asked(Some(48.0), Some(50.0), FileUnit::Kb).is_some());
    }

    #[test]
    fn a_megabyte_is_counted_the_stricter_way_too() {
        let limits = Limits::asked(Some(1.5), Some(2.5), FileUnit::Mb).unwrap();
        assert_eq!(limits, Limits { min: Some(1_572_864), max: Some(2_500_000) });
        assert_eq!(Limits::asked(Some(1.0), Some(1.04), FileUnit::Mb), None);
    }

    #[test]
    fn says_so_when_it_cannot_fit() {
        let big = picture(1200, 1600);
        let TooSmall { smallest } = encode_within(&big, kb(None, Some(10)), None).unwrap_err();
        assert!(smallest > 10_000);
        // Less than the headers of any JPEG.
        let nothing = Limits { min: None, max: Some(100) };
        assert!(encode_to_fit(picture(1200, 1600), nothing, None).is_err());
    }

    #[test]
    fn shrinks_a_picture_when_only_the_file_size_matters() {
        let (out, picture) = encode_to_fit(picture(1200, 1600), kb(Some(10), Some(50)), None).unwrap();
        assert!((10 * 1024..=50_000).contains(&out.bytes.len()));
        assert!(out.quality >= GOOD_QUALITY && picture.width < 1200);
        assert_eq!(decoded_size(&out.bytes), (picture.width as usize, picture.height as usize));
    }

    #[test]
    fn writes_the_density_asked_for() {
        let out = encode_within(&picture(50, 50), Limits::default(), Some(300)).unwrap();
        // JFIF: unit 1 is dots per inch, then the horizontal and vertical value.
        assert_eq!(out.bytes[13..18], [1, 1, 44, 1, 44]);
    }
}
