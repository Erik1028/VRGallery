//! The type of 1995. The web view smooths every font there is, so for the Windows 95 look
//! Microsoft Sans Serif is drawn by Windows itself, one glyph after the other and unsmoothed, and
//! every pixel of it becomes a little square in a font made on the spot. Nothing of Microsoft's is
//! shipped: it is made on this PC, from the font that is on it.

use tauri::ipc::Response;
use windows::{
    core::w,
    Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GdiFlush, GetCharWidth32W, GetGlyphIndicesW, GetTextMetricsW, SelectObject, SetBkMode,
        SetTextColor, TextOutW, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, GGI_MARK_NONEXISTING_GLYPHS, NONANTIALIASED_QUALITY,
        OUT_DEFAULT_PRECIS, TEXTMETRICW, TRANSPARENT,
    },
};
use vrg_core::write::Answer;

/// One pixel, in the font's own units.
const UNIT: i32 = 100;
/// The sheet a glyph is drawn on, and how far in: some reach over their left edge.
const W: i32 = 64;
const H: i32 = 40;
const IN: i32 = 12;

#[derive(Default)]
struct Glyph {
    code: u16,
    wide: i32,
    /// x, y (up from the baseline), width and height, in pixels.
    boxes: Vec<[i32; 4]>,
}

/// What the app also writes and the font does not have. The last line stands on the baseline.
const OURS: [(u16, &str); 6] = [
    (0x2192, ".....#../......#./.#######/......#./.....#../......../........"),
    (0x2605, "....#..../....#..../...###.../#########/.#######./..#####../..#####../.##...##./.#.....#."),
    (0x2665, ".##.##./#######/#######/#######/.#####./..###../...#..."),
    (0x2661, ".##.##./#..#..#/#.....#/#.....#/.#...#./..#.#../...#..."),
    (0x2713, "......#/.....##/#...##./##.##../.###.../..#...."),
    (0x2011, "###/.../.../..."),
];

fn ours(px: i32) -> impl Iterator<Item = Glyph> {
    let k = (px / 11).max(1);
    OURS.iter().map(move |&(code, art)| {
        let rows: Vec<&str> = art.split('/').collect();
        let mut g = Glyph { code, wide: (rows.iter().map(|r| r.len()).max().unwrap_or(0) as i32 + 1) * k, ..Default::default() };
        for (y, row) in rows.iter().enumerate() {
            let up = (rows.len() - 1 - y) as i32;
            g.boxes.extend(row.bytes().enumerate().filter(|(_, c)| *c == b'#').map(|(x, _)| [x as i32 * k, up * k, k, k]));
        }
        g
    })
}

fn wanted() -> impl Iterator<Item = u16> {
    [0x20..=0x7e, 0xa0..=0x24f, 0x2c6..=0x2dd, 0x370..=0x52f, 0x1e00..=0x1eff, 0x2010..=0x2027, 0x2030..=0x203a, 0x20ac..=0x20ac, 0x2116..=0x2122].into_iter().flatten()
}

/// Microsoft Sans Serif as Windows draws it at this size. -> (glyphs, ascent, descent)
fn drawn(px: i32, bold: bool) -> Option<(Vec<Glyph>, i32, i32)> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: W, biHeight: -H, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let sheet = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let font = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, NONANTIALIASED_QUALITY, 0, w!("Microsoft Sans Serif"));
        let (old_sheet, old_font) = (SelectObject(dc, sheet.into()), SelectObject(dc, font.into()));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, windows::Win32::Foundation::COLORREF(0xffffff));
        let mut m = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut m);
        let dots = std::slice::from_raw_parts_mut(bits as *mut u32, (W * H) as usize);
        let mut out = Vec::new();
        for code in wanted() {
            let (text, mut index, mut wide) = ([code, 0], 0u16, 0);
            GetGlyphIndicesW(dc, windows::core::PCWSTR(text.as_ptr()), 1, &mut index, GGI_MARK_NONEXISTING_GLYPHS);
            if index == 0xffff || !GetCharWidth32W(dc, code.into(), code.into(), &mut wide).as_bool() {
                continue;
            }
            dots.fill(0);
            let _ = TextOutW(dc, IN, 4, &text[..1]);
            let _ = GdiFlush();
            let mut g = Glyph { code, wide, boxes: Vec::new() };
            if bold {
                // as Windows made it then: the same letter once more, a pixel to the right
                for row in dots.chunks_mut(W as usize) {
                    for x in (1..row.len()).rev() {
                        row[x] |= row[x - 1];
                    }
                }
                g.wide += 1;
            }
            // lying runs, each joined to the same one above it
            for y in 0..H {
                let row = &dots[(y * W) as usize..((y + 1) * W) as usize];
                let mut x = 0;
                while x < W {
                    let from = x;
                    while x < W && row[x as usize] & 0xffffff != 0 {
                        x += 1;
                    }
                    if x == from {
                        x += 1;
                        continue;
                    }
                    let up = 4 + m.tmAscent - 1 - y;
                    match g.boxes.iter_mut().find(|b| b[0] == from - IN && b[2] == x - from && b[1] == up + 1) {
                        Some(b) => *b = [b[0], up, b[2], b[3] + 1],
                        None => g.boxes.push([from - IN, up, x - from, 1]),
                    }
                }
            }
            out.push(g);
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_sheet);
        let _ = (DeleteObject(font.into()), DeleteObject(sheet.into()), DeleteDC(dc));
        (!out.is_empty()).then_some((out, m.tmAscent, m.tmDescent))
    }
}

