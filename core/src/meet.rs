use crate::{Limits, Picture, TooSmall, fill};

/// A format as the search for a file size needs it. JPEG has a search of its own in `jpeg.rs`, because
/// its encoder has more to choose from than a quality.
pub trait Encode {
    type Error;

    /// `None` for a format that keeps every pixel, and so has one file size only.
    fn qualities(&self) -> Option<Qualities>;

    /// Without qualities, `quality` means nothing.
    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, Self::Error>;
}

/// In the format's own numbers, which don't compare with those of another format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Qualities {
    /// Below it, faces break up and someone may not be recognised.
    pub lowest: u8,
    /// Where fewer pixels start to look better than less quality.
    pub good: u8,
    /// When no file size is asked for: hard to tell from the original.
    pub usual: u8,
    pub highest: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Met {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Empty bytes added to reach the minimum.
    pub padding: usize,
}

/// The best file within the limits. When it `may_shrink`, that is one with fewer pixels if needed;
/// otherwise only the quality changes. One that is under the minimum at its best gets filled up.
///
/// `scale` makes the picture at a size, from the original each time. Its errors and the encoder's end the
/// search at once, which is also how a caller gives up on one that nobody waits for any more.
pub fn meet<E: Encode>(
    size: (u32, u32),
    may_shrink: bool,
    limits: Limits,
    encoder: &mut E,
    mut scale: impl FnMut((u32, u32)) -> Result<Picture, E::Error>,
) -> Result<Result<Met, TooSmall>, E::Error> {
    let (least, most) = (limits.min.unwrap_or(0), limits.max.unwrap_or(usize::MAX));
    // Of each side: the smallest share that was too large, and the largest that was too small, with its file.
    let (mut over, mut under): (Option<f64>, Option<f64>) = (None, None);
    let mut small = None;
    let mut share = 1.0;
    // Halving 12 times gets within a pixel for sides up to 4000.
    for left in (0..=12).rev() {
        let side = |side: u32| ((side as f64 * share).round() as u32).max(side.min(SMALLEST_SIDE));
        let (width, height) = (side(size.0), side(size.1));
        let bytes = best(&scale((width, height))?, may_shrink, limits, encoder)?;
        let length = bytes.len();
        if length > most {
            over = Some(share);
        } else {
            let met = Met { bytes, width, height, padding: 0 };
            if length >= least {
                return Ok(Ok(met));
            }
            under = Some(share);
            small = Some(met);
        }
        if !may_shrink || under == Some(1.0) || left == 0 || width.min(height) <= SMALLEST_SIDE {
            return Ok(match small {
                None => Err(TooSmall { smallest: length }),
                Some(mut met) => {
                    met.padding = fill(&mut met.bytes, least);
                    Ok(met)
                }
            });
        }
        share = match (under, over) {
            (Some(under), Some(over)) => (under + over) / 2.0,
            _ => {
                // File size follows the number of pixels a little less than evenly, hence the 0.95. Upwards at
                // most twice the pixels at a time, so as not to take far more memory than needed.
                let by = (most as f64 / length as f64).sqrt() * if over.is_some() { 0.95 } else { 1.0 };
                (share * by.min(std::f64::consts::SQRT_2)).min(1.0)
            }
        };
    }
    unreachable!("the last round always returns")
}

/// Pixels. Any smaller shows nothing, and hardly saves anything.
const SMALLEST_SIDE: u32 = 16;

