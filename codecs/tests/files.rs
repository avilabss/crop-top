//! Opens files that others made, and lets another library open ours.

use crop_top_codecs::*;
use crop_top_core::{Picture, fill, set_png_resolution};

const RED: [u8; 4] = [200, 30, 30, 255];
const BLUE: [u8; 4] = [30, 60, 200, 255];
const LIGHT: [u8; 4] = [204, 204, 204, 255];
const DARK: [u8; 4] = [51, 51, 51, 255];
const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn at(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    picture.rgba.as_chunks::<4>().0[(y * picture.width + x) as usize]
}

fn near(a: [u8; 4], b: [u8; 4], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}

#[test]
fn opens_the_kinds_of_tiff_people_have() {
    for (name, corner, rest, by) in [
        ("lzw", RED, BLUE, 0),
        ("deflate", RED, BLUE, 0),
        ("packbits", RED, BLUE, 0),
        ("deep", RED, BLUE, 0),
        ("point", RED, BLUE, 0),
        ("planes", RED, BLUE, 0),
        ("deep-planes", RED, BLUE, 0),
        ("tiles", RED, BLUE, 0),
        ("turned", RED, BLUE, 0),
        ("listed", RED, BLUE, 0),
        ("listed-big-endian", RED, BLUE, 0),
        ("cmyk", RED, BLUE, 2),
        ("jpeg", RED, BLUE, 8),
        ("grey", LIGHT, DARK, 0),
        ("fax", WHITE, BLACK, 0),
        ("two-shades", WHITE, BLACK, 0),
    ] {
        let file = std::fs::read(format!("tests/files/{name}.tif")).unwrap();
        let picture = read_tiff(&file, |_, _| Ok(())).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((picture.width, picture.height), (24, 16), "{name}");
        let found = (at(&picture, 2, 2), at(&picture, 20, 12));
        assert!(near(found.0, corner, by) && near(found.1, rest, by), "{name}: {found:?}");
    }
    let clear = read_tiff(&std::fs::read("tests/files/clear.tif").unwrap(), |_, _| Ok(())).unwrap();
    assert_eq!((at(&clear, 2, 2), at(&clear, 20, 12)[3]), (RED, 0));
}

#[test]
fn refuses_what_it_cannot_open() {
    let file = std::fs::read("tests/files/lzw.tif").unwrap();
    assert_eq!(read_tiff(&file, |_, _| Err(Refused::TooLarge)), Err(Refused::TooLarge));
    for length in 0..file.len() {
        // Cut off anywhere, it's an error and not a crash.
        let _ = read_tiff(&file[..length], |_, _| Ok(()));
    }
    assert_eq!(read_tiff(b"not a picture", |_, _| Ok(())), Err(Refused::Broken));
}

