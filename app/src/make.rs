use crop_top_codecs::{
    Avif, JpegXl, NotWritten, WebP, write_bmp, write_gif, write_ico, write_png, write_png_with, write_tiff,
};
use crop_top_core::{
    Crop, Encode, Limits, Picture, Qualities, Scaler, TooSmall, encode_to_fit, encode_within, meet, read_rows,
    set_png_resolution,
};

use crate::pictures::Source;
use crate::settings::{Asked, Format};

/// What to make of a picture.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Order {
    /// Quarter turns clockwise. The crop counts from the corner of the turned picture.
    pub turns: u8,
    pub crop: Crop,
    pub width: u32,
    pub height: u32,
    /// Whether the picture may get smaller than that, to meet the file size.
    pub may_shrink: bool,
    pub limits: Limits,
    pub format: Format,
    pub dpi: u16,
}

/// The most to enlarge a picture to. More than any print needs, so a larger number was typed wrong. A photo that has more by itself
/// keeps them.
const MOST_PIXELS: u64 = 50_000_000;

impl Order {
    /// `drawn` is the shape of a crop drawn by hand, and `size` the picture's as it's shown.
    pub fn new(asked: &Asked, crop: Crop, turns: u8, drawn: Option<f64>, size: (u32, u32)) -> Self {
        // Not from the crop, whose sides are rounded and so only near the shape.
        let shape = asked.shape.or(drawn).unwrap_or_else(|| {
            let (width, height) = if turns % 2 == 1 { (size.1, size.0) } else { size };
            width as f64 / height as f64
        });
        let other = |side: u32, by: f64| ((side as f64 * by).round() as u32).max(1);
        let width = asked.width.or(asked.height.map(|height| other(height, shape))).unwrap_or(crop.width);
        let height = asked.height.or(asked.width.map(|width| other(width, 1.0 / shape))).unwrap_or(crop.height);
        let is_open = asked.width.is_none() && asked.height.is_none();
        let share = |most: u32| (most as f64 / width.max(height) as f64).min(1.0);
        // Icons have a largest size. Without another one asked for, they get it.
        let share = asked.format.longest_side().filter(|_| is_open).map_or(1.0, share);
        Self {
            turns,
            crop,
            width: other(width, share),
            height: other(height, share),
            may_shrink: is_open,
            limits: asked.limits,
            format: asked.format,
            dpi: asked.dpi,
        }
    }

    pub fn is_too_large(&self) -> bool {
        let pixels = |width: u32, height: u32| width as u64 * height as u64;
        pixels(self.width, self.height) > MOST_PIXELS.max(pixels(self.crop.width, self.crop.height))
    }

    /// How many bytes it takes to write it, with the opened photo.
    pub fn memory(&self, source: &Source) -> u64 {
        let (width, height) = self.start();
        let each = self.format.memory(source.is_see_through, self.limits.max.is_some());
        source.picture.rgba.len() as u64 + u64::from(width) * u64::from(height) * each
    }
}

/// The whole picture, or the middle of it when another shape is asked for.
pub(crate) fn middle((width, height): (u32, u32), shape: Option<f64>) -> Crop {
    let (w, h) = (width as f64, height as f64);
    let shape = shape.unwrap_or(w / h);
    let to = |length: f64| length.round().max(1.0) as u32;
    let (across, down) = (to(w.min(h * shape)), to(h.min(w / shape)));
    Crop { x: (width - across) / 2, y: (height - down) / 2, width: across, height: down }
}

pub(crate) struct Made {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Empty bytes added to reach the minimum.
    pub padding: usize,
    /// It has fewer colours than the picture had, because it couldn't meet the file size with all.
    pub is_reduced: bool,
}

pub(crate) enum Stopped {
    /// Something else is asked for by now.
    NobodyWaits,
    Failed,
}

impl From<NotWritten> for Stopped {
    fn from(_: NotWritten) -> Self {
        Self::Failed
    }
}