#[derive(Default)]
struct Bytes(Vec<u8>);
impl Bytes {
    fn u16(&mut self, l: &[i32]) -> &mut Self {
        self.0.extend(l.iter().flat_map(|n| (*n as u16).to_be_bytes()));
        self
    }
    fn u32(&mut self, l: &[u32]) -> &mut Self {
        self.0.extend(l.iter().flat_map(|n| n.to_be_bytes()));
        self
    }
}

/// A TrueType file of them.
fn file(mut glyphs: Vec<Glyph>, px: i32, up: i32, down: i32, bold: bool) -> Vec<u8> {
    glyphs.extend(ours(px));
    glyphs.sort_by_key(|g| g.code);
    glyphs.dedup_by_key(|g| g.code);
    // number 0 is the one for what is missing
    glyphs.insert(0, Glyph { code: 0, wide: px / 2 + 1, boxes: vec![[0, 0, px / 2, px * 7 / 10]] });
    let n = glyphs.len() as i32;

    let (mut glyf, mut loca, mut hmtx) = (Bytes::default(), Bytes::default(), Bytes::default());
    let (mut most, mut widest) = (0, 0);
    let mut all = [0, -down, 0, up];
    for g in &glyphs {
        loca.u32(&[glyf.0.len() as u32]);
        let left = g.boxes.iter().map(|b| b[0]).min().unwrap_or(0);
        hmtx.u16(&[g.wide * UNIT, left * UNIT]);
        widest = widest.max(g.wide);
        most = most.max(g.boxes.len() as i32);
        if g.boxes.is_empty() {
            continue;
        }
        let edge = [left, g.boxes.iter().map(|b| b[1]).min().unwrap_or(0), g.boxes.iter().map(|b| b[0] + b[2]).max().unwrap_or(0), g.boxes.iter().map(|b| b[1] + b[3]).max().unwrap_or(0)];
        all = [all[0].min(edge[0]), all[1].min(edge[1]), all[2].max(edge[2]), all[3].max(edge[3])];
        glyf.u16(&[g.boxes.len() as i32]).u16(&edge.map(|v| v * UNIT));
        glyf.u16(&(0..g.boxes.len() as i32).map(|i| i * 4 + 3).collect::<Vec<_>>()).u16(&[0]);
        glyf.0.extend(std::iter::repeat_n(1u8, g.boxes.len() * 4));
        let corners: Vec<[i32; 2]> = g.boxes.iter().flat_map(|&[x, y, w, h]| [[x, y], [x, y + h], [x + w, y + h], [x + w, y]]).collect();
        for axis in 0..2 {
            let mut was = 0;
            for c in &corners {
                glyf.u16(&[(c[axis] - was) * UNIT]);
                was = c[axis];
            }
        }
        while glyf.0.len() % 4 != 0 {
            glyf.0.push(0);
        }
    }
    loca.u32(&[glyf.0.len() as u32]);

    // characters that follow each other have numbers that follow each other
    let mut runs: Vec<[i32; 3]> = Vec::new();
    for (i, g) in glyphs.iter().enumerate().skip(1) {
        match runs.last_mut() {
            Some(r) if r[1] + 1 == i32::from(g.code) => r[1] += 1,
            _ => runs.push([g.code.into(), g.code.into(), i as i32]),
        }
    }
    runs.push([0xffff, 0xffff, 0]);
    let count = runs.len() as i32;
    let step = 31 - count.leading_zeros() as i32;
    let search = 2 << step;
    let mut cmap = Bytes::default();
    cmap.u16(&[0, 1, 3, 1]).u32(&[12]).u16(&[4, 16 + count * 8, 0, count * 2, search, step, count * 2 - search]);
    cmap.u16(&runs.iter().map(|r| r[1]).collect::<Vec<_>>()).u16(&[0]);
    cmap.u16(&runs.iter().map(|r| r[0]).collect::<Vec<_>>());
    cmap.u16(&runs.iter().map(|r| if r[2] == 0 { 1 } else { r[2] - r[0] }).collect::<Vec<_>>());
    cmap.u16(&vec![0; runs.len()]);

    let em = px * UNIT;
    let [x0, y0, x1, y1] = all.map(|v| v * UNIT);
    let weight = if bold { 700 } else { 400 };
    let mut head = Bytes::default();
    head.u32(&[0x10000, 0x10000, 0, 0x5f0f_3cf5]).u16(&[3, em]).u32(&[0, 0, 0, 0]).u16(&[x0, y0, x1, y1, i32::from(bold), 8, 2, 1, 0]);
    let mut hhea = Bytes::default();
    hhea.u32(&[0x10000]).u16(&[up * UNIT, -down * UNIT, 0, widest * UNIT, x0, 0, x1, 1, 0, 0, 0, 0, 0, 0, 0, n]);
    let mut maxp = Bytes::default();
    maxp.u32(&[0x10000]).u16(&[n, most * 4, most, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut os2 = Bytes::default();
    os2.u16(&[3, em / 2, weight, 5, 0, em / 2, em / 2, 0, 0, em / 2, em / 2, 0, 0, UNIT, 3 * UNIT, 0]).u16(&[0; 5]).u32(&[1, 0, 0, 0]).u16(&[0x2020, 0x2020]);
    os2.u16(&[if bold { 0x20 } else { 0x40 }, 0x20, 0xffff, up * UNIT, -down * UNIT, 0, up * UNIT, down * UNIT]).u32(&[1, 0]).u16(&[6 * UNIT, 8 * UNIT, 0, 0x20, 0]);
    let mut post = Bytes::default();
    post.u32(&[0x30000, 0]).u16(&[-UNIT, UNIT]).u32(&[0; 5]);
    let (mut names, mut text) = (Bytes::default(), Vec::new());
    names.u16(&[0, 4, 6 + 4 * 12]);
    for (id, name) in [(1, "VRG95"), (2, if bold { "Bold" } else { "Regular" }), (4, "VRG95"), (6, "VRG95")] {
        let l: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
        names.u16(&[3, 1, 0x409, id, l.len() as i32, text.len() as i32]);
        text.extend(l);
    }
    names.0.extend(text);

    // As a font of coloured pictures, each one layer in the colour of the text. The web view smears plain
    // letters sideways for the sake of LCD stripes, whatever it is told; these it draws as they are.
    const TEXT: i32 = 0xffff;
    let mut colr = Bytes::default();
    colr.u16(&[0, n]).u32(&[14, 14 + 6 * n as u32]).u16(&[n]);
    for i in 0..n {
        colr.u16(&[i, i, 1]);
    }
    for i in 0..n {
        colr.u16(&[i, TEXT]);
    }
    let mut cpal = Bytes::default();
    cpal.u16(&[0, 1, 1, 1]).u32(&[14]).u16(&[0]).u32(&[0x0000_00ff]);

    let tables = [(b"COLR", colr), (b"CPAL", cpal), (b"OS/2", os2), (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp), (b"name", names), (b"post", post)];
    let mut out = Bytes::default();
    out.u32(&[0x10000]).u16(&[12, 128, 3, 64]);
    let mut at = 12 + 16 * tables.len() as u32;
    for (tag, t) in &tables {
        let sum = t.0.chunks(4).fold(0u32, |a, c| a.wrapping_add(c.iter().enumerate().fold(0, |v, (i, b)| v | u32::from(*b) << (24 - 8 * i))));
        out.0.extend(*tag);
        out.u32(&[sum, at, t.0.len() as u32]);
        at += (t.0.len() as u32).next_multiple_of(4);
    }
    for (_, t) in tables {
        out.0.extend(t.0);
        while out.0.len() % 4 != 0 {
            out.0.push(0);
        }
    }
    out.0
}

#[tauri::command(async)]
pub fn pixel_font(px: i32, bold: bool) -> Answer<Response> {
    let px = px.clamp(8, 24);
    let (glyphs, up, down) = drawn(px, bold).ok_or("Windows did not draw the font.")?;
    Ok(Response::new(file(glyphs, px, up, down, bold)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_is_whole() {
        let (glyphs, up, down) = drawn(11, false).unwrap();
        assert_eq!((up, down), (11, 2), "8 points in 1995");
        let h = glyphs.iter().find(|g| g.code == u16::from(b'H')).unwrap();
        assert_eq!((h.wide, h.boxes.len()), (8, 5), "two stems, cut by a bar: {:?}", h.boxes);
        assert!(["ő", "Ű", "Ж", "Ω"].iter().all(|c| glyphs.iter().any(|g| g.code == c.encode_utf16().next().unwrap())));
        let bold = drawn(11, true).unwrap().0;
        let width = |l: &[Glyph]| l.iter().map(|g| g.boxes.iter().map(|b| b[2] * b[3]).sum::<i32>()).sum::<i32>();
        assert!(width(&bold) > width(&glyphs) * 5 / 4);
        let f = file(glyphs, 11, up, down, false);
        assert_eq!((f.len() % 4, &f[..4]), (0, &[0, 1, 0, 0][..]));
    }
}
