use crate::Picture;

/// How much of each pixel belongs to what stays: 255 all of it, 0 none. It covers the whole picture as
/// it's shown, stretched to any width and height, and may have far fewer pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

/// A line drawn by hand, to put something back or take it away. All lengths are shares: across of the
/// picture's width, down of its height, and the radius of its longer side.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub keep: bool,
    pub radius: f32,
    pub points: Vec<(f32, f32)>,
}

/// The part of a picture to change, in shares of its width and height once it's turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Takes the background away from pictures of any size made from the same photo, or puts a colour behind.
///
/// The mask is far smaller than a photo. Enlarging it alone would leave a rim of the old background and
/// steps along thin lines, so two things are worked out at the mask's size, change slowly from pixel to
/// pixel and can be enlarged without harm:
/// - how the mask follows from the picture's colours nearby, which puts the edges where the picture has
///   them (the fast guided filter: He and Sun, arXiv 1505.00996),
/// - the colours of the subject and of the background around each pixel, to take the background's share
///   out of hair and edges (blur fusion: Forte, arXiv 2006.14970).
pub struct Cutout {
    width: usize,
    height: usize,
    /// The photo's width divided by its height, which the mask doesn't have.
    shape: f32,
    cells: Vec<Cell>,
    /// What the hand said, on a grid of its own: 0 nothing, up to 1 for keeping and down to -1 for taking
    /// away. Empty until it says something.
    hand: Vec<f32>,
}

#[derive(Clone, Copy, Default)]
struct Cell {
    /// Alpha is `slope · colour + offset`. Without a slope, the picture has nothing to say.
    slope: [f32; 3],
    offset: f32,
    subject: [u8; 3],
    background: [u8; 3],
}

/// Pixels of the mask around each one that say how it follows from the picture. With 1024 pixels a side the
/// mask is hardly ever off by more. On 27 photos, 3 made edges visibly softer.
const REACH: usize = 1;

/// How much colours have to differ, squared, with 1 for black to white, before the picture may move the
/// mask's edge: 1 in 10. At 3 in 100 the grain of asphalt and wood showed as speckles along edges.
const FLAT: f32 = 1e-2;

/// Pixels of the mask around each one to look for the colours of subject and background in. Loose hair
/// is wider than an edge.
const COLOURS: usize = 12;

/// The longer side of the grid the hand draws on, in the photo's shape: about as many pixels as a large
/// screen shows of it, so that a stroke is saved as it was seen. On a mask of 320 pixels, a tap on a photo
/// enlarged 8 times could fall between two of them and be lost.
const HAND: f32 = 2048.0;

