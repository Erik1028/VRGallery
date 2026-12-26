//! Thumbnails: the ones the Python app already made, or one made here and kept in memory.

use crate::{convert::upright, library::Photo};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, GrayImage, ImageDecoder, ImageReader, RgbImage};
use sha1::{Digest, Sha1};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub const THUMB_PX: u32 = 512;
/// How much of our own making to remember (about 1500 thumbnails).
const KEEP_BYTES: usize = 64 << 20;

/// imaging.thumb_key: the file name of a photo's thumbnail.
pub fn key(path: &str, mtime: f64, size: u64) -> String {
    let id = format!("{}|{}|{size}", path.to_lowercase(), mtime as i64);
    Sha1::digest(id.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Default)]
struct Made {
    jpegs: HashMap<String, Arc<Vec<u8>>>,
    order: std::collections::VecDeque<String>,
    bytes: usize,
}

pub struct Thumbs {
    dir: PathBuf,
    made: Mutex<Made>,
}

impl Thumbs {
    pub fn new(library_dir: &Path) -> Self {
        Thumbs { dir: library_dir.join("thumbs"), made: Mutex::default() }
    }

    pub fn on_disk(&self, p: &Photo) -> PathBuf {
        self.dir.join(key(&p.path, p.mtime, p.size) + ".jpg")
    }

    /// A JPEG, or None for a video or a picture that cannot be read.
    pub fn get(&self, p: &Photo) -> Option<Arc<Vec<u8>>> {
        if let Some(b) = fs::read(self.on_disk(p)).ok().filter(|b| b.len() > 4) {
            return Some(Arc::new(b));
        }
        if p.video {
            return None;
        }
        let k = key(&p.path, p.mtime, p.size);
        if let Some(b) = self.made.lock().unwrap().jpegs.get(&k) {
            return Some(b.clone());
        }
        let jpeg = Arc::new(make(Path::new(&p.path)).ok()?);
        let mut m = self.made.lock().unwrap();
        if m.jpegs.insert(k.clone(), jpeg.clone()).is_none() {
            m.bytes += jpeg.len();
            m.order.push_back(k);
        }
        while m.bytes > KEEP_BYTES {
            let Some(old) = m.order.pop_front() else { break };
            m.bytes -= m.jpegs.remove(&old).map_or(0, |b| b.len());
        }
        Some(jpeg)
    }
}

/// The picture upright: its size, and itself at thumbnail size.
fn small(path: &Path) -> image::ImageResult<(u32, u32, RgbImage)> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    let (w, h) = (img.width(), img.height());
    // averaged down most of the way, which is quick, and sharply the rest
    if w.max(h) > THUMB_PX * 3 {
        img = img.thumbnail(THUMB_PX * 2, THUMB_PX * 2);
    }
    if w.max(h) > THUMB_PX {
        img = img.resize(THUMB_PX, THUMB_PX, FilterType::Lanczos3);
    }
    Ok((w, h, img.to_rgb8()))
}

fn jpeg(img: &RgbImage) -> image::ImageResult<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85).encode_image(img)?;
    Ok(out)
}

pub fn make(path: &Path) -> image::ImageResult<Vec<u8>> {
    jpeg(&small(path)?.2)
}

/// The picture at no more than `px` a side, for a smaller screen than this one.
pub fn fit(path: &Path, px: u32, quality: u8) -> Result<Vec<u8>, String> {
    jpg(&within(upright(path).map_err(|e| e.to_string())?, px)?, quality)
}

/// The same picture, no more than `px` a side.
pub fn within(img: RgbImage, px: u32) -> Result<RgbImage, String> {
    let most = img.width().max(img.height());
    if most <= px {
        return Ok(img);
    }
    let side = |x: u32| ((f64::from(x) * f64::from(px) / f64::from(most)).round() as u32).max(1);
    resized(&img, side(img.width()), side(img.height()))
}

