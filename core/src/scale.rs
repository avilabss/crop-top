use fast_image_resize as fir;
use fir::images::{Image, ImageRef};

use crate::Picture;

/// Scales a picture that arrives a few rows at a time, so that a 50-megapixel photo never has to
/// be in memory twice.
///
/// Rows are first averaged down by a whole number, then Lanczos does the rest. The average stops
/// while the picture is still at least `SPARE` times the size asked for, because Lanczos needs
/// that much to choose from; beyond it the result looks the same. Lanczos works on one direction
/// after the other, so rows are brought to their final width as they arrive.
pub struct Scaler {
    source_width: usize,
    target: (u32, u32),
    on_white: bool,
    block: usize,
    /// Red, green, blue (each times alpha) and alpha, for the row of blocks being filled.
    sums: Vec<u32>,
    rows_in_sums: usize,
    /// Solid rows are first added up column by column, which processors do many at a time. That
    /// makes a photo on a slow phone several times faster than going straight to `sums`.
    columns: Vec<u16>,
    rows_in_columns: usize,
    reduced: Vec<u8>,
    reduced_width: usize,
    /// Rows from `reduced` at their final width, when that's less.
    narrowed: Vec<u8>,
}

/// Bytes, a few hundred rows of a large photo: little memory, and few calls.
const NARROW_FROM: usize = 8 << 20;

const SPARE: u32 = 3;

/// The most that fits: 256 rows of 255 in a `u16`, and 256 × 256 pixels of 255 × 255 in a `u32`.
const LARGEST_BLOCK: u32 = 256;

impl Scaler {
    /// With `on_white`, transparent parts become white, for formats without transparency.
    pub fn new(source: (u32, u32), target: (u32, u32), on_white: bool) -> Self {
        let ratio = (source.0 / target.0).min(source.1 / target.1);
        let block = (ratio / SPARE).clamp(1, LARGEST_BLOCK) as usize;
        let source_width = source.0 as usize;
        let reduced_width = source_width.div_ceil(block);
        let reduced_height = (source.1 as usize).div_ceil(block);
        // Room for everything at once: growing would need the old and the new place together.
        let room = target.0.min(reduced_width as u32) as usize * reduced_height * 4;
        let narrows = (target.0 as usize) < reduced_width;
        Self {
            source_width,
            target,
            on_white,
            block,
            sums: vec![0; reduced_width * 4],
            rows_in_sums: 0,
            columns: vec![0; source_width * 4],
            rows_in_columns: 0,
            reduced: Vec::with_capacity(if narrows { 0 } else { room }),
            reduced_width,
            narrowed: Vec::with_capacity(if narrows { room } else { 0 }),
        }
    }

    /// Takes whole rows of RGBA.
    pub fn push(&mut self, rgba: &[u8]) {
        for row in rgba.chunks_exact(self.source_width * 4) {
            let solid = row.as_chunks::<4>().0.iter().fold(255, |all, p| all & p[3]) == 255;
            if solid && self.block == 1 {
                self.reduced.extend_from_slice(row);
                continue;
            }
            if solid {
                for (column, value) in self.columns.iter_mut().zip(row) {
                    *column += *value as u16;
                }
                self.rows_in_columns += 1;
            } else {
                for (pixels, sum) in row.chunks(self.block * 4).zip(self.sums.as_chunks_mut::<4>().0) {
                    for p in pixels.as_chunks::<4>().0 {
                        let alpha = p[3] as u32;
                        for c in 0..3 {
                            sum[c] += p[c] as u32 * alpha;
                        }
                        sum[3] += alpha;
                    }
                }
            }
            self.rows_in_sums += 1;
            if self.rows_in_sums == self.block {
                self.flush();
            }
        }
        if self.reduced.len() >= NARROW_FROM {
            self.narrow();
        }
    }

    fn narrow(&mut self) {
        let width = self.reduced_width as u32;
        if self.target.0 >= width || self.reduced.is_empty() {
            return;
        }
        let height = (self.reduced.len() / 4 / self.reduced_width) as u32;
        let rows = Picture { width, height, rgba: std::mem::take(&mut self.reduced) };
        self.narrowed.extend(resize(rows, (self.target.0, height)).rgba);
    }

