//! Each format from pixels to a file and back, and what files say about their pixels: how to hold them, and in which
//! colours they are.
#![cfg(feature = "apps")]

use std::io::Write;

use crop_top_codecs::{Avif, JpegXl, Opened, Refused, WebP, read, write_png};
use crop_top_core::{Encode, Limits, Picture, Placement, encode_within};
use flate2::Compression;
use flate2::write::GzEncoder;

const LEFT: [u8; 4] = [200, 60, 20, 255];
const RIGHT: [u8; 4] = [20, 120, 220, 255];

/// Two colours beside each other, 40 × 30.
fn picture(right: [u8; 4]) -> Picture {
    let rgba = (0..40 * 30).flat_map(|i| if i % 40 < 20 { LEFT } else { right }).collect();
    Picture { width: 40, height: 30, rgba }
}

fn open(file: &[u8]) -> Opened {
    read(file, u64::MAX).unwrap()
}

/// Whether the middles of both halves have these colours, give or take what a lossy format changes.
fn assert_colours(picture: &Picture, left: [u8; 4], right: [u8; 4]) {
    assert_eq!((picture.width, picture.height), (40, 30));
    for (x, wanted) in [(10, left), (30, right)] {
        let found: [u8; 4] = picture.rgba[(15 * 40 + x) * 4..][..4].try_into().unwrap();
        assert!(found.iter().zip(wanted).all(|(f, w)| f.abs_diff(w) <= 6), "{found:?} instead of {wanted:?}");
    }
}

fn jpeg() -> Vec<u8> {
    encode_within(&picture(RIGHT), Limits::default(), None).unwrap().bytes
}

/// Puts a segment right after the start of a JPEG.
fn with_segment(mut jpeg: Vec<u8>, marker: u8, content: &[u8]) -> Vec<u8> {
    let mut segment = vec![0xff, marker];
    segment.extend(((content.len() + 2) as u16).to_be_bytes());
    segment.extend(content);
    jpeg.splice(2..2, segment);
    jpeg
}

#[test]
fn what_was_written_can_be_read() {
    assert_colours(&open(&jpeg()).picture, LEFT, RIGHT);
    assert_colours(&open(&write_png(&picture(RIGHT), None).unwrap()).picture, LEFT, RIGHT);
    assert_colours(&open(&WebP.encode(&picture(RIGHT), 95).unwrap()).picture, LEFT, RIGHT);
    assert_colours(&open(&Avif.encode(&picture(RIGHT), 95).unwrap()).picture, LEFT, RIGHT);
    assert_colours(&open(&JpegXl.encode(&picture(RIGHT), 95).unwrap()).picture, LEFT, RIGHT);
}

#[test]
fn see_through_stays_see_through() {
    let glass = [20, 120, 220, 0];
    for file in [
        write_png(&picture(glass), None),
        WebP.encode(&picture(glass), 95),
        Avif.encode(&picture(glass), 95),
        JpegXl.encode(&picture(glass), 95),
    ] {
        let found = open(&file.unwrap()).picture;
        assert_eq!((found.rgba[15 * 40 * 4 + 43], found.rgba[15 * 40 * 4 + 123]), (255, 0));
    }
}

#[test]
fn a_png_of_only_grey_keeps_its_greys() {
    for alpha in [255, 100] {
        let grey = Picture { width: 2, height: 1, rgba: vec![7, 7, 7, 255, 90, 90, 90, alpha] };
        assert_eq!(open(&write_png(&grey, None).unwrap()).picture, grey);
    }
}

#[test]
fn a_png_says_how_large_to_print_it() {
    let file = write_png(&picture(RIGHT), Some(300)).unwrap();
    let at = file.windows(4).position(|w| w == b"pHYs").unwrap() + 4;
    // 300 dots per inch are 11,811 per metre.
    assert_eq!(file[at..at + 9], [0, 0, 0x2e, 0x23, 0, 0, 0x2e, 0x23, 1]);
}

#[test]
fn jpeg_xl_can_be_read() {
    assert_colours(&open(include_bytes!("files/plain.jxl")).picture, LEFT, RIGHT);
    assert_colours(&open(include_bytes!("files/see-through.jxl")).picture, LEFT, [20, 120, 220, 0]);
}

#[test]
fn goes_by_the_cameras_note_on_how_to_hold_it() {
    // EXIF in its shortest form: big-endian, one entry, orientation 6.
    let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let opened = open(&with_segment(jpeg(), 0xe1, exif));
    assert_eq!(opened.placement, Placement { turns: 1, mirrored: false });
}

#[test]
fn colours_of_a_wide_profile_are_brought_to_srgb() {
    let mut profile = b"ICC_PROFILE\0\x01\x01".to_vec();
    profile.extend(moxcms::ColorProfile::new_display_p3().encode().unwrap());
    let opened = open(&with_segment(jpeg(), 0xe2, &profile));
    // By the matrices of the two, worked out with the colour-science library: the red is out of sRGB's reach and stops at its edge.
    assert_colours(&opened.picture, [217, 42, 0, 255], [0, 122, 227, 255]);
}

