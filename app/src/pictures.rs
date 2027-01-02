use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crop_top_codecs::{Opened, Refused};
use crop_top_core::{Hidden, Picture, Placement, Scaler, read_hidden, read_rows};

use crate::budget::Budget;
use crate::guard::guarded;
use crate::save::{Identity, Originals, Print};

/// A picture someone chose, as the system hands it over. Called on the core's own thread, never on the screen's.
#[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
pub trait Chosen: Send + Sync {
    /// The file's name, as people know it.
    fn name(&self) -> String;

    /// Where the file lies, if this app can see that. It's never written to.
    fn path(&self) -> Option<String>;

    /// The whole file, where there's no path. Nothing if it can't be read or has more than `most` bytes, and then without taking
    /// memory for it: anything can be dropped on a window.
    fn read(&self, most: u64) -> Option<Vec<u8>>;

    /// Upright pixels from the system's own decoder, for formats that the core can't open, such as HEIC. With `most`
    /// pixels at the most, by making the picture smaller if need be.
    fn decode(&self, most: u64) -> Option<Arc<Pixels>>;
}

/// Pixels that both sides can reach without copying them: a photo has 50 MB and more.
///
/// Four bytes for each, red, green, blue and alpha, in sRGB and not premultiplied, in rows from the top.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct Pixels {
    width: u32,
    height: u32,
    /// Its place in memory stays the same until the picture is taken out.
    picture: Mutex<Picture>,
}

impl Pixels {
    pub(crate) fn of(picture: Picture) -> Self {
        Self { width: picture.width, height: picture.height, picture: Mutex::new(picture) }
    }

    /// Leaves nothing behind. Who made it doesn't write to it any more, as [`Self::address`] says.
    pub(crate) fn take(&self) -> Picture {
        let nothing = Picture { width: 0, height: 0, rgba: Vec::new() };
        std::mem::replace(&mut self.picture.lock().unwrap_or_else(PoisonError::into_inner), nothing)
    }

    /// What a system's decoder gave, brought to sRGB if the file names other colours.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>, profile: Option<&[u8]>) -> Self {
        let mut picture = Picture { width, height, rgba };
        if let Some(profile) = profile {
            crop_top_codecs::to_srgb(&mut picture, profile);
        }
        Self::of(picture)
    }

    pub fn with<T>(&self, look: impl FnOnce(&Picture) -> T) -> T {
        look(&self.picture.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl Pixels {
    /// See-through ones, to be written over.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(width: u32, height: u32) -> Self {
        Self::of(Picture { width, height, rgba: vec![0; width as usize * height as usize * 4] })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Where the first byte is. It holds for as long as this object does, or until [`Chosen::decode`] has returned it.
    pub fn address(&self) -> u64 {
        self.picture.lock().unwrap_or_else(PoisonError::into_inner).rgba.as_mut_ptr() as u64
    }
}

/// A picture in memory, and what its file says about it.
pub(crate) struct Source {
    pub picture: Picture,
    pub placement: Placement,
    /// The lower part is missing.
    pub is_cut_short: bool,
    pub is_see_through: bool,
    pub hidden: Hidden,
    pub print: Print,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CantOpen {
    Unreadable,
    /// The system has no decoder for it.
    Heic,
    TooLarge,
}

/// How many bytes it takes to read a pixel, beside the file itself. Measured on 48 megapixels of every kind of file: those with
/// 16 bits for each colour take the most, a JPEG 4.
pub(crate) const READING: u64 = 12;

impl Source {
    /// `memory` is how many bytes its pixels may take. `originals` gets it too, also if it can't be opened.
    pub fn open(
        chosen: &dyn Chosen,
        memory: u64,
        budget: &Budget,
        originals: &Mutex<Originals>,
    ) -> Result<Self, CantOpen> {
        let most = memory / 4;
        let path = chosen.path().map(PathBuf::from);
        let identity = path.as_deref().and_then(Identity::of);
        let add = |print| {
            originals.lock().unwrap_or_else(PoisonError::into_inner).add(path.clone(), identity.clone(), print);
        };
        // A film that somebody took for a picture isn't even read. Only pictures with 16 bits for each colour are larger as a file
        // than in memory, and those need more to be read as well.
        let length = path.as_ref().and_then(|path| Some(std::fs::metadata(path).ok()?.len()));
        if length.is_some_and(|length| length > memory) {
            add(None);
            return Err(CantOpen::TooLarge);
        }
        // Without a path nobody knows how long it is.
        let share = RefCell::new(budget.take(length.unwrap_or(memory)));
        let file = match &path {
            Some(path) => std::fs::read(path).ok(),
            None => chosen.read(memory),
        };
        let file = file.ok_or(CantOpen::Unreadable)?;
        let print = Print::of(&file);
        add(Some(print));
        // Damaged files make decoders panic now and then. That's one more way to say that they can't read it.
        let opened =
            guarded(|| crop_top_codecs::read_after(&file, most, |pixels| share.borrow_mut().grow(pixels * READING)))
                .unwrap_or(Err(Refused::Broken));
        let Opened { picture, placement, is_cut_short } = match opened {
            Ok(opened) => opened,
            Err(Refused::TooLarge) => return Err(CantOpen::TooLarge),
            Err(Refused::Unknown | Refused::Broken) => {
                // How many pixels it is, only the system finds out: the most there can be, in its hands and in ours.
                share.borrow_mut().grow(memory * 2);
                let pixels =
                    chosen.decode(most).ok_or(if is_heic(&file) { CantOpen::Heic } else { CantOpen::Unreadable })?;
                Opened { picture: pixels.take(), placement: Placement::default(), is_cut_short: false }
            }
        };
        if picture.width == 0 || picture.height == 0 {
            return Err(CantOpen::Unreadable);
        }
        let is_see_through = picture.rgba.as_chunks().0.iter().any(|[_, _, _, alpha]| *alpha < 255);
        Ok(Self { picture, placement, is_cut_short, is_see_through, hidden: read_hidden(&file), print })
    }

    /// Width and height as it's shown.
    pub fn size(&self) -> (u32, u32) {
        self.placement.size((self.picture.width, self.picture.height))
    }

    /// Small enough to draw at every move of a finger.
    pub fn preview(&self) -> Picture {
        smaller(&self.picture, self.placement, PREVIEW)
    }
}

/// As many pixels as the stage has on a large screen, at two for each of its units: at most 16 MB.
const PREVIEW: u32 = 2048;

/// The whole picture upright, with neither side longer than `side`.
pub(crate) fn smaller(picture: &Picture, placement: Placement, side: u32) -> Picture {
    let (width, height) = placement.size((picture.width, picture.height));
    let share = (side as f64 / width.max(height) as f64).min(1.0);
    let to = |length: u32| ((length as f64 * share).round() as u32).max(1);
    let mut scaler = Scaler::new((width, height), (to(width), to(height)), false);
    let whole = crop_top_core::Crop { x: 0, y: 0, width, height };
    let done = read_rows(picture, placement, whole, |rows| {
        scaler.push(rows);
        Ok::<_, std::convert::Infallible>(())
    });
    let Ok(()) = done;
    scaler.finish()
}

/// By the brands of the container: those for HEVC, and `mif1`, which only says that it holds pictures. Some cameras write
/// nothing else in front. An AVIF can do so as well, but was opened before it comes to this.
fn is_heic(file: &[u8]) -> bool {
    let kinds: [&[u8]; 6] = [b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1"];
    file.get(4..8) == Some(b"ftyp") && file.get(8..12).is_some_and(|kind| kinds.contains(&kind))
}
