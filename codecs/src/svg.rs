use std::borrow::Cow;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crop_top_core::Picture;
use flate2::read::GzDecoder;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::fontdb::{Database, Family, Query};
use resvg::usvg::{FontdbResolver, ImageHrefResolver, Options, Resolvers, Tree};

use crate::Refused;

/// A drawing has no pixels of its own, so its longer side gets this many, as on the website. More than nearly all screens and
/// prints need, in at most 64 MB.
const LONGEST: f64 = 4096.0;

/// The most text to unpack from a compressed one, in bytes: as much as its pixels can take.
const MOST_TEXT: u64 = 64 << 20;

/// How deep drawings may lie inside each other. Each level takes as much memory again as the whole picture.
const DEEPEST: u32 = 2;

/// Of a compressed file. No other kind of picture comes in one.
const GZIP: &[u8] = &[0x1f, 0x8b];

/// Also a compressed one.
pub(crate) fn is_svg(file: &[u8]) -> bool {
    // An XML head, comments and a list of names can come before it.
    let start = &file[..file.len().min(4096)];
    file.starts_with(GZIP) || start.windows(4).any(|w| w == b"<svg")
}

/// Pictures in it are only shown if they're part of the file: nothing else on the device is opened for it.
pub(crate) fn read(file: &[u8], most: u64) -> Result<Picture, Refused> {
    let (is_too_large, depth) = (AtomicBool::new(false), AtomicU32::new(0));
    let resolvers = Resolvers {
        image_href: ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            // One that is damaged is left out, as in a browser. The preview shows it so too.
            resolve_data: Box::new(|kind, data, options, resolvers| {
                let checked = unpacked(&data).and_then(|data| match pixels(&data)? {
                    Some(pixels) if pixels > most => Err(Refused::TooLarge),
                    None if depth.load(Ordering::Relaxed) == DEEPEST => Err(Refused::TooLarge),
                    _ => Ok(Arc::new(data.into_owned())),
                });
                if checked.as_ref().err() == Some(&Refused::TooLarge) {
                    is_too_large.store(true, Ordering::Relaxed);
                }
                let data = checked.ok()?;
                // Another drawing comes here again for what is inside it.
                depth.fetch_add(1, Ordering::Relaxed);
                let image = ImageHrefResolver::default_data_resolver()(kind, data, options, resolvers);
                depth.fetch_sub(1, Ordering::Relaxed);
                image
            }),
        },
        font: &FontdbResolver::new(fonts),
    };
    let text = unpacked(file)?;
    let text = str::from_utf8(&text).map_err(|_| Refused::Broken)?;
    let tree = Tree::from_str(text, &Options::default(), &resolvers).map_err(|_| Refused::Broken)?;
    if is_too_large.load(Ordering::Relaxed) {
        return Err(Refused::TooLarge);
    }
    let (width, height) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let scale = (LONGEST / width.max(height)).min((most as f64 / (width * height)).sqrt());
    // The hair more is for 4096 that comes out as 4095.999.
    let side = |side: f64| ((side * scale + 0.001) as u32).max(1);
    let mut drawn = Pixmap::new(side(width), side(height)).ok_or(Refused::TooLarge)?;
    let transform =
        Transform::from_scale((f64::from(drawn.width()) / width) as f32, (f64::from(drawn.height()) / height) as f32);
    resvg::render(&tree, transform, &mut drawn.as_mut());
    let (width, height) = (drawn.width(), drawn.height());
    Ok(Picture { width, height, rgba: drawn.take_demultiplied() })
}

/// Not what is packed twice, which would get around the limit.
fn unpacked(file: &[u8]) -> Result<Cow<'_, [u8]>, Refused> {
    if !file.starts_with(GZIP) {
        return Ok(file.into());
    }
    let mut text = Vec::new();
    GzDecoder::new(file).take(MOST_TEXT + 1).read_to_end(&mut text).map_err(|_| Refused::Broken)?;
    if text.len() as u64 > MOST_TEXT {
        return Err(Refused::TooLarge);
    }
    if text.starts_with(GZIP) { Err(Refused::Broken) } else { Ok(text.into()) }
}

