//! score <reference.png> <picture.jpg>...: the SSIMULACRA2 score of each, or why there is none.

use fast_ssim2::{PixelFormat, PixelView, compute_ssimulacra2};

fn main() {
    let mut args = std::env::args().skip(1);
    let reference = image::open(args.next().expect("a reference")).unwrap().into_rgb8();
    let (w, h) = reference.dimensions();
    for file in args {
        let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(std::fs::read(&file).unwrap()));
        let pixels = decoder.decode().unwrap();
        if decoder.dimensions() != Some((w as usize, h as usize)) {
            println!("{file}\t{:?} instead of {w}x{h}", decoder.dimensions());
            continue;
        }
        let view = |data| PixelView::new(data, w, h, w as usize * 3, PixelFormat::RGB8_SRGB).unwrap();
        println!("{file}\t{:.2}", compute_ssimulacra2(&view(&reference), &view(&pixels)).unwrap());
    }
}
