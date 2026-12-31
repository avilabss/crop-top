//! Finds the compressed tiles in a HEIC photo, for a browser that can decode HEVC video but not
//! HEIC pictures. No HEVC decoder of our own: its patents need a licence, and the system has one.

use std::io::Cursor;

use mp4_atom::{Any, Atom, Colr, DecodeMaybe, Hvcc, Iinf, Iloc, Iprp, Iref, Meta, Pitm};

#[derive(Clone, Debug, PartialEq)]
pub struct Heic {
    /// Before turning.
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    /// In reading order.
    pub tiles: Vec<Tile>,
    /// The codec string and set-up data that WebCodecs asks for.
    pub codec: String,
    pub description: Vec<u8>,
    /// Quarter turns anticlockwise to show it upright.
    pub turns: u8,
    /// Primaries, transfer and matrix, as numbered in ITU-T H.273, and whether levels use the full
    /// range. The video inside often doesn't say, and guessing shifts every colour.
    pub colour: (u16, u16, u16, bool),
}

/// Where a tile's bytes are in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub offset: u64,
    pub length: u64,
}

/// `None` when the file isn't a HEIC photo, or uses parts of the format that cameras don't.
pub fn read_heic(file: &[u8]) -> Option<Heic> {
    let mut reader = Cursor::new(file);
    let meta = loop {
        match Any::decode_maybe(&mut reader).ok()?? {
            Any::Meta(meta) => break meta,
            _ => continue,
        }
    };
    let main = meta.get::<Pitm>()?.item_id;
    let (width, height) = size(&meta, main)?;
    let turns = properties(&meta, main).find_map(|p| if let Any::Irot(r) = p { Some(r.angle & 3) } else { None });

    // A phone photo is a grid of tiles; a small picture is a single one.
    let is_grid = meta.get::<Iinf>()?.item_infos.iter().any(|i| {
        i.item_id == main && i.item_type.is_some_and(|t| t == b"grid".into())
    });
    // "dimg", derived image, lists the tiles a grid is put together from.
    let ids = if is_grid {
        let references = &meta.get::<Iref>()?.references;
        references.iter().find(|r| r.from_item_id == main && r.reference_type == b"dimg".into())?.to_item_ids.clone()
    } else {
        vec![main]
    };
    let first = *ids.first()?;
    let (tile_width, tile_height) = size(&meta, first)?;
    if width.div_ceil(tile_width) as usize * height.div_ceil(tile_height) as usize != ids.len() {
        return None;
    }
    let colour = colour(properties(&meta, main).chain(properties(&meta, first)));
    let hvcc = properties(&meta, first).find_map(|p| if let Any::Hvcc(h) = p { Some(h) } else { None })?;
    Some(Heic {
        width,
        height,
        tile_width,
        tile_height,
        tiles: ids.iter().map(|id| locate(&meta, *id, file.len() as u64)).collect::<Option<_>>()?,
        codec: codec(hvcc),
        description: with_colour(body(hvcc)?, colour),
        turns: turns.unwrap_or(0),
        colour,
    })
}

fn colour<'a>(properties: impl Iterator<Item = &'a Any>) -> (u16, u16, u16, bool) {
    // What the format (ISO/IEC 23000-22) says to assume: sRGB with BT.601's matrix, full range.
    let (mut primaries, mut transfer, mut matrix, mut full) = (1, 13, 6, true);
    let mut wide = false;
    for property in properties {
        match property {
            Any::Colr(Colr::Nclx { colour_primaries, transfer_characteristics, matrix_coefficients, full_range_flag }) => {
                // 2 means "not said".
                for (value, given) in [(&mut primaries, colour_primaries), (&mut transfer, transfer_characteristics), (&mut matrix, matrix_coefficients)] {
                    if *given != 2 {
                        *value = *given;
                    }
                }
                full = *full_range_flag;
            }
            // iPhones attach the Display P3 profile, whose name is in UTF-16. Other profiles count
            // as sRGB: cameras write no others into HEIC, and a scanner's would be a little off.
            Any::Colr(Colr::Prof { profile }) => wide |= profile.windows(4).any(|w| w == b"\0P\x003"),
            _ => {}
        }
    }
    if wide {
        primaries = 12; // Display P3 in ITU-T H.273, which numbers all of these
    }
    (primaries, transfer, matrix, full)
}

