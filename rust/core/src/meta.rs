//! What a file says about itself: the time in its name, and the JSON that VRChat or VRCX
//! writes into a screenshot's PNG text chunks. After imaging.py and vrclog.parse_instance.

use serde_json::Value;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

/// "VRChat_2026-08-21_18-52-08.986_3840x2160.png" -> "2026-08-21T18:52:08.986"
pub fn shot_time(name: &str) -> Option<String> {
    let b = name.as_bytes();
    // dddd-dd-dd_dd-dd-dd
    const SHAPE: &[u8] = b"0000-00-00_00-00-00";
    let fits = |w: &[u8]| w.iter().zip(SHAPE).all(|(c, s)| if *s == b'0' { c.is_ascii_digit() } else { c == s });
    let at = b.windows(SHAPE.len()).position(fits)?;
    let num = |from: usize, len: usize| b[at + from..at + from + len].iter().fold(0u32, |n, c| n * 10 + u32::from(c - b'0'));
    let (y, mo, d, h, mi, s) = (num(0, 4), num(5, 2), num(8, 2), num(11, 2), num(14, 2), num(17, 2));
    let mut ms = 0;
    let rest = &b[at + SHAPE.len()..];
    if rest.first() == Some(&b'.') {
        let digits = rest[1..].iter().take(3).take_while(|c| c.is_ascii_digit());
        let mut unit = 100;
        for c in digits {
            ms += u32::from(c - b'0') * unit;
            unit /= 10;
        }
    }
    chrono::NaiveDate::from_ymd_opt(y as i32, mo, d).filter(|_| y > 0)?;
    chrono::NaiveTime::from_hms_opt(h, mi, s)?;
    Some(format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}"))
}

/// A file's own time on this PC's clock, for names that carry none.
pub fn local_time(epoch: f64) -> String {
    let t = chrono::DateTime::from_timestamp_millis((epoch * 1000.0) as i64).unwrap_or_default();
    t.with_timezone(&chrono::Local).format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
}

#[derive(Default, Debug, PartialEq)]
pub struct Meta {
    pub width: u32,
    pub height: u32,
    pub source: &'static str,
    pub world_id: String,
    pub world: String,
    pub instance: String,
    pub region: String,
    pub author: String,
    pub author_id: String,
    pub players: Vec<String>,
    /// The user id of each of `players`; "" when the file has none.
    pub users: Vec<String>,
}

/// Size and embedded story of one picture, from its header alone.
pub fn read(path: &Path) -> Meta {
    let mut out = Meta { source: "none", ..Default::default() };
    match png_header(path) {
        Some((w, h, texts)) => {
            (out.width, out.height) = (w, h);
            for (_, t) in &texts {
                if parse_story(t, &mut out) {
                    break;
                }
            }
        }
        None => (out.width, out.height) = image::image_dimensions(path).unwrap_or_default(),
    }
    out
}

type Texts = Vec<(Vec<u8>, String)>;

/// Width, height and every text chunk (keyword, text) before the pixels; None when it is not a PNG.
/// VRCX sometimes wrote its description twice: the last one counts, as in the Python app.
fn png_header(path: &Path) -> Option<(u32, u32, Texts)> {
    let mut f = BufReader::new(File::open(path).ok()?);
    let mut sig = [0; 8];
    f.read_exact(&mut sig).ok()?;
    if &sig != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut size, mut texts) = ((0, 0), Texts::new());
    let mut head = [0; 8];
    while f.read_exact(&mut head).is_ok() {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = &head[4..8];
        let wanted = matches!(kind, b"IHDR" | b"tEXt" | b"zTXt" | b"iTXt");
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        if !wanted || len > 4 << 20 {
            f.seek(SeekFrom::Current(i64::from(len) + 4)).ok()?;
            continue;
        }
        let mut data = vec![0; len as usize];
        if f.read_exact(&mut data).is_err() || f.seek(SeekFrom::Current(4)).is_err() {
            break; // still being written
        }
        if kind == b"IHDR" && data.len() >= 8 {
            let n = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            size = (n(0), n(4));
        } else if let Some(text) = chunk_text(kind, &data) {
            let key = data.split(|&c| c == 0).next().unwrap_or_default();
            match texts.iter_mut().find(|(k, _)| k == key) {
                Some(old) => old.1 = text,
                None => texts.push((key.to_vec(), text)),
            }
        }
    }
    Some((size.0, size.1, texts))
}

fn chunk_text(kind: &[u8], data: &[u8]) -> Option<String> {
    let cut = |d: &'_ [u8]| -> Option<usize> { d.iter().position(|&c| c == 0) };
    let latin = |d: &[u8]| d.iter().map(|&c| c as char).collect::<String>();
    let rest = &data[cut(data)? + 1..];
    match kind {
        b"tEXt" => Some(latin(rest)),
        b"zTXt" => inflate(rest.get(1..)?).map(|d| latin(&d)),
        _ => {
            // iTXt: compressed?, method, language\0, translated keyword\0, UTF-8 text
            let (packed, rest) = (*rest.first()? != 0, rest.get(2..)?);
            let rest = &rest[cut(rest)? + 1..];
            let rest = &rest[cut(rest)? + 1..];
            let bytes = if packed { inflate(rest)? } else { rest.to_vec() };
            String::from_utf8(bytes).ok()
        }
    }
}