/// The same file with other values in the entries of its list. All of these are little endian and hold one value.
fn changed(name: &str, entries: &[(u16, u32)]) -> Vec<u8> {
    let mut file = std::fs::read(format!("tests/files/{name}.tif")).unwrap();
    let first = u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([file[first], file[first + 1]]) as usize;
    for (tag, value) in entries {
        let at = (0..count).map(|n| first + 2 + 12 * n).find(|at| file[*at..at + 2] == tag.to_le_bytes()).expect("an entry");
        file[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
    }
    file
}

#[test]
fn refuses_before_it_takes_the_memory() {
    const WIDTH: u16 = 256;
    const HEIGHT: u16 = 257;
    const BITS: u16 = 258;
    const ROWS_IN_A_STRIP: u16 = 278;
    // 100 megapixels with 12 bytes each.
    let wide = changed("point", &[(WIDTH, 10_000), (HEIGHT, 10_000), (ROWS_IN_A_STRIP, 10_000)]);
    assert_eq!(read_tiff(&wide, |_, _| Ok(())), Err(Refused::TooLarge));
    // 225 megapixels with 6 bytes each, in a plane for each colour.
    let planes = changed("deep-planes", &[(WIDTH, 15_000), (HEIGHT, 15_000), (ROWS_IN_A_STRIP, 15_000)]);
    assert_eq!(read_tiff(&planes, |_, _| Ok(())), Err(Refused::TooLarge));
    // Places in a list of up to 65,536 colours.
    assert_eq!(read_tiff(&changed("listed", &[(BITS, 16)]), |_, _| Ok(())), Err(Refused::Unknown));
}

/// 400 × 300: a red square on a blue run of shades, and clear at the lower right if asked for.
fn drawn(clear: bool) -> Picture {
    let rgba = (0..300u32)
        .flat_map(|y| (0..400u32).flat_map(move |x| match (x, y) {
            (0..100, 0..100) => RED,
            (300.., 200..) if clear => [0; 4],
            _ => [(x / 8) as u8, (y / 4) as u8, 200, 255],
        }))
        .collect();
    Picture { width: 400, height: 300, rgba }
}

fn opened(file: &[u8]) -> Picture {
    let image = image::load_from_memory(file).expect("a file others open").into_rgba8();
    Picture { width: image.width(), height: image.height(), rgba: image.into_raw() }
}

/// Checks the file, and that it's still the same picture after it was filled up.
fn check(mut file: Vec<u8>, original: &Picture, by: u8) {
    let picture = opened(&file);
    assert_eq!((picture.width, picture.height), (original.width, original.height));
    for (x, y) in [(50, 50), (200, 150), (350, 250)] {
        let (found, wanted) = (at(&picture, x, y), at(original, x, y));
        assert!(near(found, wanted, by) || (found[3], wanted[3]) == (0, 0), "{found:?} for {wanted:?}");
    }
    let min = file.len() + 70_000;
    fill(&mut file, min);
    assert!(file.len() >= min && opened(&file) == picture);
}

#[test]
fn others_open_what_it_writes() {
    let (solid, clear) = (drawn(false), drawn(true));
    check(write_tiff(&solid, Some(300)).unwrap(), &solid, 0);
    check(write_tiff(&clear, None).unwrap(), &clear, 0);
    check(write_bmp(&solid, Some(300)).unwrap(), &solid, 0);
    for picture in [&solid, &clear] {
        check(write_gif(picture, 256).unwrap(), picture, 12);
        check(write_png_with(picture, 256).unwrap().unwrap(), picture, 12);
    }
    let mut png = write_png_with(&solid, 16).unwrap().unwrap();
    set_png_resolution(&mut png, 300);
    check(png, &solid, 60);
}

#[test]
fn keeps_the_exact_colours_when_there_are_few() {
    let mut flag = drawn(true);
    for p in flag.rgba.as_chunks_mut::<4>().0 {
        if p[3] == 255 && *p != RED {
            *p = BLUE;
        }
    }
    // Three colours need two bits for a pixel, and the clear one counts.
    let png = write_png_with(&flag, 3).unwrap().unwrap();
    assert!(png.len() < 1000, "{}", png.len());
    for file in [write_gif(&flag, 3).unwrap(), png] {
        let picture = opened(&file);
        assert_eq!((at(&picture, 0, 0), at(&picture, 399, 0), at(&picture, 399, 299)[3]), (RED, BLUE, 0));
    }
    flag.rgba[3] = 128;
    assert_eq!(write_png_with(&flag, 3), Ok(None), "soft edges would get hard");
}

#[test]
fn an_icon_holds_the_smaller_sizes_too() {
    let square = Picture { width: 256, height: 128, rgba: RED.repeat(256 * 128) };
    let one = write_ico(square.clone(), false).unwrap();
    let mut all = write_ico(square, true).unwrap();
    assert_eq!((one[4], all[4]), (1, 4));
    // Each entry has 16 bytes after a header of 6 and starts with width and height, where 0 stands for 256.
    let sizes: Vec<_> = (0..4).map(|n| (all[6 + 16 * n], all[7 + 16 * n])).collect();
    assert_eq!(sizes, [(0, 128), (48, 24), (32, 16), (16, 8)]);
    let min = all.len() + 1000;
    fill(&mut all, min);
    assert_eq!((opened(&all).width, all.len()), (256, min));
}