#[test]
fn tells_when_the_end_of_a_photo_is_missing() {
    let whole = with_segment(jpeg(), 0xe1, b"a preview: \xff\xd8\xff\xda\0\xff\xd9");
    assert!(!open(&whole).is_cut_short);
    assert!(open(&whole[..whole.len() - 20]).is_cut_short);
}

#[test]
fn a_drawing_gets_enough_pixels_and_opens_nothing_else() {
    let other = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files/red.png");
    let svg = format!(
        r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 4">
        <rect width="4" height="4" fill="#c83c14"/><image href="{other}" x="4" width="4" height="4"/></svg>"##
    );
    let found = open(svg.as_bytes()).picture;
    assert_eq!((found.width, found.height), (4096, 2048));
    let at = |x: usize| found.rgba.as_chunks::<4>().0[x];
    assert_eq!((at(100), at(found.width as usize - 100)[3]), (LEFT, 0));
    assert!(read(svg.as_bytes(), 800).unwrap().picture.width <= 40);
}

#[test]
fn an_avif_is_known_by_any_of_its_kinds_and_refused_before_it_takes_memory() {
    let mut file = Avif.encode(&picture(RIGHT), 95).unwrap();
    assert_eq!(read(&file, 40 * 30 - 1).err(), Some(Refused::TooLarge));
    // As some programs write it: a picture first of all, and an AVIF among the kinds after that.
    file[8..12].copy_from_slice(b"mif1");
    file[16..20].copy_from_slice(b"avif");
    assert_colours(&open(&file).picture, LEFT, RIGHT);
}

/// For a picture inside a drawing.
fn base64(file: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in file.chunks(3) {
        let bits = three.iter().chain([&0, &0]).take(3).fold(0, |bits, byte| bits << 8 | *byte as usize);
        text.extend((0..=three.len()).map(|i| letters[bits >> (18 - 6 * i) & 63] as char));
    }
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

#[test]
fn a_picture_inside_a_drawing_has_to_fit_too() {
    let png = write_png(&picture(RIGHT), None).unwrap();
    for (kind, file) in [("jpeg", jpeg()), ("png", png), ("webp", WebP.encode(&picture(RIGHT), 95).unwrap())] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30"><image href="data:image/{kind};base64,{}" width="40" height="30"/></svg>"#,
            base64(&file)
        );
        let found = read(svg.as_bytes(), 40 * 30).unwrap().picture;
        assert_eq!(found.rgba[3], 255, "{kind} is drawn");
        assert_eq!(read(svg.as_bytes(), 40 * 30 - 1).err(), Some(Refused::TooLarge), "{kind}");
    }
}

#[test]
fn drawings_inside_each_other_take_no_memory_without_end() {
    let inside = |levels| {
        let mut svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 4"><rect width="8" height="4" fill="#c83c14"/></svg>"##.to_owned();
        for _ in 0..levels {
            svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 4"><image href="data:image/svg+xml;base64,{}" width="8" height="4"/></svg>"#,
                base64(svg.as_bytes())
            );
        }
        read(svg.as_bytes(), 800)
    };
    assert_eq!(inside(2).unwrap().picture.rgba[..4], LEFT);
    assert_eq!(inside(3).err(), Some(Refused::TooLarge));
}

#[test]
fn opens_the_first_picture_of_an_avif_that_moves() {
    let found = open(include_bytes!("files/moves.avif")).picture;
    assert_eq!((found.width, found.height), (32, 24));
}

#[test]
fn a_compressed_drawing_cannot_grow_without_end() {
    let packed = |text: &[u8]| {
        let mut file = GzEncoder::new(Vec::new(), Compression::fast());
        file.write_all(text).unwrap();
        file.finish().unwrap()
    };
    let drawing = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 4"/>"#;
    assert_eq!(open(&packed(drawing)).picture.width, 4096);
    assert_eq!(read(&packed(&vec![b' '; 65 << 20]), u64::MAX).err(), Some(Refused::TooLarge));
    assert_eq!(read(&packed(&packed(drawing)), u64::MAX).err(), Some(Refused::Broken));
}

#[test]
fn refuses_what_it_cannot_open() {
    assert_eq!(read(b"not a picture", u64::MAX).err(), Some(Refused::Unknown));
    assert_eq!(read(&jpeg(), 40 * 30 - 1).err(), Some(Refused::TooLarge));
    assert_eq!(read(&write_png(&picture(RIGHT), None).unwrap()[..60], u64::MAX).err(), Some(Refused::Broken));
    // HEIC is for the system.
    assert_eq!(read(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic", u64::MAX).err(), Some(Refused::Unknown));
}
