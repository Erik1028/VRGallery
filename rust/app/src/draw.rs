//! Pictures with words on them, drawn by Windows (Direct2D and DirectWrite): names from VRChat are
//! full of letters no single font has, and Windows finds each of them somewhere.

use image::RgbImage;
use std::{path::Path, sync::OnceLock};
use vrg_core::{export, pages::Stats, thumbs, thumbs::Thumbs, Photo};
use windows::{
    core::{w, Result as Win, HSTRING},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnDemand, WICBitmapLockRead},
        },
        System::Com::{CoCreateInstance, CoIncrementMTAUsage, CLSCTX_INPROC_SERVER},
    },
};
use windows_numerics::Vector2;

const GROUND: u32 = 0x0d0f15;
const CARD: u32 = 0x1c2130;
const TEXT: u32 = 0xf0f3fa;
const DIM: u32 = 0x98a2b8;
const FAINT: u32 = 0x657089;
const NAME: &str = "VR Gallery";

type Done<T> = Result<T, String>;

fn say(e: windows::core::Error) -> String {
    format!("Windows could not draw it: {}", e.message())
}

fn color(c: u32, a: f32) -> D2D1_COLOR_F {
    let one = |shift: u32| (c >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: one(16), g: one(8), b: one(0), a }
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x3d8bff)
}

#[derive(Clone, Copy)]
struct Font {
    size: f32,
    bold: bool,
    color: u32,
}

fn font(size: f32, bold: bool, color: u32) -> Font {
    Font { size, bold, color }
}

#[derive(Clone, Copy)]
struct Place {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Place {
    Place { x, y, w, h }
}

struct Canvas {
    on: ID2D1RenderTarget,
    bitmap: IWICBitmap,
    write: IDWriteFactory,
    w: u32,
    h: u32,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Win<Self> {
        // the threads commands run on have no COM of their own
        static COM: OnceLock<()> = OnceLock::new();
        COM.get_or_init(|| drop(unsafe { CoIncrementMTAUsage() }));
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let how = D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let on = d2d.CreateWicBitmapRenderTarget(&bitmap, &how)?;
            on.BeginDraw();
            on.Clear(Some(&color(GROUND, 1.0)));
            on.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Canvas { on, bitmap, write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, w, h })
        }
    }

    fn rect(p: Place) -> D2D_RECT_F {
        D2D_RECT_F { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h }
    }

    fn fill(&self, p: Place, radius: f32, c: u32, a: f32) -> Win<()> {
        unsafe {
            let brush = self.on.CreateSolidColorBrush(&color(c, a), None)?;
            self.on.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: Self::rect(p), radiusX: radius, radiusY: radius }, &brush);
        }
        Ok(())
    }

    /// The accent's two colours, from left to right.
    fn line(&self, p: Place, accent: [&str; 2]) -> Win<()> {
        let stop = |position, c| D2D1_GRADIENT_STOP { position, color: color(hex(c), 1.0) };
        unsafe {
            let stops = self.on.CreateGradientStopCollection(&[stop(0.0, accent[0]), stop(1.0, accent[1])], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let way = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: p.x, Y: p.y }, endPoint: Vector2 { X: p.x + p.w, Y: p.y } };
            let brush = self.on.CreateLinearGradientBrush(&way, None, &stops)?;
            self.on.FillRectangle(&Self::rect(p), &brush);
        }
        Ok(())
    }

    fn picture(&self, img: &RgbImage, p: Place, radius: f32) -> Win<()> {
        let pixels: Vec<u8> = img.pixels().flat_map(|c| [c[2], c[1], c[0], 255]).collect();
        let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        unsafe {
            let how = D2D1_BITMAP_PROPERTIES { pixelFormat: format, dpiX: 96.0, dpiY: 96.0 };
            let b = self.on.CreateBitmap(D2D_SIZE_U { width: img.width(), height: img.height() }, Some(pixels.as_ptr().cast()), img.width() * 4, &how)?;
            let brush = self.on.CreateBitmapBrush(&b, None, None)?;
            let scale = (p.w / img.width() as f32, p.h / img.height() as f32);
            brush.SetTransform(&windows_numerics::Matrix3x2 { M11: scale.0, M12: 0.0, M21: 0.0, M22: scale.1, M31: p.x, M32: p.y });
            self.on.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: Self::rect(p), radiusX: radius, radiusY: radius }, &brush);
        }
        Ok(())
    }

    /// One line, cut off with … where `most` ends. -> how wide it came out
    fn text(&self, s: &str, x: f32, y: f32, most: f32, f: Font) -> Win<f32> {
        let (layout, width) = self.lay(s, most, f)?;
        unsafe {
            let brush = self.on.CreateSolidColorBrush(&color(f.color, 1.0), None)?;
            self.on.DrawTextLayout(Vector2 { X: x, Y: y }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
        Ok(width)
    }

    /// The same, ending at `right`.
    fn text_to(&self, s: &str, right: f32, y: f32, most: f32, f: Font) -> Win<f32> {
        let w = self.lay(s, most, f)?.1;
        self.text(s, right - w, y, most, f)
    }

    /// A little smaller before anything is cut off.
    fn fit(&self, s: &str, x: f32, y: f32, most: f32, f: Font) -> Win<f32> {
        let wide = self.lay(s, f32::MAX, f)?.1;
        let size = if wide > most { (f.size * most / wide).floor().max(f.size * 0.62) } else { f.size };
        self.text(s, x, y, most, Font { size, ..f })
    }

    fn lay(&self, s: &str, most: f32, f: Font) -> Win<(IDWriteTextLayout, f32)> {
        // a name may bring line breaks and the like along; one line stays one line
        let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        unsafe {
            let weight = if f.bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let how = self.write.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, f.size, w!("en-us"))?;
            how.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.write.CreateTextLayout(&HSTRING::from(s), &how, most.min(100_000.0), f.size * 2.0)?;
            let dots = self.write.CreateEllipsisTrimmingSign(&layout)?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.width))
        }
    }

    fn done(self) -> Win<RgbImage> {
        unsafe {
            self.on.EndDraw(None, None)?;
            let lock = self.bitmap.Lock(std::ptr::null(), WICBitmapLockRead.0 as u32)?;
            let (stride, mut size, mut data) = (lock.GetStride()? as usize, 0, std::ptr::null_mut());
            lock.GetDataPointer(&mut size, &mut data)?;
            let all = std::slice::from_raw_parts(data, size as usize);
            Ok(RgbImage::from_fn(self.w, self.h, |x, y| {
                let i = y as usize * stride + x as usize * 4;
                image::Rgb([all[i + 2], all[i + 1], all[i]])
            }))
        }
    }
}

