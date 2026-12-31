use crop_top_core::{Picture, resize};
use image::ExtendedColorType;
use image::codecs::ico::{IcoEncoder, IcoFrame};

use crate::NotWritten;

/// What a browser's tab, a taskbar and a file list show at common screen densities.
const USUAL: [u32; 3] = [48, 32, 16];

/// An icon with sides of at most 256 pixels. It can hold the picture once, or also in the usual smaller
/// sizes, of which each program takes the one it needs.
pub fn write_ico(picture: Picture, smaller_too: bool) -> Result<Vec<u8>, NotWritten> {
    let longest = picture.width.max(picture.height);
    let mut pictures = vec![picture];
    if smaller_too {
        for size in USUAL.into_iter().filter(|size| *size < longest) {
            let side = |side: u32| (side * size).div_ceil(longest);
            // From the largest one each time, so that none is scaled twice.
            let target = (side(pictures[0].width), side(pictures[0].height));
            pictures.push(resize(pictures[0].clone(), target));
        }
    }
    let frames: Result<Vec<_>, _> = pictures.iter().map(|p| IcoFrame::as_png(&p.rgba, p.width, p.height, ExtendedColorType::Rgba8)).collect();
    let mut file = Vec::new();
    frames.and_then(|frames| IcoEncoder::new(&mut file).encode_images(&frames)).map_err(NotWritten::because)?;
    Ok(file)
}