fn properties(meta: &Meta, item: u32) -> impl Iterator<Item = &Any> {
    let iprp = meta.get::<Iprp>();
    let used = iprp
        .into_iter()
        .flat_map(|p| &p.ipma)
        .flat_map(|m| &m.item_properties)
        .filter(move |p| p.item_id == item)
        .flat_map(|p| &p.associations);
    // Numbered from 1; 0 means none.
    used.filter_map(move |a| iprp?.ipco.properties.get((a.property_index as usize).checked_sub(1)?))
}

fn size(meta: &Meta, item: u32) -> Option<(u32, u32)> {
    let ispe = properties(meta, item).find_map(|p| if let Any::Ispe(s) = p { Some(s) } else { None })?;
    (ispe.width > 0 && ispe.height > 0).then_some((ispe.width, ispe.height))
}

fn locate(meta: &Meta, item: u32, file_length: u64) -> Option<Tile> {
    let place = meta.get::<Iloc>()?.item_locations.iter().find(|l| l.item_id == item)?;
    let [extent] = place.extents.as_slice() else { return None };
    let offset = place.base_offset.checked_add(extent.offset)?;
    let inside = offset.checked_add(extent.length)? <= file_length;
    // Method 0: counted from the start of the file.
    (place.construction_method == 0 && inside).then_some(Tile { offset, length: extent.length })
}

/// ISO/IEC 14496-15, annex E: "hvc1.1.6.L93.B0".
fn codec(h: &Hvcc) -> String {
    let space = ["", "A", "B", "C"][(h.general_profile_space & 3) as usize];
    let compatibility = u32::from_be_bytes(h.general_profile_compatibility_flags).reverse_bits();
    let tier = if h.general_tier_flag { 'H' } else { 'L' };
    let mut codec = format!("hvc1.{space}{}.{compatibility:X}.{tier}{}", h.general_profile_idc, h.general_level_idc);
    let constraints = &h.general_constraint_indicator_flags;
    let used = constraints.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    for byte in &constraints[..used] {
        codec += &format!(".{byte:X}");
    }
    codec
}

/// The atom without its header, as WebCodecs wants it.
fn body(h: &Hvcc) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    h.encode_body(&mut out).ok()?;
    Some(out)
}

/// Apple leaves primaries and transfer open in the video's own set-up data. Android's decoder then
/// takes the picture for a video with limited range and makes it too bright, whatever WebCodecs is
/// told. The fields have a fixed width, so the values can be filled in where they are.
///
/// They are found by their pattern. Reading up to them properly would take a parser for all that comes
/// before in an H.265 sequence parameter set (SPS), whose parts have variable lengths and depend on
/// each other, and for the escape bytes in between.
fn with_colour(mut setup: Vec<u8>, (primaries, transfer, _, _): (u16, u16, u16, bool)) -> Vec<u8> {
    // From H.265, E.2.1: video_format 5, full range, "colours follow", 2 and 2 for "not said", and
    // BT.601's matrix. The same 29 bits could stand somewhere else by chance, and the photo would
    // then look wrong or not open. How often is not measured; it should be rare for a pattern this long.
    const OPEN: u32 = 0b1_0111 << 24 | 2 << 16 | 2 << 8 | 6;
    const LENGTH: usize = 29;
    let bit = |setup: &[u8], at: usize| (setup[at / 8] >> (7 - at % 8) & 1) as u32;
    let bits = setup.len() * 8;
    let found = (0..bits.saturating_sub(LENGTH)).find(|at| (0..LENGTH).fold(0, |v, i| v << 1 | bit(&setup, at + i)) == OPEN);
    if let Some(at) = found {
        let values = (primaries as u32) << 8 | transfer as u32;
        for i in 0..16 {
            let (place, mask) = ((at + 5 + i) / 8, 0x80 >> ((at + 5 + i) % 8));
            if values >> (15 - i) & 1 == 1 { setup[place] |= mask } else { setup[place] &= !mask }
        }
    }
    setup
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_the_colours_apple_leaves_open() {
        // The end of the SPS that macOS 27 writes.
        let apple = vec![0x87, 0xb9, 0x16, 0x55, 0x37, 0x02, 0x02, 0x06, 0x00, 0x80];
        assert_eq!(with_colour(apple, (12, 13, 6, true)), [0x87, 0xb9, 0x16, 0x55, 0x37, 0x0c, 0x0d, 0x06, 0x00, 0x80]);
        let said = vec![0x87, 0xb9, 0x16, 0x55, 0x37, 0x01, 0x0d, 0x06, 0x00, 0x80];
        assert_eq!(with_colour(said.clone(), (12, 13, 6, true)), said);
    }
}