/// Exactly that size, sharply.
pub fn resized(img: &RgbImage, w: u32, h: u32) -> Result<RgbImage, String> {
    use fast_image_resize::{images::{Image, ImageRef}, PixelType, Resizer};
    let mut to = Image::new(w, h, PixelType::U8x3);
    let from = ImageRef::new(img.width(), img.height(), img.as_raw(), PixelType::U8x3).map_err(|e| e.to_string())?;
    Resizer::new().resize(&from, &mut to, None).map_err(|e| e.to_string())?;
    RgbImage::from_raw(w, h, to.into_vec()).ok_or_else(|| "too small".into())
}

/// The middle of a photo at exactly that size, from its thumbnail when that is large enough.
pub fn cover(thumbs: &Thumbs, p: &Photo, w: u32, h: u32) -> Result<RgbImage, String> {
    let small = thumbs.get(p).and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgb8()).filter(|i| i.width() >= w && i.height() >= h);
    let img = match small {
        Some(i) => i,
        None => upright(Path::new(&p.path)).map_err(|e| e.to_string())?,
    };
    let scale = f64::max(f64::from(w) / f64::from(img.width()), f64::from(h) / f64::from(img.height()));
    let side = |x: u32, least: u32| ((f64::from(x) * scale).round() as u32).max(least);
    let img = resized(&img, side(img.width(), w), side(img.height(), h))?;
    Ok(image::imageops::crop_imm(&img, (img.width() - w) / 2, (img.height() - h) / 2, w, h).to_image())
}

pub fn jpg(img: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    if img.width().max(img.height()) > 65_535 {
        return Err("too large for a JPG".into());
    }
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, quality);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    e.encode(img.as_raw(), img.width() as u16, img.height() as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Everything the library wants to know from the pixels: imaging.deep_scan.
pub struct Look {
    pub width: u32,
    pub height: u32,
    /// Average brightness, 0 to 255.
    pub luma: f64,
    /// 64 bits that stay nearly the same for nearly the same picture.
    pub dhash: String,
    pub jpeg: Vec<u8>,
}

pub fn look(path: &Path) -> image::ImageResult<Look> {
    let (width, height, img) = small(path)?;
    // Pillow's grey, not the image crate's: the hashes have to match the ones already stored
    let grey = GrayImage::from_fn(img.width(), img.height(), |x, y| {
        let [r, g, b] = img.get_pixel(x, y).0.map(u32::from);
        image::Luma([((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8])
    });
    let luma = grey.pixels().map(|p| u64::from(p.0[0])).sum::<u64>() as f64 / f64::from(grey.width() * grey.height()).max(1.0);
    let tiny = image::imageops::resize(&grey, 9, 8, FilterType::Lanczos3);
    let mut bits = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            bits = bits << 1 | u64::from(tiny.get_pixel(x, y).0[0] > tiny.get_pixel(x + 1, y).0[0]);
        }
    }
    Ok(Look { width, height, luma, dhash: format!("{bits:016x}"), jpeg: jpeg(&img)? })
}

/// Whole or not at all: the window may ask for it at any moment.
pub fn keep(file: &Path, jpeg: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension(format!("{}.part", std::process::id()));
    fs::write(&part, jpeg)?;
    crate::named(&part, file).inspect_err(|_| drop(fs::remove_file(&part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_file_name_as_python() {
        // hashlib.sha1(r"c:\p\Á b.png|1700000000|123".lower().encode()).hexdigest()
        assert_eq!(key(r"C:\p\Á b.png", 1700000000.98, 123), PYTHON_KEY);
    }
    const PYTHON_KEY: &str = "0670b2d46f601a01a52b1aab1714e594305422cd";

    #[test]
    fn makes_one_and_remembers_it() {
        let dir = std::env::temp_dir().join(format!("vrg-thumb-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([200, 30, 30, 128])).save(&file).unwrap();
        let mut p = Photo { path: file.to_string_lossy().into_owned(), size: 1, ..Default::default() };
        let t = Thumbs::new(&dir);
        let jpeg = t.get(&p).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (512, 288));
        assert!(!dir.join("thumbs").exists(), "it must not write into the library");
        fs::remove_file(&file).unwrap();
        assert!(t.get(&p).is_some(), "remembered");
        p.size = 2;
        assert!(t.get(&p).is_none(), "another file by the same name");
        let _ = fs::remove_dir_all(dir);
    }
}
