use crop_top_core::Picture;
use gif::{Encoder, Frame};

use crate::NotWritten;
use crate::colours::reduce;

/// With at most `colours` colours, 2 to 256, which is all the format has.
pub fn write_gif(picture: &Picture, colours: u16) -> Result<Vec<u8>, NotWritten> {
    let side = |side: u32| u16::try_from(side).map_err(NotWritten::because);
    let (width, height) = (side(picture.width)?, side(picture.height)?);
    let indexed = reduce(picture, colours);
    let frame = Frame { width, height, buffer: indexed.pixels.into(), transparent: indexed.clear, ..Frame::default() };
    let mut file = Vec::new();
    Encoder::new(&mut file, width, height, indexed.colours.as_flattened())
        .and_then(|mut encoder| encoder.write_frame(&frame))
        .map_err(NotWritten::because)?;
    Ok(file)
}
