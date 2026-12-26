//! A PNG as a JPG beside it, a tenth to a fifth of the size: imaging.convert_to_jpeg.

use crate::{thumbs, Photo};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Made {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: f64,
}

/// The picture as it is meant to be looked at.
pub fn upright(path: &Path) -> image::ImageResult<RgbImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    Ok(img.to_rgb8())
}

/// How far two pictures of the same size are apart, on average, of 255; a sample is enough.
fn apart(a: &RgbImage, b: &RgbImage) -> f64 {
    let l = a.as_raw().iter().zip(b.as_raw()).step_by(101);
    let n = l.len().max(1) as f64;
    l.map(|(x, y)| f64::from(x.abs_diff(*y))).sum::<f64>() / n
}

/// The original is not touched: whoever recycles it can rely on what was read back here.
pub fn to_jpg(from: &Path, quality: u8) -> Result<Made, String> {
    let say = |e: &dyn std::fmt::Display| e.to_string();
    let img = upright(from).map_err(|e| say(&e))?;
    let (w, h) = (u16::try_from(img.width()), u16::try_from(img.height()));
    let (Ok(w), Ok(h)) = (w, h) else { return Err("too large for a JPG".into()) };
    let mut out = Vec::new();
    let mut e = Encoder::new(&mut out, quality);
    e.set_sampling_factor(SamplingFactor::F_2_2);
    e.set_optimized_huffman_tables(true);
    e.encode(img.as_raw(), w, h, ColorType::Rgb).map_err(|e| say(&e))?;

    let stem = from.with_extension("");
    let mut path = from.with_extension("jpg");
    let mut n = 1;
    while path.exists() {
        path = PathBuf::from(format!("{}_{n}.jpg", stem.display()));
        n += 1;
    }
    let part = path.with_extension("jpg.part");
    let write = || -> Result<(), String> {
        fs::write(&part, &out).map_err(|e| say(&e))?;
        let back = image::load_from_memory_with_format(&fs::read(&part).map_err(|e| say(&e))?, image::ImageFormat::Jpeg).map_err(|e| say(&e))?.to_rgb8();
        if back.dimensions() != img.dimensions() || apart(&img, &back) > 12.0 {
            return Err("the JPG did not come out right".into());
        }
        // it is as old as the photo it was
        if let Ok(t) = fs::metadata(from).and_then(|m| m.modified()) {
            let _ = fs::File::options().write(true).open(&part).and_then(|f| f.set_modified(t));
        }
        crate::named(&part, &path).map_err(|e| say(&e))
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let m = fs::metadata(&path).map_err(|e| say(&e))?;
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
    Ok(Made { size: m.len(), mtime: at.as_secs_f64(), path })
}

/// The thumbnail goes by the file's name, date and size: the same picture under the new ones.
pub fn move_thumb(dir: &Path, old: &Photo, new: &Made) {
    let at = |k: String| dir.join("thumbs").join(k + ".jpg");
    let _ = fs::copy(at(thumbs::key(&old.path, old.mtime, old.size)), at(thumbs::key(&new.path.to_string_lossy(), new.mtime, new.size)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jpg_beside_the_png() {
        let dir = std::env::temp_dir().join(format!("vrg-convert-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.b.png");
        image::RgbaImage::from_fn(640, 361, |x, y| image::Rgba([(x / 3) as u8, (y / 2) as u8, 90, 255])).save(&png).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        fs::File::options().write(true).open(&png).unwrap().set_modified(old).unwrap();
        let first = to_jpg(&png, 92).unwrap();
        assert_eq!((first.path.clone(), first.mtime), (dir.join("a.b.jpg"), 1_700_000_000.0));
        let second = to_jpg(&png, 92).unwrap();
        assert_eq!(second.path, dir.join("a.b_1.jpg"), "a file already there is never written over");
        assert!(apart(&upright(&png).unwrap(), &upright(&first.path).unwrap()) < 3.0);
        fs::write(&png, b"not a picture").unwrap();
        assert!(to_jpg(&png, 92).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3, "nothing half done stays behind");
        fs::remove_dir_all(dir).unwrap();
    }
}
