use crate::Picture;

/// How the pixels in memory lie compared with the picture as it's shown: turned, and perhaps mirrored.
/// Cameras save what the sensor sees and a note on how to hold it. Going by the note while reading
/// spares a second copy of a large photo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    /// Quarter turns clockwise that show it upright.
    pub turns: u8,
    /// Mirrored left to right, after turning.
    pub mirrored: bool,
}

impl Placement {
    /// From EXIF's orientation, 1 to 8. Anything else means upright.
    pub fn from_exif(orientation: u32) -> Self {
        let (turns, mirrored) = match orientation {
            2 => (0, true),
            3 => (2, false),
            4 => (2, true),
            5 => (1, true),
            6 => (1, false),
            7 => (3, true),
            8 => (3, false),
            _ => (0, false),
        };
        Self { turns, mirrored }
    }

    /// The same, with what is shown turned by more quarters clockwise.
    pub fn turned(self, turns: u8) -> Self {
        // Turning a mirrored picture is turning the picture before the mirror the other way.
        let turns = if self.mirrored { 4 - turns % 4 } else { turns };
        Self { turns: (self.turns + turns) % 4, ..self }
    }

    /// Width and height as shown.
    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.turns % 2 == 1 { (height, width) } else { (width, height) }
    }
}

/// A part of a picture, in pixels from the left and the top of what's shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Rows handed over at once: 1 MB for each 1000 pixels of width.
const ROWS: u32 = 256;

/// The side of a square of pixels that is turned at a time, so that it stays in the processor's cache.
const TILE: usize = 32;

/// Gives the rows of a crop from the top to the bottom, some at a time. An error from `take` ends it.
///
/// The crop has to lie within what's shown.
pub fn read_rows<E>(
    picture: &Picture,
    placement: Placement,
    crop: Crop,
    mut take: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    let (width, height) = (picture.width as isize, picture.height as isize);
    // Where the pixel at the top left of what's shown lies, and how far it is to the next one to the right and
    // to the one below, all counted in pixels in memory.
    let (mut start, mut right, down) = match placement.turns % 4 {
        0 => (0, 1, width),
        1 => ((height - 1) * width, -width, 1),
        2 => (height * width - 1, -1, -width),
        _ => (width - 1, width, -1),
    };
    if placement.mirrored {
        start += right * (placement.size((picture.width, picture.height)).0 as isize - 1);
        right = -right;
    }
    let pixels = picture.rgba.as_chunks::<4>().0;
    let at = |x: usize, y: usize| {
        (start + right * (crop.x as usize + x) as isize + down * (crop.y as usize + y) as isize) as usize
    };
    let across = crop.width as usize;

    if right == 1 && down > 0 && crop.width == picture.width {
        for from in (0..crop.height).step_by(ROWS as usize) {
            let rows = ROWS.min(crop.height - from) as usize;
            let first = at(0, from as usize) * 4;
            take(&picture.rgba[first..first + rows * across * 4])?;
        }
        return Ok(());
    }
    let mut out = vec![0; across * ROWS.min(crop.height) as usize * 4];
    for from in (0..crop.height as usize).step_by(ROWS as usize) {
        let rows = (ROWS as usize).min(crop.height as usize - from);
        let out = out[..across * rows * 4].as_chunks_mut::<4>().0;
        if right == 1 {
            for (y, row) in out.chunks_exact_mut(across).enumerate() {
                let first = at(0, from + y);
                row.copy_from_slice(&pixels[first..first + across]);
            }
        } else {
            for top in (0..rows).step_by(TILE) {
                for left in (0..across).step_by(TILE) {
                    for y in top..(top + TILE).min(rows) {
                        for x in left..(left + TILE).min(across) {
                            out[y * across + x] = pixels[at(x, from + y)];
                        }
                    }
                }
            }
        }
        take(out.as_flattened())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 across and 2 down, numbered from 0 in reading order.
    fn numbered() -> Picture {
        Picture { width: 3, height: 2, rgba: (0..6).flat_map(|n| [n, 0, 0, 255]).collect() }
    }

    fn shown(picture: &Picture, placement: Placement, crop: Option<Crop>) -> Vec<u8> {
        let (width, height) = placement.size((picture.width, picture.height));
        let crop = crop.unwrap_or(Crop { x: 0, y: 0, width, height });
        let mut out = Vec::new();
        read_rows(picture, placement, crop, |rows| {
            out.extend(rows.iter().step_by(4));
            Ok::<_, ()>(())
        })
        .unwrap();
        out
    }

    #[test]
    fn shows_what_each_orientation_of_exif_means() {
        // From the table in the EXIF standard: where the first row and the first column belong.
        let wanted: [(u32, [u8; 6]); 8] = [
            (1, [0, 1, 2, 3, 4, 5]),
            (2, [2, 1, 0, 5, 4, 3]),
            (3, [5, 4, 3, 2, 1, 0]),
            (4, [3, 4, 5, 0, 1, 2]),
            (5, [0, 3, 1, 4, 2, 5]),
            (6, [3, 0, 4, 1, 5, 2]),
            (7, [5, 2, 4, 1, 3, 0]),
            (8, [2, 5, 1, 4, 0, 3]),
        ];
        for (orientation, pixels) in wanted {
            assert_eq!(shown(&numbered(), Placement::from_exif(orientation), None), pixels, "{orientation}");
        }
    }

    #[test]
    fn turning_what_is_shown_turns_mirrored_pictures_too() {
        for orientation in 1..=8 {
            let placement = Placement::from_exif(orientation);
            let (width, height) = placement.size((3, 2));
            let upright = Picture {
                width,
                height,
                rgba: shown(&numbered(), placement, None).iter().flat_map(|n| [*n, 0, 0, 255]).collect(),
            };
            for turns in 0..4 {
                let wanted = shown(&upright, Placement { turns, mirrored: false }, None);
                assert_eq!(shown(&numbered(), placement.turned(turns), None), wanted, "{orientation} turned {turns}");
            }
        }
    }

    #[test]
    fn a_crop_counts_from_the_corner_of_what_is_shown() {
        let crop = Crop { x: 1, y: 1, width: 1, height: 2 };
        assert_eq!(shown(&numbered(), Placement::from_exif(6), Some(crop)), [1, 2]);
        let crop = Crop { x: 1, y: 0, width: 2, height: 2 };
        assert_eq!(shown(&numbered(), Placement::default(), Some(crop)), [1, 2, 4, 5]);
    }

    #[test]
    fn a_picture_larger_than_one_portion_comes_whole() {
        let (width, height) = (70, 600);
        let rgba: Vec<u8> = (0..width * height).flat_map(|i| (i as u32).to_le_bytes()).collect();
        let picture = Picture { width: width as u32, height: height as u32, rgba };
        let mut out = Vec::new();
        let whole = Crop { x: 0, y: 0, width: 600, height: 70 };
        read_rows(&picture, Placement { turns: 1, mirrored: false }, whole, |rows| {
            out.extend_from_slice(rows);
            Ok::<_, ()>(())
        })
        .unwrap();
        let pixel = |x: usize, y: usize| u32::from_le_bytes(out[(y * 600 + x) * 4..][..4].try_into().unwrap()) as usize;
        assert!((0..70).all(|y| (0..600).all(|x| pixel(x, y) == (height - 1 - x) * width + y)));
    }
}