/// The photo with a band under it: the world, when, and who was there.
pub fn card(photo: &Photo, people: &[&str], accent: [&str; 2], px: u32) -> Done<RgbImage> {
    let img = thumbs::within(vrg_core::convert::upright(Path::new(&photo.path)).map_err(|e| e.to_string())?, px)?;
    let (w, h) = img.dimensions();
    let tall = (h * 135 / 1000).max(96);
    // the lower edge of the photo, out of focus and nearly dark, so that the band belongs to it
    let edge = image::imageops::crop_imm(&img, 0, h.saturating_sub(tall), w, tall.min(h)).to_image();
    let edge = thumbs::resized(&edge, (w / 24).max(1), (tall / 24).max(1))?;
    let edge = image::imageops::resize(&image::imageops::blur(&edge, 0.8), w, tall, image::imageops::FilterType::CatmullRom);
    let draw = || {
        let c = Canvas::new(w, h + tall)?;
        let (wide, top, band) = (w as f32, h as f32, tall as f32);
        let pad = (band * 0.30).floor();
        c.picture(&edge, at(0.0, top, wide, band), 0.0)?;
        c.fill(at(0.0, top, wide, band), 0.0, GROUND, 0.82)?;
        c.picture(&img, at(0.0, 0.0, wide, top), 0.0)?;
        c.line(at(0.0, top, wide, 4.0), accent)?;
        let size = (band * 0.15).floor().max(11.0);
        let mark = c.text_to(NAME, wide - pad, top + band - pad * 0.75 - size, wide, font(size, true, FAINT))?;
        let most = (wide - pad * 3.0 - mark).max(60.0);
        c.fit(if photo.world.is_empty() { "Unknown world" } else { &photo.world }, pad, top + pad * 0.72, most, font((band * 0.34).floor(), true, TEXT))?;
        let mut with = people.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        if people.len() > 3 {
            with.push_str(&format!(" +{}", people.len() - 3));
        }
        if !with.is_empty() {
            with.insert_str(0, "with ");
        }
        let sub: Vec<String> = [export::long_date(&photo.taken), with].into_iter().filter(|s| !s.is_empty()).collect();
        c.fit(&sub.join("   ·   "), pad, top + pad * 0.72 + band * 0.42, most, font((band * 0.21).floor(), false, DIM))?;
        c.done()
    };
    draw().map_err(say)
}