/// How many a picture inside a drawing has. Nothing for what isn't one, so another drawing.
fn pixels(file: &[u8]) -> Result<Option<u64>, Refused> {
    if imagesize::image_type(file).is_err() {
        return Ok(None);
    }
    let size = imagesize::blob_size(file).map_err(|_| Refused::Broken)?;
    Ok(Some(size.width as u64 * size.height as u64))
}

/// The system's. It takes a moment, and is only asked for a drawing with text in it.
fn fonts() -> Database {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    // Two systems that the library doesn't know.
    #[cfg(target_os = "android")]
    fonts.load_fonts_dir("/system/fonts");
    #[cfg(target_os = "ios")]
    fonts.load_fonts_dir("/System/Library/Fonts");
    use_what_is_there(&mut fonts);
    fonts
}

/// Text whose font is missing is drawn in the serif one, and left out without a word if that is missing as well. The
/// library takes Times New Roman for it, which few phones and Linux computers have.
fn use_what_is_there(fonts: &mut Database) {
    let plain = ["Noto Sans", "Roboto", "DejaVu Sans", "Liberation Sans", "Adwaita Sans", "Helvetica"];
    let serif = ["Noto Serif", "DejaVu Serif", "Liberation Serif", "Times"];
    let even = ["Noto Sans Mono", "Droid Sans Mono", "DejaVu Sans Mono", "Liberation Mono", "Adwaita Mono", "Menlo"];
    if let Some(name) = instead_of(fonts, Family::SansSerif, &plain) {
        fonts.set_sans_serif_family(name);
    }
    if let Some(name) = instead_of(fonts, Family::Monospace, &even) {
        fonts.set_monospace_family(name);
    }
    if let Some(name) = instead_of(fonts, Family::Serif, &[&serif[..], &plain].concat()) {
        fonts.set_serif_family(name);
    }
}

/// Another font for a kind whose own is missing: the first of `names` that is there, or else any.
fn instead_of(fonts: &Database, kind: Family, names: &[&str]) -> Option<String> {
    let has = |family| fonts.query(&Query { families: &[family], ..Query::default() }).is_some();
    if has(kind) {
        return None;
    }
    let known = names.iter().find(|name| has(Family::Name(name))).map(|name| name.to_string());
    known.or_else(|| fonts.faces().next().map(|face| face.families[0].0.clone()))
}

#[cfg(test)]
mod tests {
    use resvg::usvg::fontdb::{FaceInfo, ID, Language, Source, Stretch, Style, Weight};

    use super::*;

    fn with(names: &[&str]) -> Database {
        let mut fonts = Database::new();
        for name in names {
            fonts.push_face_info(FaceInfo {
                id: ID::dummy(),
                source: Source::File("none".into()),
                index: 0,
                families: vec![(name.to_string(), Language::English_UnitedStates)],
                post_script_name: name.to_string(),
                style: Style::Normal,
                weight: Weight::NORMAL,
                stretch: Stretch::Normal,
                monospaced: false,
            });
        }
        use_what_is_there(&mut fonts);
        fonts
    }

    #[test]
    fn text_always_finds_a_font() {
        let names =
            |fonts: &Database| [Family::Serif, Family::SansSerif].map(|family| fonts.family_name(&family).to_owned());
        assert_eq!(names(&with(&["Something", "DejaVu Sans"])), ["DejaVu Sans", "DejaVu Sans"]);
        assert_eq!(names(&with(&["Something"])), ["Something", "Something"]);
        assert_eq!(names(&with(&["Times New Roman", "Noto Sans"])), ["Times New Roman", "Noto Sans"]);
    }
}
