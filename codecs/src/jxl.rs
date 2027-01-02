use crop_top_core::{Encode, Picture, Qualities};
use jixel::EncodeConfig;
use jxl::api::{AlphaMode, Event, JxlDecoder, JxlDecoderOptions, JxlOutputBuffer, JxlPixelFormat};

use crate::read::to_srgb;
use crate::{NotWritten, Opened, Refused};

pub(crate) fn read(file: &[u8], fits: impl Fn(u32, u32) -> Result<(), Refused>) -> Result<Opened, Refused> {
    let mut options = JxlDecoderOptions::default();
    options.alpha_mode = AlphaMode::Unpremultiplied;
    let mut decoder = JxlDecoder::new(options);
    let mut rest = file;
    let broken = |_| Refused::Broken;
    // Up to the size and the colours, then up to the first picture's header, then its pixels.
    while decoder.process(&mut rest, None, None).map_err(broken)? != Event::BasicInfo {
        if rest.is_empty() {
            return Err(Refused::Broken);
        }
    }
    let info = decoder.basic_info().ok_or(Refused::Broken)?;
    let (width, height, extra) = (info.size.0 as u32, info.size.1 as u32, info.extra_channels.len());
    fits(width, height)?;
    decoder.set_pixel_format(JxlPixelFormat::rgba8(extra)).map_err(broken)?;
    let profile = decoder.output_color_profile().and_then(|p| p.try_as_icc().map(|icc| icc.into_owned()));
    let mut rgba = vec![255; width as usize * height as usize * 4];
    let row = width as usize * 4;
    loop {
        let mut out = [JxlOutputBuffer::new(&mut rgba, height as usize, row)];
        match decoder.process(&mut rest, Some(&mut out), None).map_err(broken)? {
            Event::FrameComplete { .. } | Event::Complete => break,
            Event::NeedMoreInput { .. } => return Err(Refused::Broken),
            _ => {}
        }
    }
    let mut picture = Picture { width, height, rgba };
    if let Some(profile) = profile {
        to_srgb(&mut picture, &profile);
    }
    Ok(Opened::upright(picture))
}

pub struct JpegXl;

impl Encode for JpegXl {
    type Error = NotWritten;

    fn qualities(&self) -> Option<Qualities> {
        // On SSIMULACRA2, they look like JPEG 20, 75 and 90.
        Some(Qualities { lowest: 20, good: 80, usual: 90, highest: 100 })
    }

    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, NotWritten> {
        let config = EncodeConfig::default().with_quality(quality.into());
        let (width, height) = (picture.width as usize, picture.height as usize);
        jixel::encode_image_with_alpha(&picture.rgba, width, height, &config).map_err(NotWritten::because)
    }
}