const GAP: f32 = 14.0;

/// Photos side by side under a title.
pub fn sheet(thumbs: &Thumbs, photos: &[&Photo], title: &str, sub: &str, accent: [&str; 2]) -> Done<RgbImage> {
    let (cols, w, h, margin, head) = (photos.len().clamp(1, 4), 460.0, 258.0, 40.0, 154.0);
    let rows = photos.len().div_ceil(cols) as f32;
    // a title needs some room even over a single photo
    let wide = (margin * 2.0 + cols as f32 * (w + GAP) - GAP).max(1000.0);
    let left = (wide - (cols as f32 * (w + GAP) - GAP)) / 2.0;
    let pics = covers(thumbs, photos, w as u32, h as u32);
    let draw = || {
        let tall = head + rows * (h + GAP) - GAP + 74.0;
        let c = Canvas::new(wide as u32, tall as u32)?;
        c.fit(title, margin, 34.0, wide - margin * 2.0, font(40.0, true, TEXT))?;
        c.text(sub, margin, 92.0, wide - margin * 2.0, font(20.0, false, DIM))?;
        c.line(at(margin, 132.0, wide - margin * 2.0, 4.0), accent)?;
        for (i, p) in pics.iter().enumerate() {
            c.photo(p, at(left + (i % cols) as f32 * (w + GAP), head + (i / cols) as f32 * (h + GAP), w, h))?;
        }
        c.text(NAME, margin, tall - 50.0, wide, font(18.0, true, FAINT))?;
        c.done()
    };
    draw().map_err(say)
}

/// Every photo at that size, several at a time: some have to be made from the 4K file.
fn covers(thumbs: &Thumbs, photos: &[&Photo], w: u32, h: u32) -> Vec<Option<RgbImage>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![None; photos.len()]);
    std::thread::scope(|s| {
        for _ in 0..photos.len().min(4) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(p) = photos.get(i) else { return };
                let img = thumbs::cover(thumbs, p, w, h).ok();
                done.lock().unwrap()[i] = img;
            });
        }
    });
    done.into_inner().unwrap()
}

impl Canvas {
    /// A photo, or an empty place where it could not be read.
    fn photo(&self, img: &Option<RgbImage>, p: Place) -> Win<()> {
        match img {
            Some(img) => self.picture(img, p, 12.0),
            None => self.fill(p, 12.0, CARD, 1.0),
        }
    }

    fn list(&self, x: f32, mut y: f32, w: f32, title: &str, rows: &[(&str, usize)], accent: [&str; 2]) -> Win<()> {
        self.text(title, x, y, w, font(17.0, true, DIM))?;
        y += 36.0;
        let top = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1) as f32;
        for (name, n) in rows {
            self.text(name, x, y, w * 0.52, font(19.0, false, TEXT))?;
            let (from, most) = (x + w * 0.56, w * 0.32);
            self.fill(at(from, y + 9.0, most, 10.0), 5.0, CARD, 1.0)?;
            self.fill(at(from, y + 9.0, (most * *n as f32 / top).max(10.0), 10.0), 5.0, hex(accent[0]), 1.0)?;
            self.text_to(&number(*n), x + w, y + 1.0, w, font(17.0, false, DIM))?;
            y += 40.0;
        }
        Ok(())
    }
}

/// 12,345
pub fn number(n: usize) -> String {
    let s = n.to_string();
    s.bytes().enumerate().flat_map(|(i, c)| (i > 0 && (s.len() - i) % 3 == 0).then_some(',').into_iter().chain([c as char])).collect()
}

fn size(bytes: u64) -> String {
    let (mut n, mut i) = (bytes as f64, 0);
    while n >= 1024.0 && i < 4 {
        n /= 1024.0;
        i += 1;
    }
    format!("{n:.*} {}", usize::from(i > 0), ["B", "KB", "MB", "GB", "TB"][i])
}

