use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use crop_top_app::{Chosen, Pixels};
use gtk::gdk_pixbuf::PixbufLoader;
use gtk::prelude::*;
use gtk::{gdk, gio};

/// A file that was chosen, dropped or pasted, wherever the desktop can reach it.
pub struct ChosenFile {
    name: String,
    path: Option<PathBuf>,
    address: String,
}

impl ChosenFile {
    pub fn new(file: &gio::File) -> Self {
        let name = file.basename().unwrap_or_default().to_string_lossy().into_owned();
        Self { name, path: file.path(), address: file.uri().into() }
    }
}

impl Chosen for ChosenFile {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn path(&self) -> Option<String> {
        self.path.as_ref()?.to_str().map(str::to_owned)
    }

    fn read(&self, most: u64) -> Option<Vec<u8>> {
        let file = gio::File::for_uri(&self.address).read(gio::Cancellable::NONE).ok()?;
        let mut bytes = Vec::new();
        // One more shows that there is more.
        file.into_read().take(most + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 <= most).then_some(bytes)
    }

    fn decode(&self, most: u64) -> Option<Arc<Pixels>> {
        // As many bytes as the pixels may take, which is what the core allows a file.
        decode(&self.read(most * 4)?, most)
    }
}

/// A picture that isn't a file, such as a copied part of the screen.
pub struct Pasted {
    pub name: String,
    pub bytes: Vec<u8>,
}

impl Chosen for Pasted {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn path(&self) -> Option<String> {
        None
    }

    fn read(&self, most: u64) -> Option<Vec<u8>> {
        (self.bytes.len() as u64 <= most).then(|| self.bytes.clone())
    }

    fn decode(&self, most: u64) -> Option<Arc<Pixels>> {
        decode(&self.bytes, most)
    }
}

/// With what the system has for it: HEIC, camera files and others, depending on what's installed.
fn decode(file: &[u8], most: u64) -> Option<Arc<Pixels>> {
    let loader = PixbufLoader::new();
    // Before it takes memory for all of them.
    loader.connect_size_prepared(move |loader, width, height| {
        let share = (most as f64 / (width as f64 * height as f64)).sqrt();
        if share < 1.0 {
            loader.set_size((width as f64 * share) as i32, (height as f64 * share) as i32);
        }
    });
    let written = loader.write(file);
    // Closed also after a failure, or the loader complains when it goes.
    let closed = loader.close();
    written.and(closed).ok()?;
    let pixbuf = loader.pixbuf()?;
    let profile = pixbuf.option("icc-profile").map(|text| gtk::glib::base64_decode(&text));
    let pixbuf = pixbuf.apply_embedded_orientation().unwrap_or(pixbuf);
    let (width, height) = (pixbuf.width() as usize, pixbuf.height() as usize);
    let (from, channels, stride) =
        (pixbuf.read_pixel_bytes(), pixbuf.n_channels() as usize, pixbuf.rowstride() as usize);
    let mut rgba = vec![255; width * height * 4];
    for (from, to) in from.chunks(stride).zip(rgba.chunks_exact_mut(width * 4)) {
        for (from, to) in from.chunks_exact(channels).zip(to.as_chunks_mut::<4>().0) {
            to[..channels].copy_from_slice(from);
        }
    }
    Some(Arc::new(Pixels::from_rgba(width as u32, height as u32, rgba, profile.as_deref())))
}

/// For the screen.
pub fn texture(pixels: &Pixels) -> gdk::Texture {
    pixels.with(|picture| {
        let bytes = gtk::glib::Bytes::from(&picture.rgba);
        let (width, height) = (picture.width as i32, picture.height as i32);
        gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &bytes, width as usize * 4).upcast()
    })
}

#[cfg(test)]
mod tests {
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};

    use super::*;

    #[test]
    fn takes_what_the_system_can_read_and_makes_it_fit() {
        let pixbuf = Pixbuf::new(Colorspace::Rgb, false, 8, 7, 4).unwrap();
        pixbuf.fill(0x2080_40ff);
        // A format that the core leaves to the system.
        let file = pixbuf.save_to_bufferv("tiff", &[]).unwrap();
        let look = |most| {
            let pixels = decode(&file, most).unwrap();
            pixels.with(|picture| (picture.width, picture.height, picture.rgba[..4].to_vec()))
        };
        assert_eq!(look(28), (7, 4, vec![0x20, 0x80, 0x40, 255]));
        assert_eq!(look(27).0, 6);
        assert!(decode(b"nothing", 100).is_none());
    }

    #[test]
    fn stops_reading_what_is_too_long() {
        let path = std::env::temp_dir().join(format!("{}-{}", crop_top_app::ID, std::process::id()));
        std::fs::write(&path, [7; 10]).unwrap();
        let file = ChosenFile { path: None, ..ChosenFile::new(&gio::File::for_path(&path)) };
        assert_eq!(file.read(10), Some(vec![7; 10]));
        assert_eq!(file.read(9), None);
        let pasted = Pasted { name: String::new(), bytes: vec![7; 10] };
        assert_eq!((pasted.read(10), pasted.read(9)), (Some(vec![7; 10]), None));
        std::fs::remove_file(path).unwrap();
    }
}