/// The best file under the maximum. Over it when there is none.
fn best<E: Encode>(picture: &Picture, may_shrink: bool, limits: Limits, encoder: &mut E) -> Result<Vec<u8>, E::Error> {
    let Some(qualities) = encoder.qualities() else { return encoder.encode(picture, 0) };
    if limits == Limits::default() {
        return encoder.encode(picture, qualities.usual);
    }
    let most = limits.max.unwrap_or(usize::MAX);
    let (mut fits, mut highest) = (if may_shrink { qualities.good } else { qualities.lowest }, qualities.highest);
    let mut best = encoder.encode(picture, fits)?;
    if best.len() > most {
        return Ok(best);
    }
    while fits < highest {
        let middle = fits + (highest - fits).div_ceil(2);
        let bytes = encoder.encode(picture, middle)?;
        if bytes.len() <= most {
            (fits, best) = (middle, bytes);
        } else {
            highest = middle - 1;
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of `per_pixel` bytes for a pixel at quality 100, and less at a lower one.
    struct Pretend {
        per_pixel: f64,
        lossless: bool,
        encodes: usize,
        /// Gives up after so many.
        patience: usize,
    }

    impl Encode for Pretend {
        type Error = &'static str;

        fn qualities(&self) -> Option<Qualities> {
            (!self.lossless).then_some(Qualities { lowest: 20, good: 80, usual: 90, highest: 99 })
        }

        fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, Self::Error> {
            self.encodes += 1;
            if self.encodes > self.patience {
                return Err("nobody waits any more");
            }
            let quality = if self.lossless { 100 } else { quality };
            let pixels = (picture.width * picture.height) as f64;
            Ok(vec![quality; (pixels * self.per_pixel * quality as f64 / 100.0) as usize])
        }
    }

    fn pretend(per_pixel: f64, lossless: bool) -> Pretend {
        Pretend { per_pixel, lossless, encodes: 0, patience: usize::MAX }
    }

    fn run(
        mut encoder: Pretend,
        size: (u32, u32),
        may_shrink: bool,
        limits: Limits,
    ) -> Result<Result<Met, TooSmall>, &'static str> {
        meet(size, may_shrink, limits, &mut encoder, |(width, height)| Ok(Picture { width, height, rgba: Vec::new() }))
    }

    const fn between(min: usize, max: usize) -> Limits {
        Limits { min: Some(min), max: Some(max) }
    }

    #[test]
    fn only_the_quality_changes_when_the_size_was_asked_for() {
        let met = run(pretend(1.0, false), (100, 100), false, between(0, 5000)).unwrap().unwrap();
        assert_eq!((met.width, met.height, met.bytes.len()), (100, 100, 5000));
    }

    #[test]
    fn without_limits_the_usual_quality_is_enough() {
        let mut encoder = pretend(1.0, false);
        let scale = |(width, height)| Ok(Picture { width, height, rgba: Vec::new() });
        let met = meet((100, 100), true, Limits::default(), &mut encoder, scale).unwrap().unwrap();
        assert_eq!((met.bytes[0], encoder.encodes), (90, 1));
    }

    #[test]
    fn fewer_pixels_come_before_a_quality_that_is_not_good() {
        let met = run(pretend(1.0, false), (1000, 1000), true, between(0, 50_000)).unwrap().unwrap();
        assert!(
            met.bytes[0] >= 80 && met.width < 1000 && met.bytes.len() <= 50_000,
            "{} at {}",
            met.width,
            met.bytes[0]
        );
    }

    #[test]
    fn a_lossless_file_gets_as_many_pixels_as_fit_between_two_limits() {
        let limits = between(96 * 1024, 100_000);
        let met = run(pretend(2.3, true), (4000, 3000), true, limits).unwrap().unwrap();
        assert!((96 * 1024..=100_000).contains(&met.bytes.len()));
        assert!((met.width as f64 / met.height as f64 - 4.0 / 3.0).abs() < 0.01);
    }

    #[test]
    fn says_how_near_it_came() {
        let small = run(pretend(1.0, true), (100, 100), false, between(0, 5000));
        assert_eq!(small, Ok(Err(TooSmall { smallest: 10_000 })));
    }

    #[test]
    fn a_file_that_is_too_small_at_its_best_is_filled_up() {
        /// With the first bytes of a BMP, so that there is a place to fill.
        struct Bmp;
        impl Encode for Bmp {
            type Error = ();
            fn qualities(&self) -> Option<Qualities> {
                None
            }
            fn encode(&mut self, picture: &Picture, _: u8) -> Result<Vec<u8>, ()> {
                let mut file = b"BM".to_vec();
                file.resize((picture.width * picture.height) as usize, 0);
                Ok(file)
            }
        }
        let scale = |(width, height)| Ok(Picture { width, height, rgba: Vec::new() });
        let met = meet((100, 100), true, between(20_000, 50_000), &mut Bmp, scale).unwrap().unwrap();
        assert_eq!((met.width, met.bytes.len(), met.padding), (100, 20_000, 10_000));
    }

    #[test]
    fn an_error_ends_it_at_once() {
        let encoder = Pretend { patience: 3, ..pretend(1.0, false) };
        assert_eq!(run(encoder, (100, 100), false, between(0, 5000)), Err("nobody waits any more"));
    }

    #[test]
    fn a_narrow_strip_is_not_made_wider() {
        let met = run(pretend(1.0, true), (10_000, 4), true, between(0, 60_000)).unwrap().unwrap();
        assert_eq!((met.width, met.height), (10_000, 4));
    }
}