/// A year on one page: figures, the nine photos that stand for it, and where and with whom.
pub fn year(thumbs: &Thumbs, year: &str, s: &Stats, days: usize, best: &[&Photo], accent: [&str; 2]) -> Done<RgbImage> {
    const W: f32 = 1400.0;
    const M: f32 = 48.0;
    let inner = W - M * 2.0;
    let (cell_w, cell_h) = (((inner - GAP * 2.0) / 3.0).floor(), ((inner - GAP * 2.0) / 3.0 * 9.0 / 16.0).floor());
    let grid = if best.is_empty() { 0.0 } else { best.len().div_ceil(3) as f32 * (cell_h + GAP) - GAP + 46.0 };
    let (worlds, people) = (first(&s.top_worlds), first(&s.top_people));
    let lists = worlds.len().max(people.len());
    let lists = if lists == 0 { 0.0 } else { 40.0 + lists as f32 * 40.0 + 30.0 };
    let pics = covers(thumbs, best, cell_w as u32, cell_h as u32);
    let draw = || {
        let c = Canvas::new(W as u32, (250.0 + 150.0 + grid + lists + 76.0) as u32)?;
        let w = c.text(year, M, 28.0, inner, font(112.0, true, TEXT))?;
        c.text("in VRChat", M + w + 22.0, 94.0, inner, font(46.0, true, DIM))?;
        c.line(at(M, 190.0, inner, 4.0), accent)?;
        let word = |n: usize, one: &str| format!("{} {one}{}", number(n), if n == 1 { "" } else { "s" });
        c.text(&format!("{} · {} with a camera out", word(s.photos, "photo"), word(days, "day")), M, 205.0, inner, font(22.0, false, DIM))?;

        let tile = ((inner - GAP * 3.0) / 4.0).floor();
        for (i, (n, what)) in [(number(s.photos), "photos"), (number(s.worlds), "worlds"), (number(s.people), "people"), (size(s.bytes), "captured")].iter().enumerate() {
            let x = M + i as f32 * (tile + GAP);
            c.fill(at(x, 254.0, tile, 112.0), 16.0, CARD, 1.0)?;
            c.text(n, x + 22.0, 266.0, tile - 44.0, font(38.0, true, TEXT))?;
            c.text(what, x + 22.0, 320.0, tile - 44.0, font(18.0, false, DIM))?;
        }
        let mut y = 400.0;
        for (i, p) in pics.iter().enumerate() {
            c.photo(p, at(M + (i % 3) as f32 * (cell_w + GAP), y + (i / 3) as f32 * (cell_h + GAP), cell_w, cell_h))?;
        }
        y += grid;
        let half = (inner - 60.0) / 2.0;
        if !worlds.is_empty() {
            c.list(M, y, half, "Top worlds", &worlds, accent)?;
        }
        if !people.is_empty() {
            c.list(M + half + 60.0, y, half, "Most seen", &people, accent)?;
        }
        y += lists;
        c.text(NAME, M, y + 14.0, inner, font(20.0, true, FAINT))?;
        let worn: Vec<&str> = s.top_avatars.iter().take(3).map(|a| a.name.as_str()).collect();
        if !worn.is_empty() {
            c.text_to(&format!("worn this year: {}", worn.join(", ")), W - M, y + 16.0, inner - 180.0, font(18.0, false, FAINT))?;
        }
        c.done()
    };
    draw().map_err(say)
}

fn first(l: &[vrg_core::pages::Card]) -> Vec<(&str, usize)> {
    l.iter().take(6).map(|c| (c.name.as_str(), c.count)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_find_their_place() {
        assert_eq!((number(7), number(1234567), size(0), size(1536)), ("7".into(), "1,234,567".into(), "0 B".into(), "1.5 KB".into()));
        let c = Canvas::new(400, 100).unwrap();
        let f = font(20.0, false, 0xffffff);
        let (short, long) = (c.text("Ann", 10.0, 10.0, 200.0, f).unwrap(), c.text("a very long name\nthat does not end anywhere near here", 10.0, 50.0, 200.0, f).unwrap());
        assert!(short > 20.0 && short < 60.0 && long > 150.0 && long <= 200.0, "{short} {long}");
        c.fill(at(300.0, 0.0, 100.0, 100.0), 0.0, 0x102030, 1.0).unwrap();
        c.picture(&RgbImage::from_pixel(10, 10, image::Rgb([200, 100, 50])), at(320.0, 20.0, 40.0, 40.0), 0.0).unwrap();
        let img = c.done().unwrap();
        assert_eq!((img.get_pixel(395, 5).0, img.get_pixel(340, 40).0, img.get_pixel(5, 5).0), ([16, 32, 48], [200, 100, 50], [13, 15, 21]));
        assert!((0..100).all(|y| (212..300).all(|x| img.get_pixel(x, y).0 == [13, 15, 21])), "nothing past the end");
        assert!((10..40).any(|y| (10..60).any(|x| img.get_pixel(x, y).0[0] > 200)), "and something before it");
    }
}
