/// What a chunk needs around what it holds: length, name and check sum.
pub(crate) const AROUND: usize = 12;

/// The last chunk, which is empty.
pub(crate) const END: usize = AROUND;

pub(crate) fn insert(png: &mut Vec<u8>, at: usize, name: &[u8; 4], inside: &[u8]) {
    let mut chunk = Vec::with_capacity(inside.len() + AROUND);
    chunk.extend((inside.len() as u32).to_be_bytes());
    chunk.extend(name);
    chunk.extend(inside);
    chunk.extend(check_sum(&chunk[4..]).to_be_bytes());
    png.splice(at..at, chunk);
}

/// CRC-32. A library for it is made for speed, with tables that weigh more than all else in this file.
fn check_sum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| (0..8).fold(sum ^ u32::from(*byte), |sum, _| sum >> 1 ^ (0xedb8_8320 & (sum & 1).wrapping_neg())))
}

/// Notes how large to print a PNG that has no such note yet, as those that browsers write.
pub fn set_png_resolution(png: &mut Vec<u8>, dpi: u16) {
    const FIRST: usize = 8 + AROUND + 13; // the signature and the chunk that has to come first
    // PNG counts in metres.
    let per_metre = ((f64::from(dpi) / 0.0254).round() as u32).to_be_bytes();
    let mut inside = [per_metre, per_metre].concat();
    inside.push(1); // the unit is the metre
    insert(png, FIRST, b"pHYs", &inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_sum_is_the_one_png_wants() {
        // The last chunk of every PNG.
        assert_eq!(check_sum(b"IEND"), 0xae42_6082);
    }
}
