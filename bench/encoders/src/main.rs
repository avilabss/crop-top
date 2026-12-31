//! encoders <folder of PNGs named *_<limit in bytes>.png> <path to cjpegli> > encoders.tsv
//!
//! For each picture and encoder: the best quality setting that stays within the limit, the size it
//! gives, its SSIMULACRA2 score (100 is identical, 90 is hard to tell apart, 70 is good) and how
//! long one encode took.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use fast_ssim2::{PixelFormat, PixelView, Ssimulacra2Reference};

struct Source<'a> {
    rgb: &'a [u8],
    width: u32,
    height: u32,
    ppm: &'a Path,
}

type Encode = Box<dyn Fn(&Source, u8, bool) -> Vec<u8>>;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("the folder of pictures");
    let cjpegli = args.next().expect("the path to cjpegli");
    let encoders: Vec<(&str, Encode)> = vec![
        ("libjpeg-turbo", Box::new(|s, q, full| mozjpeg_c(s, q, full, true))),
        ("mozjpeg C, progressive", Box::new(|s, q, full| mozjpeg_c(s, q, full, false))),
        ("mozjpeg-rs, baseline", Box::new(|s, q, full| mozjpeg_rs(s, q, full, mozjpeg_rs::Preset::BaselineBalanced))),
        ("mozjpeg-rs, progressive", Box::new(|s, q, full| mozjpeg_rs(s, q, full, mozjpeg_rs::Preset::ProgressiveBalanced))),
        ("mozjpeg-rs, no trellis", Box::new(mozjpeg_rs_plain)),
        ("jpeg-encoder", Box::new(jpeg_encoder)),
        ("jpegli, baseline", { let c = cjpegli.clone(); Box::new(move |s, q, full| jpegli(&c, s, q, full, 0)) }),
        ("jpegli, progressive", Box::new(move |s, q, full| jpegli(&cjpegli, s, q, full, 2))),
    ];

    println!("picture\tlimit\tencoder\tcolour\tquality\tbytes\tscore\tms");
    let mut files: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..std::thread::available_parallelism().unwrap().get() / 2 {
            let (files, encoders, next) = (&files, &encoders as *const _ as usize, &next);
            threads.spawn(move || {
                // The encoders hold no state; the pointer only gets them past `Sync`.
                let encoders = unsafe { &*(encoders as *const Vec<(&str, Encode)>) };
                while let Some(file) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    compare(file, encoders);
                }
            });
        }
    });
}

fn compare(file: &Path, encoders: &[(&str, Encode)]) {
    let name = file.file_stem().unwrap().to_str().unwrap();
    let limit: usize = name.rsplit('_').next().unwrap().parse().unwrap();
    let picture = image::open(file).unwrap().into_rgb8();
    let (width, height) = picture.dimensions();
    let ppm = std::env::temp_dir().join(format!("{name}.ppm"));
    let mut data = format!("P6\n{width} {height}\n255\n").into_bytes();
    data.extend_from_slice(&picture);
    std::fs::write(&ppm, data).unwrap();
    let source = Source { rgb: &picture, width, height, ppm: &ppm };
    let reference = Ssimulacra2Reference::new(&view(&picture, width, height)).unwrap();

    for (encoder, encode) in encoders {
        for full in [false, true] {
            let (mut fits, mut above, mut best) = (0u8, 101u8, None);
            while above - fits > 1 {
                let quality = (fits + above) / 2;
                let start = Instant::now();
                let jpeg = encode(&source, quality, full);
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                if jpeg.len() <= limit {
                    fits = quality;
                    best = Some((jpeg, ms));
                } else {
                    above = quality;
                }
            }
            let colour = if full { "4:4:4" } else { "4:2:0" };
            match best {
                None => println!("{name}\t{limit}\t{encoder}\t{colour}\t\t\t\t"),
                Some((jpeg, ms)) => {
                    let decoded = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(&jpeg)).decode().unwrap();
                    let score = if decoded.len() == source.rgb.len() {
                        reference.compare(&view(&decoded, width, height)).unwrap()
                    } else {
                        f64::NAN
                    };
                    println!("{name}\t{limit}\t{encoder}\t{colour}\t{fits}\t{}\t{score:.2}\t{ms:.2}", jpeg.len());
                }
            }
        }
    }
    std::fs::remove_file(ppm).unwrap();
}

fn view(rgb: &[u8], width: u32, height: u32) -> PixelView<'_> {
    PixelView::new(rgb, width, height, width as usize * 3, PixelFormat::RGB8_SRGB).unwrap()
}

/// `plain` turns off everything mozjpeg adds, which leaves what browsers and most sites use.
fn mozjpeg_c(s: &Source, quality: u8, full: bool, plain: bool) -> Vec<u8> {
    let mut c = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
    c.set_size(s.width as usize, s.height as usize);
    if plain {
        c.set_fastest_defaults();
    }
    c.set_quality(quality as f32);
    let size = if full { (1, 1) } else { (2, 2) };
    c.set_chroma_sampling_pixel_sizes(size, size);
    let mut c = c.start_compress(Vec::new()).unwrap();
    c.write_scanlines(s.rgb).unwrap();
    c.finish().unwrap()
}

fn mozjpeg_rs(s: &Source, quality: u8, full: bool, preset: mozjpeg_rs::Preset) -> Vec<u8> {
    let subsampling = if full { mozjpeg_rs::Subsampling::S444 } else { mozjpeg_rs::Subsampling::S420 };
    mozjpeg_rs::Encoder::new(preset)
        .quality(quality)
        .subsampling(subsampling)
        .encode_rgb(s.rgb, s.width, s.height)
        .unwrap()
}

fn mozjpeg_rs_plain(s: &Source, quality: u8, full: bool) -> Vec<u8> {
    let subsampling = if full { mozjpeg_rs::Subsampling::S444 } else { mozjpeg_rs::Subsampling::S420 };
    mozjpeg_rs::Encoder::new(mozjpeg_rs::Preset::BaselineBalanced)
        .trellis(mozjpeg_rs::TrellisConfig::disabled())
        .quality(quality)
        .subsampling(subsampling)
        .encode_rgb(s.rgb, s.width, s.height)
        .unwrap()
}

fn jpeg_encoder(s: &Source, quality: u8, full: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, quality);
    e.set_optimized_huffman_tables(true);
    e.set_sampling_factor(if full { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 });
    e.encode(s.rgb, s.width as u16, s.height as u16, jpeg_encoder::ColorType::Rgb).unwrap();
    out
}

fn jpegli(cjpegli: &str, s: &Source, quality: u8, full: bool, progressive: u8) -> Vec<u8> {
    let out = s.ppm.with_extension("jpg");
    let ok = Command::new(cjpegli)
        .args([s.ppm, out.as_path()])
        .args(["-q", &quality.to_string(), "-p", &progressive.to_string()])
        .arg(if full { "--chroma_subsampling=444" } else { "--chroma_subsampling=420" })
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(ok.success());
    let jpeg = std::fs::read(&out).unwrap();
    std::fs::remove_file(out).unwrap();
    jpeg
}
