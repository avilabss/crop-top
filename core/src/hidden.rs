use std::io::Cursor;

use exif::{In, Tag, Value};

/// What a file says about where, when and with what it was taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hidden {
    /// Degrees north and east.
    pub place: Option<(f64, f64)>,
    /// As the camera wrote it: "2026-12-26 10:20:30".
    pub taken: Option<String>,
    pub camera: Option<String>,
}

/// Reads EXIF from a JPEG, PNG, WebP, TIFF, HEIC, AVIF or JPEG XL file. A file without it, or with a broken
/// one, has nothing to show.
pub fn read_hidden(file: &[u8]) -> Hidden {
    let reader = exif::Reader::new();
    let read = match in_jpeg_xl(file) {
        Some(exif) => reader.read_raw(exif.to_vec()),
        None => reader.read_from_container(&mut Cursor::new(file)),
    };
    let Ok(exif) = read else {
        return Hidden::default();
    };
    let text = |tag| {
        let field = exif.get_field(tag, In::PRIMARY)?;
        let shown = match &field.value {
            Value::Ascii(v) => String::from_utf8_lossy(v.first()?).trim().to_string(),
            _ => field.display_value().to_string(),
        };
        (!shown.is_empty()).then_some(shown)
    };
    let degrees = |tag, reference, negative: u8| {
        let Value::Rational(v) = &exif.get_field(tag, In::PRIMARY)?.value else { return None };
        let [d, m, s] = v.first_chunk::<3>()?;
        let value = d.to_f64() + m.to_f64() / 60.0 + s.to_f64() / 3600.0;
        let Value::Ascii(r) = &exif.get_field(reference, In::PRIMARY)?.value else { return None };
        // Cameras without a fix write 0/0, which isn't a place.
        value.is_finite().then_some(if r.first()?.first() == Some(&negative) { -value } else { value })
    };
    let place = degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef, b'S')
        .zip(degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef, b'W'));
    let taken = text(Tag::DateTimeOriginal).or_else(|| text(Tag::DateTime)).map(|t| {
        // EXIF separates the date with colons as well: "2026:12:26 10:20:30".
        t.replacen(':', "-", 2)
    });
    let camera = match (text(Tag::Make), text(Tag::Model)) {
        (Some(make), Some(model)) if !model.starts_with(&make) => Some(format!("{make} {model}")),
        (make, model) => model.or(make),
    };
    Hidden { place, taken, camera }
}

/// The library doesn't know JPEG XL. A bare one has no room for EXIF. In the container (ISO/IEC 18181-2) it's a
/// box beside the picture. Not read is one compressed with Brotli, which cameras and converters don't write by
/// themselves.
fn in_jpeg_xl(file: &[u8]) -> Option<&[u8]> {
    if file.get(4..8)? != b"JXL " {
        return None;
    }
    let mut rest = file;
    loop {
        let (header, length) = match u32::from_be_bytes(*rest.first_chunk()?) {
            0 => (8, rest.len()), // up to the end
            1 => (16, usize::try_from(u64::from_be_bytes(*rest.get(8..)?.first_chunk()?)).ok()?),
            length => (8, length as usize),
        };
        let inside = rest.get(header..length)?;
        if &rest[4..8] == b"Exif" {
            // Starts with how far after these four bytes the EXIF itself begins.
            let (skip, after) = inside.split_first_chunk()?;
            return after.get(u32::from_be_bytes(*skip) as usize..);
        }
        rest = &rest[length..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        [&(inside.len() as u32 + 8).to_be_bytes(), name.as_slice(), inside].concat()
    }

    #[test]
    fn finds_it_in_jpeg_xl() {
        // One entry: the model, tag 0x110, as 4 letters in place.
        let exif = b"\0\0\0\0MM\0*\0\0\0\x08\0\x01\x01\x10\0\x02\0\0\0\x04One\0\0\0\0\0";
        let start = [boxed(b"JXL ", b"\r\n\x87\n"), boxed(b"jxlc", &[7; 30])].concat();
        let long = |inside: &[u8]| [&[0, 0, 0, 1], b"Exif".as_slice(), &(inside.len() as u64 + 16).to_be_bytes(), inside].concat();
        let last = |inside: &[u8]| [&[0; 4], b"Exif".as_slice(), inside].concat();
        let later = [&[0, 0, 0, 6], b"Exif\0\0".as_slice(), &exif[4..]].concat();
        for end in [boxed(b"Exif", exif), boxed(b"Exif", &later), long(exif), last(exif)] {
            let file = [start.clone(), end].concat();
            assert_eq!(read_hidden(&file).camera.as_deref(), Some("One"));
            for length in 0..file.len() {
                let _ = read_hidden(&file[..length]); // cut off anywhere, it doesn't crash
            }
        }
        assert_eq!(read_hidden(&start), Hidden::default());
    }
}