/// The best file that meets the order, or how near it came. Gives up soon after `somebody_waits` says no.
pub(crate) fn make(
    source: &Source,
    order: &Order,
    somebody_waits: &dyn Fn() -> bool,
) -> Result<Result<Made, TooSmall>, Stopped> {
    let dpi = Some(order.dpi);
    let search = Search { source, order, somebody_waits };
    match order.format {
        Format::Jpeg => search.jpeg(),
        Format::Png => {
            let exact = search.run(Exact(|picture: &Picture| write_png(picture, dpi)))?;
            // Fewer pixels keep a drawing or a text sharper than fewer colours, so only when the size was asked for.
            if exact.is_ok() || order.may_shrink {
                return Ok(exact);
            }
            let few = Colours(|picture: &Picture, colours| {
                let mut file = write_png_with(picture, colours)?.ok_or(NotWritten("soft edges".into()))?;
                set_png_resolution(&mut file, order.dpi);
                Ok(file)
            });
            match search.run(few) {
                Ok(few) => Ok(few.map(|made| Made { is_reduced: true, ..made })),
                Err(Stopped::Failed) => Ok(exact),
                Err(stopped) => Err(stopped),
            }
        }
        Format::WebP => search.run(WebP),
        Format::Avif => search.run(Avif),
        Format::JpegXl => search.run(JpegXl),
        Format::Gif => search.run(Colours(write_gif)),
        Format::Tiff => search.run(Exact(|picture: &Picture| write_tiff(picture, dpi))),
        Format::Bmp => search.run(Exact(|picture: &Picture| write_bmp(picture, dpi))),
        // One of a size that was asked for has that size only.
        Format::Ico => search.run(Exact(|picture: &Picture| write_ico(picture.clone(), order.may_shrink))),
    }
}

/// A format that keeps every pixel.
struct Exact<F>(F);

impl<F: FnMut(&Picture) -> Result<Vec<u8>, NotWritten>> Encode for Exact<F> {
    type Error = NotWritten;

    fn qualities(&self) -> Option<Qualities> {
        None
    }

    fn encode(&mut self, picture: &Picture, _: u8) -> Result<Vec<u8>, NotWritten> {
        self.0(picture)
    }
}

/// A format with a list of colours. Its quality is how many, less one.
struct Colours<F>(F);

impl<F: FnMut(&Picture, u16) -> Result<Vec<u8>, NotWritten>> Encode for Colours<F> {
    type Error = NotWritten;

    fn qualities(&self) -> Option<Qualities> {
        // With fewer than 16, a face is a mask. From 128 on, more of them hardly show.
        Some(Qualities { lowest: 15, good: 127, usual: 255, highest: 255 })
    }

    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, NotWritten> {
        self.0(picture, u16::from(quality) + 1)
    }
}

/// An encoder that is only asked while somebody waits for the answer.
struct Watched<'a, E> {
    encoder: E,
    somebody_waits: &'a dyn Fn() -> bool,
}

impl<E: Encode<Error = NotWritten>> Encode for Watched<'_, E> {
    type Error = Stopped;

    fn qualities(&self) -> Option<Qualities> {
        self.encoder.qualities()
    }

    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, Stopped> {
        if !(self.somebody_waits)() {
            return Err(Stopped::NobodyWaits);
        }
        Ok(self.encoder.encode(picture, quality)?)
    }
}

struct Search<'a> {
    source: &'a Source,
    order: &'a Order,
    somebody_waits: &'a dyn Fn() -> bool,
}