impl Cutout {
    /// `small` is the whole picture at the mask's size, `shape` the photo's width divided by its height.
    pub fn new(small: &Picture, mask: &Mask, shape: f32) -> Self {
        assert_eq!((small.width, small.height), (mask.width, mask.height));
        let size @ (width, height) = (mask.width as usize, mask.height as usize);
        let pixels = small.rgba.as_chunks::<4>().0;
        let image = [0, 1, 2].map(|c| pixels.iter().map(|p| p[c] as f32 / 255.0).collect::<Vec<_>>());
        let alpha: Vec<f32> = mask.alpha.iter().map(|a| *a as f32 / 255.0).collect();
        let times = |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
        let near = |values: &[f32]| mean(values, size, REACH);
        let mut cells = vec![Cell::default(); alpha.len()];

        // Colours, each weighed by how much of it is there.
        let rest: Vec<f32> = alpha.iter().map(|a| 1.0 - a).collect();
        let mut around = |weights: &[f32], put: fn(&mut Cell) -> &mut [u8; 3]| {
            let all = mean(weights, size, COLOURS);
            for (c, own) in image.iter().enumerate() {
                let sum = mean(&times(own, weights), size, COLOURS);
                for (i, cell) in cells.iter_mut().enumerate() {
                    // Less than one pixel in a thousand says nothing about a colour.
                    let colour = if all[i] > 1e-3 { sum[i] / all[i] } else { own[i] };
                    put(cell)[c] = (colour * 255.0 + 0.5) as u8;
                }
            }
        };
        around(&alpha, |cell| &mut cell.subject);
        around(&rest, |cell| &mut cell.background);
        drop(rest);

        let (means, mean_alpha) = (image.each_ref().map(|c| near(c)), near(&alpha));
        let with_alpha = image.each_ref().map(|c| near(&times(c, &alpha)));
        const PAIRS: [(usize, usize); 6] = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)];
        let squares = PAIRS.map(|(a, b)| near(&times(&image[a], &image[b])));
        let mut slopes = [vec![0.0; alpha.len()], vec![0.0; alpha.len()], vec![0.0; alpha.len()]];
        let mut offsets = vec![0.0; alpha.len()];
        for i in 0..alpha.len() {
            let spread = |n: usize| squares[n][i] - means[PAIRS[n].0][i] * means[PAIRS[n].1][i];
            let [rr, rg, rb, gg, gb, bb] = [0, 1, 2, 3, 4, 5].map(spread);
            let [rr, gg, bb] = [rr + FLAT, gg + FLAT, bb + FLAT];
            let shared = [0, 1, 2].map(|c| with_alpha[c][i] - means[c][i] * mean_alpha[i]);
            // The inverse of the symmetric 3 × 3 matrix, written out.
            let [a, b, c] = [gg * bb - gb * gb, rb * gb - rg * bb, rg * gb - rb * gg];
            let [d, e, f] = [rr * bb - rb * rb, rg * rb - rr * gb, rr * gg - rg * rg];
            let whole = rr * a + rg * b + rb * c;
            let slope = [[a, b, c], [b, d, e], [c, e, f]].map(|row| (row[0] * shared[0] + row[1] * shared[1] + row[2] * shared[2]) / whole);
            for c in 0..3 {
                slopes[c][i] = slope[c];
            }
            offsets[i] = mean_alpha[i] - (0..3).map(|c| slope[c] * means[c][i]).sum::<f32>();
        }
        let (slopes, offsets, wide) = (slopes.each_ref().map(|s| near(s)), near(&offsets), near(&mean_alpha));
        for (i, cell) in cells.iter_mut().enumerate() {
            // Well inside the subject or the background, rounding must not make it one step less.
            let sure = wide[i] == 0.0 || wide[i] == 1.0;
            cell.slope = if sure { [0.0; 3] } else { [0, 1, 2].map(|c| slopes[c][i]) };
            cell.offset = if sure { wide[i] } else { offsets[i] };
        }
        Self { width, height, shape, cells, hand: vec![] }
    }

    fn hand_size(&self) -> (usize, usize) {
        let (across, down) = if self.shape > 1.0 { (HAND, HAND / self.shape) } else { (HAND * self.shape, HAND) };
        (across.ceil() as usize, down.ceil() as usize)
    }

    /// Draws over the mask. Later strokes cover earlier ones.
    pub fn draw(&mut self, stroke: &Stroke) {
        let (width, height) = self.hand_size();
        if self.hand.is_empty() {
            self.hand = vec![0.0; width * height];
        }
        let radius = stroke.radius * HAND;
        let points: Vec<_> = stroke.points.iter().map(|(x, y)| (x * width as f32, y * height as f32)).collect();
        // The pixels that a line between two places can reach, and the edge's one more.
        let reach = |a: f32, b: f32, size: usize| {
            let end = |v: f32| (v.max(0.0) as usize).min(size);
            end(a.min(b) - radius - 1.0)..end(a.max(b) + radius + 2.0)
        };
        let ends = |values: fn(&(f32, f32)) -> f32| points.iter().map(values).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
        let ((left, right), (top, bottom)) = (ends(|p| p.0), ends(|p| p.1));
        let (columns, rows) = (reach(left, right, width), reach(top, bottom, height));

        // The whole stroke first, so that it doesn't get stronger where its lines meet.
        let mut cover = vec![0.0f32; columns.len() * rows.len()];
        // A tap is a line from a point to itself.
        for (a, b) in points.iter().zip(points.iter().skip(1).chain(points.last())) {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            // At least something, because a tap has no length to divide by.
            let length = (dx * dx + dy * dy).max(1e-12);
            for y in reach(a.1, b.1, height) {
                for x in reach(a.0, b.0, width) {
                    let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                    let along = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                    let distance = (px - along * dx).hypot(py - along * dy);
                    let there = &mut cover[(y - rows.start) * columns.len() + x - columns.start];
                    // An edge one pixel wide, so that it isn't jagged.
                    *there = there.max((radius + 0.5 - distance).clamp(0.0, 1.0));
                }
            }
        }
        let to = if stroke.keep { 1.0 } else { -1.0 };
        for (y, cover) in rows.zip(cover.chunks_exact(columns.len().max(1))) {
            for (value, cover) in self.hand[y * width..][columns.clone()].iter_mut().zip(cover) {
                *value += (to - *value) * cover;
            }
        }
    }

    /// Takes back everything drawn.
    pub fn wipe(&mut self) {
        self.hand = vec![];
    }

    /// Changes a picture that shows this `part` of the photo, after `turns` quarters clockwise.
    /// Transparent without a colour `behind`.
    pub fn apply(&self, picture: &mut Picture, part: Part, turns: u8, behind: Option<[u8; 3]>) {
        // Where a pixel's middle lies between two rows or columns of cells: the first, the second and the
        // second's share. Turned, the picture's rows run along the mask's columns, or backwards.
        let places = |from: f64, share: f64, pixels: u32, cells: usize, backwards: bool| -> Vec<(usize, usize, f32)> {
            let place = |i: u32| {
                let at = from + share * (i as f64 + 0.5) / pixels as f64;
                let at = (if backwards { 1.0 - at } else { at } * cells as f64 - 0.5).clamp(0.0, (cells - 1) as f64);
                (at as usize, (at as usize + 1).min(cells - 1), at.fract() as f32)
            };
            (0..pixels).map(place).collect()
        };
        let turns = turns % 4;
        let on_its_side = turns % 2 == 1;
        let (columns, rows) = if on_its_side { (self.height, self.width) } else { (self.width, self.height) };
        let (picture_width, picture_height) = (picture.width, picture.height);
        let across = |cells| places(part.x, part.width, picture_width, cells, turns == 1 || turns == 2);
        let along = |cells| places(part.y, part.height, picture_height, cells, turns == 2 || turns == 3);
        // The four cells around a place in a grid `width` cells wide, and the share of each.
        let around = |(left, right, over): (usize, usize, f32), (top, bottom, down): (usize, usize, f32), width: usize| {
            let cell = |x: usize, y: usize| if on_its_side { x * width + y } else { y * width + x };
            let shares = [(1.0 - over) * (1.0 - down), over * (1.0 - down), (1.0 - over) * down, over * down];
            ([cell(left, top), cell(right, top), cell(left, bottom), cell(right, bottom)], shares)
        };
        let drawn = (!self.hand.is_empty()).then(|| {
            let (width, height) = self.hand_size();
            let (columns, rows) = if on_its_side { (height, width) } else { (width, height) };
            (across(columns), along(rows), width)
        });
        let (columns, rows) = (across(columns), along(rows));
        for (y, row) in picture.rgba.chunks_exact_mut(picture_width as usize * 4).enumerate() {
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let hand = drawn.as_ref().map_or(0.0, |(columns, rows, width)| {
                    let (cells, shares) = around(columns[x], rows[y], *width);
                    cells.iter().zip(shares).map(|(i, share)| self.hand[*i] * share).sum()
                });
                let (cells, shares) = around(columns[x], rows[y], self.width);
                self.change(pixel, cells, shares, hand, behind);
            }
        }
    }

    fn change(&self, pixel: &mut [u8; 4], corners: [usize; 4], shares: [f32; 4], hand: f32, behind: Option<[u8; 3]>) {
        let cells = corners.map(|i| &self.cells[i]);
        // Most of a picture is well inside the subject or the background.
        let same = |offset: f32| hand == 0.0 && cells.iter().all(|c| c.offset == offset && c.slope == [0.0; 3]);
        if pixel[3] == 255 && same(1.0) {
            return;
        }
        if same(0.0) {
            // Colours that nobody sees would only make the file larger.
            let [r, g, b] = behind.unwrap_or_default();
            *pixel = [r, g, b, if behind.is_some() { 255 } else { 0 }];
            return;
        }
        let mix = |value: &dyn Fn(&Cell) -> f32| cells.iter().zip(shares).map(|(c, s)| value(c) * s).sum::<f32>();
        let own = [0, 1, 2].map(|c| pixel[c] as f32 / 255.0);
        let found = (0..3).map(|c| mix(&|cell| cell.slope[c]) * own[c]).sum::<f32>() + mix(&|cell| cell.offset);
        let found = found.clamp(0.0, 1.0);
        let alpha = found + (if hand > 0.0 { 1.0 } else { 0.0 } - found) * hand.abs();

        let colour = [0, 1, 2].map(|c| {
            // What was put back by hand is taken as it is, and so is what's whole or gone but for rounding.
            if !(0.01..=0.99).contains(&alpha) || hand > 0.0 {
                return own[c];
            }
            let (subject, background) = (mix(&|cell| cell.subject[c] as f32) / 255.0, mix(&|cell| cell.background[c] as f32) / 255.0);
            (subject + alpha * (own[c] - alpha * subject - (1.0 - alpha) * background)).clamp(0.0, 1.0)
        });
        // A picture that was transparent already stays so there.
        let alpha = alpha * pixel[3] as f32 / 255.0;
        if behind.is_none() && alpha * 255.0 < 0.5 {
            // Some formats keep the colours of transparent pixels, and what someone took away must be gone.
            *pixel = [0; 4];
            return;
        }
        for c in 0..3 {
            let value = behind.map_or(colour[c], |behind| colour[c] * alpha + behind[c] as f32 / 255.0 * (1.0 - alpha));
            pixel[c] = (value * 255.0 + 0.5) as u8;
        }
        pixel[3] = if behind.is_some() { 255 } else { (alpha * 255.0 + 0.5) as u8 };
    }
}