fn inflate(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(d).take(4 << 20).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The shape both writers use; true when this text was it and told something.
fn parse_story(text: &str, out: &mut Meta) -> bool {
    let Some(i) = text.find('{') else { return false };
    let Ok(v) = serde_json::from_str::<Value>(text[i..].trim()) else { return false };
    let app = v["application"].as_str().unwrap_or_default().to_lowercase();
    if !v.is_object() || (!["vrchat", "vrcx", "screenshotmanager"].contains(&app.as_str()) && v.get("world").is_none()) {
        return false;
    }
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let (world, author) = (&v["world"], &v["author"]);
    out.world_id = s(&world["id"]);
    out.world = s(&world["name"]);
    let inst = s(&world["instanceId"]);
    (out.instance, out.region) = instance(inst.split_once(':').map_or(inst.as_str(), |x| x.1));
    out.author = s(&author["displayName"]);
    out.author_id = s(&author["id"]);
    let people = v["players"].as_array().map(Vec::as_slice).unwrap_or_default().iter();
    (out.players, out.users) = people.map(|p| (s(&p["displayName"]), s(&p["id"]))).filter(|p| !p.0.is_empty()).unzip();
    out.source = if app == "vrchat" { "vrchat" } else { "vrcx" };
    !(out.world_id.is_empty() && out.world.is_empty() && out.players.is_empty() && out.author.is_empty() && out.instance.is_empty())
}

/// "51899~hidden(usr_y)~region(eu)" -> ("friends+", "eu")
pub fn instance(d: &str) -> (String, String) {
    if d.is_empty() {
        return Default::default();
    }
    let inside = |tag: &str, ok: fn(&u8) -> bool| -> Option<&str> {
        let rest = &d[d.find(tag)? + tag.len()..];
        let end = rest.bytes().position(|c| !ok(&c))?;
        (end > 0 && rest.as_bytes()[end] == b')').then(|| &rest[..end])
    };
    let region = inside("~region(", u8::is_ascii_lowercase).unwrap_or_default().to_owned();
    let kind = if d.contains("~group(") {
        match inside("~groupAccessType(", u8::is_ascii_alphabetic).unwrap_or_default().to_lowercase().as_str() {
            "public" => "group",
            "plus" => "group+",
            _ => "group-members",
        }
    } else if d.contains("~private(") {
        if d.contains("~canRequestInvite") { "invite+" } else { "invite" }
    } else if d.contains("~hidden(") {
        "friends+"
    } else if d.contains("~friends(") {
        "friends"
    } else {
        "public"
    };
    (kind.to_owned(), region)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        let t = |s| shot_time(s).unwrap_or_default();
        assert_eq!(t("VRChat_2026-08-21_18-52-08.986_3840x2160.png"), "2026-08-21T18:52:08.986");
        assert_eq!(t("VRChat_1920x1080_2021-01-01_12-00-00.5.png"), "2021-01-01T12:00:00.500");
        assert_eq!(t("2024-02-29_23-59-59.mp4"), "2024-02-29T23:59:59.000");
        assert_eq!(t("VRChat_2026-02-30_18-52-08.png"), "");
        assert_eq!(t("VRChat_2026-02-20_24-00-00.png"), "");
        assert_eq!(t("holiday.png"), "");
        assert_eq!(local_time(0.0).len(), "1970-01-01T01:00:00.000".len());
    }

    #[test]
    fn instances() {
        let i = |s| {
            let (a, b) = instance(s);
            format!("{a} {b}")
        };
        assert_eq!(i("51899~hidden(usr_y)~region(eu)"), "friends+ eu");
        assert_eq!(i("1~private(usr_y)~canRequestInvite~region(jp)"), "invite+ jp");
        assert_eq!(i("1~private(usr_y)"), "invite ");
        assert_eq!(i("1~group(grp_1)~groupAccessType(plus)~region(us)"), "group+ us");
        assert_eq!(i("1~group(grp_1)~groupAccessType(members)"), "group-members ");
        assert_eq!(i("12345"), "public ");
        assert_eq!(i(""), " ");
    }

    #[test]
    fn a_screenshot_tells_its_story() {
        let story = r#"{"application":"VRChat","version":1,"author":{"id":"usr_a","displayName":"Árvíz"},
            "world":{"id":"wrld_1","name":"The Black Cat","instanceId":"wrld_1:5~friends(usr_a)~region(eu)"},
            "players":[{"id":"usr_b","displayName":"Sable"},{"id":"usr_c"}]}"#;
        let itxt = |s: &str| [b"Description\0\0\0\0\0", s.as_bytes()].concat();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, data) in [
            (b"IHDR", [&3840u32.to_be_bytes()[..], &2160u32.to_be_bytes()[..], &[8, 2, 0, 0, 0]].concat()),
            (b"gAMA", vec![0; 4]),
            (b"iTXt", itxt(r#"{"application":"VRCX","world":{"name":"An earlier try"}}"#)),
            (b"iTXt", itxt(story)),
            (b"IDAT", vec![0; 9]),
        ] {
            png.extend((data.len() as u32).to_be_bytes());
            png.extend(kind);
            png.extend(data);
            png.extend([0; 4]);
        }
        let file = std::env::temp_dir().join(format!("vrg-meta-{}.png", std::process::id()));
        std::fs::write(&file, &png).unwrap();
        let m = read(&file);
        assert_eq!((m.width, m.height, m.source), (3840, 2160, "vrchat"));
        assert_eq!((m.world.as_str(), m.instance.as_str(), m.region.as_str()), ("The Black Cat", "friends", "eu"));
        assert_eq!((m.author.as_str(), m.players), ("Árvíz", vec!["Sable".to_owned()]));

        // cut anywhere, as when VRChat is still writing it: no panic
        for n in (0..png.len()).step_by(7) {
            std::fs::write(&file, &png[..n]).unwrap();
            read(&file);
        }
        let _ = std::fs::remove_file(file);
    }
}