impl Search<'_> {
    fn scale(&self, size: (u32, u32)) -> Result<Picture, Stopped> {
        let order = self.order;
        let placement = self.source.placement.turned(order.turns);
        let mut scaler = Scaler::new((order.crop.width, order.crop.height), size, !order.format.has_transparency());
        read_rows(&self.source.picture, placement, order.crop, |rows| {
            scaler.push(rows);
            if (self.somebody_waits)() { Ok(()) } else { Err(Stopped::NobodyWaits) }
        })?;
        Ok(scaler.finish())
    }

    fn run(&self, encoder: impl Encode<Error = NotWritten>) -> Result<Result<Made, TooSmall>, Stopped> {
        let order = self.order;
        let mut watched = Watched { encoder, somebody_waits: self.somebody_waits };
        let met = meet(order.start(), order.may_shrink, order.limits, &mut watched, |size| self.scale(size))?;
        Ok(met.map(|met| Made {
            bytes: met.bytes,
            width: met.width,
            height: met.height,
            padding: met.padding,
            is_reduced: false,
        }))
    }

    /// With the core's own search, which knows more about this encoder than its quality.
    fn jpeg(&self) -> Result<Result<Made, TooSmall>, Stopped> {
        let (limits, dpi) = (self.order.limits, Some(self.order.dpi));
        let picture = self.scale(self.order.start())?;
        let made = if self.order.may_shrink {
            encode_to_fit(picture, limits, dpi)
        } else {
            encode_within(&picture, limits, dpi).map(|encoded| (encoded, picture))
        };
        Ok(made.map(|(file, picture)| Made {
            bytes: file.bytes,
            width: picture.width,
            height: picture.height,
            padding: file.padding,
            is_reduced: false,
        }))
    }
}

impl Order {
    /// The size to begin with. When only the file size was asked for, the result will have fewer pixels anyway, and working
    /// on all of a large photo takes long. Photos that look good took a byte for 11 to 13 pixels, so this leaves some to
    /// spare; 8 megapixels are more than nearly every screen has. A plain drawing could have kept more of them in the same
    /// file size, which nobody can tell without trying them all.
    fn start(&self) -> (u32, u32) {
        let Some(max) = self.limits.max.filter(|_| self.may_shrink) else { return (self.width, self.height) };
        let enough = (max as f64 * 20.0).max(8e6);
        let share = (enough / (self.width as f64 * self.height as f64)).sqrt().min(1.0);
        // A strip that is hundreds of times as long as it's wide keeps enough pixels to stay a picture.
        let side = |side: u32| ((side as f64 * share).round() as u32).max(side.min(16));
        (side(self.width), side(self.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(width: Option<u32>, height: Option<u32>, shape: Option<f64>) -> Asked {
        Asked { width, height, shape, limits: Limits::default(), format: Format::Jpeg, dpi: 300 }
    }

    const WHOLE: Crop = Crop { x: 0, y: 0, width: 4000, height: 3000 };

    #[test]
    fn one_side_follows_from_the_other() {
        let size = |asked: Asked, turns, drawn| {
            let order = Order::new(&asked, WHOLE, turns, drawn, (4000, 3000));
            (order.width, order.height)
        };
        assert_eq!(size(asked(Some(400), None, None), 0, None), (400, 300));
        assert_eq!(size(asked(Some(300), None, None), 1, None), (300, 400));
        assert_eq!(size(asked(None, Some(400), Some(35.0 / 45.0)), 0, None), (311, 400));
        assert_eq!(size(asked(Some(100), None, None), 0, Some(2.0)), (100, 50));
        assert_eq!(size(asked(None, None, None), 0, None), (4000, 3000));
    }

    #[test]
    fn enlarges_only_as_far_as_a_phone_can() {
        let order = |width| Order::new(&asked(Some(width), None, None), WHOLE, 0, None, (4000, 3000));
        assert!(!order(8000).is_too_large());
        assert!(order(9000).is_too_large());
        let huge = Crop { width: 12_000, height: 9000, ..WHOLE };
        assert!(!Order::new(&asked(None, None, None), huge, 0, None, (12_000, 9000)).is_too_large());
    }

    #[test]
    fn an_icon_gets_the_largest_size_there_is() {
        let icon = |width| {
            let order =
                Order::new(&Asked { format: Format::Ico, ..asked(width, None, None) }, WHOLE, 0, None, (4000, 3000));
            (order.width, order.height)
        };
        assert_eq!(icon(None), (256, 192));
        assert_eq!(icon(Some(64)), (64, 48));
    }

    #[test]
    fn several_pictures_are_cut_around_the_middle() {
        assert_eq!(middle((400, 300), Some(1.0)), Crop { x: 50, y: 0, width: 300, height: 300 });
        assert_eq!(middle((400, 300), None), Crop { x: 0, y: 0, width: 400, height: 300 });
        assert_eq!(middle((1, 3000), Some(16.0 / 9.0)), Crop { x: 0, y: 1499, width: 1, height: 1 });
    }
}