    fn flush(&mut self) {
        if self.rows_in_columns > 0 {
            for (columns, sum) in self.columns.chunks(self.block * 4).zip(self.sums.as_chunks_mut::<4>().0) {
                for p in columns.as_chunks::<4>().0 {
                    for c in 0..3 {
                        sum[c] += p[c] as u32 * 255;
                    }
                    sum[3] += p[3] as u32;
                }
            }
            self.columns.fill(0);
            self.rows_in_columns = 0;
        }
        let last = self.source_width - (self.reduced_width - 1) * self.block;
        for (i, sum) in self.sums.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let columns = if i + 1 == self.reduced_width { last } else { self.block };
            let opaque = (columns * self.rows_in_sums) as u32 * 255;
            let (divisor, white, alpha) = if self.on_white {
                (opaque, (opaque - sum[3]) * 255, 255)
            } else {
                (sum[3].max(1), 0, ((sum[3] * 255 + opaque / 2) / opaque) as u8)
            };
            for s in &sum[..3] {
                self.reduced.push(((s + white + divisor / 2) / divisor) as u8);
            }
            self.reduced.push(alpha);
            sum.fill(0);
        }
        self.rows_in_sums = 0;
    }

    pub fn finish(mut self) -> Picture {
        if self.rows_in_sums > 0 {
            self.flush();
        }
        self.narrow();
        let (width, rgba) = if self.narrowed.is_empty() {
            (self.reduced_width as u32, self.reduced)
        } else {
            (self.target.0, self.narrowed)
        };
        let height = (rgba.len() / 4) as u32 / width;
        resize(Picture { width, height, rgba }, self.target)
    }
}

pub fn resize(picture: Picture, (width, height): (u32, u32)) -> Picture {
    if (picture.width, picture.height) == (width, height) {
        return picture;
    }
    let source = ImageRef::new(picture.width, picture.height, &picture.rgba, fir::PixelType::U8x4)
        .expect("a picture holds width times height pixels");
    let mut out = Image::new(width, height, fir::PixelType::U8x4);
    // With alpha, the library works on a second copy of the picture.
    let solid = picture.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let options = fir::ResizeOptions::new()
        .use_alpha(!solid)
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3));
    fir::Resizer::new()
        .resize(&source, &mut out, &options)
        .expect("both pictures have the same pixel type");
    Picture { width, height, rgba: out.into_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(
        (w, h): (u32, u32),
        target: (u32, u32),
        on_white: bool,
        rows_at_once: usize,
        pixel: impl Fn(u32, u32) -> [u8; 4],
    ) -> Picture {
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgba.extend(pixel(x, y));
            }
        }
        let mut s = Scaler::new((w, h), target, on_white);
        for part in rgba.chunks(w as usize * 4 * rows_at_once) {
            s.push(part);
        }
        s.finish()
    }

    #[test]
    fn a_flat_colour_stays_the_same_at_any_size() {
        let sizes = [((4000, 3001), (200, 230)), ((37, 41), (200, 230)), ((1, 1), (5, 5)), ((200, 230), (200, 230))];
        for (source, target) in sizes {
            let out = scale(source, target, true, 64, |_, _| [120, 7, 250, 255]);
            assert_eq!((out.width, out.height), target);
            assert!(out.rgba.chunks(4).all(|p| p == [120, 7, 250, 255]), "{source:?}");
        }
    }

    #[test]
    fn how_the_rows_arrive_makes_no_difference() {
        let pixel = |x: u32, y: u32| [(x * 7) as u8, (y * 3) as u8, (x ^ y) as u8, 255];
        let whole = scale((1500, 1003), (100, 67), true, 1003, pixel);
        assert_eq!(whole, scale((1500, 1003), (100, 67), true, 7, pixel));
        // More than `NARROW_FROM` in one go, and in two parts.
        let whole = scale((2000, 1500), (900, 675), true, 1500, pixel);
        assert_eq!(whole, scale((2000, 1500), (900, 675), true, 1100, pixel));
    }

    #[test]
    fn the_smallest_target_of_a_huge_picture() {
        let out = scale((3000, 3000), (2, 2), true, 64, |_, _| [255, 255, 255, 255]);
        assert!(out.rgba.iter().all(|v| *v == 255));
    }

    #[test]
    fn transparency_is_kept_or_becomes_white() {
        // Left half see-through black, right half solid.
        let pixel = |x: u32, _| if x < 50 { [0, 0, 0, 0] } else { [10, 20, 30, 255] };
        let kept = scale((100, 100), (10, 10), false, 10, pixel);
        assert_eq!(kept.rgba[3], 0);
        assert_eq!(kept.rgba[36..40], [10, 20, 30, 255]);
        let white = scale((100, 100), (10, 10), true, 10, pixel);
        assert_eq!(white.rgba[..4], [255, 255, 255, 255]);
        assert_eq!(white.rgba[36..40], [10, 20, 30, 255]);
    }
}
