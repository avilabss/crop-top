use crate::png;

/// Brings a finished file up to `min` bytes without touching the picture, in the place its format has for
/// what readers skip. Says how many bytes it added: none when the file was large enough, or isn't of a
/// format known here.
pub fn fill(file: &mut Vec<u8>, min: usize) -> usize {
    let before = file.len();
    let missing = min.saturating_sub(before);
    if missing == 0 {
        return 0;
    }
    match &file[..before.min(12)] {
        [0xff, 0xd8, ..] => jpeg(file, min),
        // The case of its letters says: may be skipped, private, and may be copied by editors that don't know it.
        [0x89, b'P', b'N', b'G', ..] => png::insert(file, before - png::END, b"fiLl", &spaces(missing, png::AROUND)),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => webp(file, missing),
        [b'G', b'I', b'F', ..] => gif(file, missing),
        // AVIF.
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => boxed(file, b"free", &spaces(missing, 8)),
        [0xff, 0x0a, ..] => jpeg_xl(file, min),
        // TIFF, in either order of bytes, and ICO. Both say where in the file each part is, so nobody looks at what comes after the last one.
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] | [0, 0, 1, 0, ..] => file.resize(min, b' '),
        [b'B', b'M', ..] => {
            file.resize(min, b' ');
            file[2..6].copy_from_slice(&(min as u32).to_le_bytes());
        }
        _ => {}
    }
    file.len() - before
}

/// What a part has to hold to add `missing` bytes, of which its own frame takes `around`.
fn spaces(missing: usize, around: usize) -> Vec<u8> {
    vec![b' '; missing.saturating_sub(around)]
}

/// Comment segments.
fn jpeg(file: &mut Vec<u8>, min: usize) {
    const HEADER: usize = 4; // marker and length
    const LONGEST: usize = 0xffff - 2 + HEADER; // the length counts its own two bytes
    // Right after the first segment, which has to be JFIF's own.
    let at = 4 + u16::from_be_bytes([file[4], file[5]]) as usize;
    while file.len() < min {
        let size = (min - file.len()).clamp(HEADER, LONGEST);
        let mut segment = vec![b' '; size];
        segment[..2].copy_from_slice(&[0xff, 0xfe]);
        segment[2..HEADER].copy_from_slice(&((size - 2) as u16).to_be_bytes());
        file.splice(at..at, segment);
    }
}

/// A comment, in blocks of at most 255 bytes with their length before them and an empty one at the end.
fn gif(file: &mut Vec<u8>, missing: usize) {
    let end = file.pop();
    file.extend([0x21, 0xfe]);
    let mut left = missing.max(5) - 3;
    while left > 0 {
        // The last block needs two bytes, so 257 can't be one full block and the rest.
        let size = if left == 257 { 254 } else { (left - 1).min(255) };
        file.push(size as u8);
        file.resize(file.len() + size, b' ');
        left -= size + 1;
    }
    file.push(0);
    file.extend(end);
}

/// A chunk that readers don't know and so skip, which only the format's extended form may have (RFC 9649).
fn webp(file: &mut Vec<u8>, missing: usize) {
    const FIRST: usize = 12; // after "RIFF", the length and "WEBP"
    let mut missing = missing;
    if &file[FIRST..FIRST + 4] != b"VP8X" {
        let picture = &file[FIRST + 8..];
        let (width, height, alpha) = if &file[FIRST..FIRST + 4] == b"VP8L" {
            // After a byte of signature: 14 bits each for width and height less one, then whether it has alpha.
            let bits = u32::from_le_bytes([picture[1], picture[2], picture[3], picture[4]]);
            ((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1, bits >> 28 & 1 == 1)
        } else {
            // After three bytes of tag and three of start code. The two high bits are for enlarging.
            let side = |at| u32::from(u16::from_le_bytes([picture[at], picture[at + 1]]) & 0x3fff);
            (side(6), side(8), false)
        };
        let mut extended = b"VP8X\x0a\0\0\0".to_vec(); // 10 bytes follow: flags, then width and height less one
        extended.extend([if alpha { 0x10 } else { 0 }, 0, 0, 0]);
        extended.extend(&(width - 1).to_le_bytes()[..3]);
        extended.extend(&(height - 1).to_le_bytes()[..3]);
        missing = missing.saturating_sub(extended.len());
        file.splice(FIRST..FIRST, extended);
    }
    let mut filling = spaces(missing, 8);
    // Chunks have an even length.
    filling.resize(filling.len().next_multiple_of(2), b' ');
    file.extend(b"FILL");
    file.extend((filling.len() as u32).to_le_bytes());
    file.extend(filling);
    let length = file.len() as u32 - 8;
    file[4..8].copy_from_slice(&length.to_le_bytes());
}

/// A bare picture has no place for more, so it goes into the format's own container first (ISO/IEC 18181-2).
fn jpeg_xl(file: &mut Vec<u8>, min: usize) {
    let picture = std::mem::take(file);
    boxed(file, b"JXL ", b"\r\n\x87\n");
    boxed(file, b"ftyp", b"jxl \0\0\0\0jxl ");
    boxed(file, b"jxlc", &picture);
    if file.len() < min {
        let missing = min - file.len();
        boxed(file, b"free", &spaces(missing, 8));
    }
}

/// Adds a box as in ISO/IEC 14496-12: its length, its name, what it holds.
fn boxed(file: &mut Vec<u8>, name: &[u8; 4], inside: &[u8]) {
    file.extend((inside.len() as u32 + 8).to_be_bytes());
    file.extend(name);
    file.extend(inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether files that were filled up still open is checked where they are made: `codecs/`, and in the
    /// browsers for those the website takes from others.
    #[test]
    fn adds_what_is_missing() {
        let mut bmp = b"BM".to_vec();
        bmp.resize(60, 1);
        let mut webp = b"RIFF\x1a\0\0\0WEBPVP8 \x0e\0\0\0".to_vec();
        webp.extend([0, 0, 0, 0x9d, 1, 0x2a, 200, 0, 100, 0, 0, 0, 0, 0]);
        let files: [(&str, Vec<u8>); 6] = [
            ("BMP", bmp),
            ("WebP", webp),
            ("GIF", b"GIF89a\x01\0\x01\0\0\0\0;".to_vec()),
            ("AVIF", b"\0\0\0\x14ftypavif\0\0\0\0avif".to_vec()),
            ("JPEG XL", vec![0xff, 0x0a, 0, 0, 0, 0]),
            ("TIFF", b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()),
        ];
        for (name, file) in files {
            for missing in [0, 1, 100, 257, 258, 259, 260, 261, 1000, 100_000] {
                let (mut filled, min) = (file.clone(), file.len() + missing);
                let added = fill(&mut filled, min);
                assert_eq!(filled.len(), file.len() + added, "{name}");
                // An own part has a frame, and JPEG XL a container besides, which come to 80 bytes at most.
                let most = if missing == 0 { 0 } else { missing.max(80) + 1 };
                assert!((missing..=most).contains(&added), "{name}: {added} for {missing}");
            }
        }
    }

    #[test]
    fn leaves_an_unknown_file_alone() {
        let mut file = b"hello".to_vec();
        assert_eq!(fill(&mut file, 100), 0);
        assert_eq!(file, b"hello");
    }
}
