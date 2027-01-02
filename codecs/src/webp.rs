use std::ptr;

use crop_top_core::{Encode, Picture, Qualities};
use libwebp_sys as ffi;

use crate::NotWritten;

/// With Google's own encoder, because it gets the most out of every byte.
pub struct WebP;

impl Encode for WebP {
    type Error = NotWritten;

    fn qualities(&self) -> Option<Qualities> {
        // On SSIMULACRA2, over 6 photos, WebP 20 scores 44 and JPEG 20 40; WebP 80 scores 76 and JPEG 75 78. 90 is
        // where the two look alike. Measured with a browser's encoder, which is this one.
        Some(Qualities { lowest: 20, good: 80, usual: 90, highest: 100 })
    }

    fn encode(&mut self, picture: &Picture, quality: u8) -> Result<Vec<u8>, NotWritten> {
        let failed = |why: &str| NotWritten(format!("WebP: {why}"));
        let mut config = ffi::WebPConfig::new().map_err(|()| failed("another version of the library"))?;
        config.quality = quality.into();
        config.thread_level = 1;
        let mut image = ffi::WebPPicture::new().map_err(|()| failed("another version of the library"))?;
        image.width = picture.width as i32;
        image.height = picture.height as i32;
        // SAFETY: the picture has as many rows and columns as `image` says, and what the library takes for itself is
        // given back below on every way out.
        unsafe {
            let mut writer = std::mem::zeroed::<ffi::WebPMemoryWriter>();
            ffi::WebPMemoryWriterInit(&mut writer);
            image.writer = Some(ffi::WebPMemoryWrite);
            image.custom_ptr = ptr::from_mut(&mut writer).cast();
            let done = ffi::WebPPictureImportRGBA(&mut image, picture.rgba.as_ptr(), picture.width as i32 * 4) != 0
                && ffi::WebPEncode(&config, &mut image) != 0;
            let file = done.then(|| std::slice::from_raw_parts(writer.mem, writer.size).to_vec());
            ffi::WebPPictureFree(&mut image);
            ffi::WebPMemoryWriterClear(&mut writer);
            file.ok_or_else(|| failed(&format!("{:?}", image.error_code)))
        }
    }
}