/// The mean over a square that reaches `reach` pixels to each side, less at the edges. Running sums make
/// the time the same for any reach.
fn mean(values: &[f32], (width, height): (usize, usize), reach: usize) -> Vec<f32> {
    let mut across = vec![0.0; values.len()];
    for (row, out) in values.chunks_exact(width).zip(across.chunks_exact_mut(width)) {
        // Sums in f64: adding and taking away thousands of times would add up errors in an f32.
        let mut sum: f64 = row[..reach.min(width)].iter().map(|v| *v as f64).sum();
        for x in 0..width {
            if x + reach < width {
                sum += row[x + reach] as f64;
            }
            if x > reach {
                sum -= row[x - reach - 1] as f64;
            }
            let count = (x + reach + 1).min(width) - x.saturating_sub(reach);
            out[x] = (sum / count as f64) as f32;
        }
    }
    let mut out = vec![0.0; values.len()];
    let mut sums = vec![0.0f64; width];
    for y in 0..reach.min(height) {
        sums.iter_mut().zip(&across[y * width..]).for_each(|(s, v)| *s += *v as f64);
    }
    for y in 0..height {
        if y + reach < height {
            sums.iter_mut().zip(&across[(y + reach) * width..]).for_each(|(s, v)| *s += *v as f64);
        }
        if y > reach {
            sums.iter_mut().zip(&across[(y - reach - 1) * width..]).for_each(|(s, v)| *s -= *v as f64);
        }
        let count = ((y + reach + 1).min(height) - y.saturating_sub(reach)) as f64;
        out[y * width..][..width].iter_mut().zip(&sums).for_each(|(o, s)| *o = (*s / count) as f32);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (64, 48);

    fn picture((width, height): (u32, u32), pixel: impl Fn(f32, f32) -> [u8; 3]) -> Picture {
        let share = |at: u32, all: u32| (at as f32 + 0.5) / all as f32;
        let at = |i: u32| pixel(share(i % width, width), share(i / width, height));
        Picture { width, height, rgba: (0..width * height).flat_map(|i| { let [r, g, b] = at(i); [r, g, b, 255] }).collect() }
    }

    fn mask(inside: impl Fn(f32, f32) -> bool) -> Mask {
        let drawn = picture(SIZE, |x, y| [if inside(x, y) { 255 } else { 0 }; 3]);
        Mask { width: SIZE.0, height: SIZE.1, alpha: drawn.rgba.iter().step_by(4).copied().collect() }
    }

    const WHOLE: Part = Part { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };

    fn cutout(photo: impl Fn(f32, f32) -> [u8; 3], mask: &Mask) -> Cutout {
        Cutout::new(&picture(SIZE, photo), mask, 4.0 / 3.0)
    }

    fn whole(cutout: &Cutout, mut picture: Picture, behind: Option<[u8; 3]>) -> Picture {
        cutout.apply(&mut picture, WHOLE, 0, behind);
        picture
    }

    fn at(picture: &Picture, x: f32, y: f32) -> [u8; 4] {
        let (x, y) = ((x * picture.width as f32) as u32, (y * picture.height as f32) as u32);
        picture.rgba.as_chunks::<4>().0[(y * picture.width + x) as usize]
    }

    const RED: [u8; 3] = [200, 30, 40];
    const GREEN: [u8; 3] = [30, 160, 60];

    #[test]
    fn the_edge_is_where_the_picture_has_it_and_not_where_the_mask_does() {
        // The mask ends half of one of its pixels too far to the right.
        let photo = |x: f32, _: f32| if x < 0.5 { RED } else { GREEN };
        let mut late = mask(|x, _| x < 0.5);
        late.alpha.iter_mut().skip(32).step_by(64).for_each(|a| *a = 128);
        let out = whole(&cutout(photo, &late), picture((1280, 960), photo), None);
        assert!(at(&out, 0.498, 0.5)[3] > 127, "{:?}", at(&out, 0.498, 0.5));
        assert!(at(&out, 0.502, 0.5)[3] < 128, "{:?}", at(&out, 0.502, 0.5));
        assert_eq!(at(&out, 0.2, 0.5), [200, 30, 40, 255]);
        assert_eq!(at(&out, 0.8, 0.5), [0; 4]);
    }

    #[test]
    fn a_mixed_pixel_loses_the_colour_of_the_background() {
        // A band in which both colours show through each other, as in loose hair.
        let share = |x: f32| ((0.6 - x) / 0.2).clamp(0.0, 1.0);
        let photo = move |x: f32, _: f32| [0, 1, 2].map(|c| (RED[c] as f32 * share(x) + GREEN[c] as f32 * (1.0 - share(x))) as u8);
        let mut soft = mask(|_, _| false);
        for (i, a) in soft.alpha.iter_mut().enumerate() {
            *a = (share((i as u32 % SIZE.0) as f32 / SIZE.0 as f32) * 255.0) as u8;
        }
        let blue = whole(&cutout(photo, &soft), picture((640, 480), photo), Some([0, 0, 255]));
        let [r, g, b, a] = at(&blue, 0.5, 0.5);
        // Half red and half blue, and hardly any green: before, there was 95 of it.
        assert!((80..125).contains(&r) && g < 45 && (125..170).contains(&b) && a == 255, "{r} {g} {b} {a}");
    }

    #[test]
    fn a_hand_overrules_the_mask_and_the_last_stroke_the_ones_before() {
        let photo = |_: f32, _: f32| RED;
        let line = |keep, x| Stroke { keep, radius: 0.1, points: vec![(x, 0.2), (x, 0.8)] };
        let mut cutout = cutout(photo, &mask(|x, _| x < 0.5));
        for stroke in [line(true, 0.75), line(false, 0.25), line(true, 0.25), line(false, 0.25)] {
            cutout.draw(&stroke);
        }
        let out = whole(&cutout, picture((640, 480), photo), None);
        assert_eq!([0.75, 0.25, 0.05, 0.95].map(|x| at(&out, x, 0.5)), [[200, 30, 40, 255], [0; 4], [200, 30, 40, 255], [0; 4]]);
        cutout.wipe();
        let out = whole(&cutout, picture((640, 480), photo), None);
        assert_eq!([0.75, 0.25].map(|x| at(&out, x, 0.5)[3]), [0, 255]);
    }

    #[test]
    fn a_tap_is_round_in_the_photo_whatever_the_shape_of_the_mask() {
        // The photo is twice as wide as high, and its mask is not.
        let photo = |_: f32, _: f32| RED;
        let mut cutout = Cutout::new(&picture(SIZE, photo), &mask(|_, _| false), 2.0);
        cutout.draw(&Stroke { keep: true, radius: 0.1, points: vec![(0.5, 0.5)] });
        let out = whole(&cutout, picture((800, 400), photo), None);
        let there = |x: f32, y: f32| at(&out, x, y)[3] > 127;
        // 80 pixels in every direction.
        assert!(there(0.5 - 72.0 / 800.0, 0.5) && there(0.5, 0.5 - 72.0 / 400.0));
        assert!(!there(0.5 - 92.0 / 800.0, 0.5) && !there(0.5, 0.5 - 92.0 / 400.0));
    }

    #[test]
    fn a_stroke_finer_than_the_mask_is_not_lost() {
        let photo = |_: f32, _: f32| RED;
        let mut cutout = cutout(photo, &mask(|_, _| true));
        // Between four pixels of the mask, and smaller than one.
        cutout.draw(&Stroke { keep: false, radius: 0.004, points: vec![(0.5, 0.5)] });
        let out = whole(&cutout, picture((1280, 960), photo), None);
        assert_eq!([0.5, 0.502, 0.508].map(|x| at(&out, x, 0.5)[3]), [0, 0, 255]);
    }

    #[test]
    fn a_turned_part_is_cut_like_the_whole() {
        let photo = |x: f32, y: f32| [(x * 255.0) as u8, (y * 255.0) as u8, 90];
        let mut cutout = cutout(photo, &mask(|x, y| x + 2.0 * y < 0.9));
        cutout.draw(&Stroke { keep: true, radius: 0.03, points: vec![(0.1, 0.9), (0.9, 0.7)] });
        let upright = whole(&cutout, picture((320, 240), photo), None);
        for turns in 0..4 {
            // Where a place in the turned picture was before.
            let back = |x: f32, y: f32| (0..turns).fold((x, y), |(x, y), _| (y, 1.0 - x));
            let (w, h) = if turns % 2 == 1 { (240, 320) } else { (320, 240) };
            // The left half of the upper half.
            let mut part = picture((w / 2, h / 2), |x, y| { let (x, y) = back(x / 2.0, y / 2.0); photo(x, y) });
            cutout.apply(&mut part, Part { x: 0.0, y: 0.0, width: 0.5, height: 0.5 }, turns, None);
            let expected = picture((w / 2, h / 2), |x, y| { let (x, y) = back(x / 2.0, y / 2.0); [at(&upright, x, y)[3]; 3] });
            let off = part.rgba.iter().skip(3).step_by(4).zip(expected.rgba.iter().step_by(4)).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(2), "{turns} turns: {off:?}");
        }
    }
}
