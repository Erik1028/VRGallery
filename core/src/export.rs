//! What goes along with a photo when it leaves the library: how its date reads, what a copy is
//! called, and the .xmp file photo programs read. export.py, without the drawing.

use chrono::{Datelike, NaiveDateTime, Timelike};
use std::{fs, path::{Path, PathBuf}};

const NAME: &str = "VR Gallery";

fn moment(iso: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(iso.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()
}

/// "Friday, August 21, 2026 · 21:05"
pub fn long_date(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    moment(iso).map_or_else(String::new, |t| {
        format!("{}, {} {}, {} · {:02}:{:02}", DAYS[t.weekday().num_days_from_monday() as usize], MONTHS[t.month0() as usize], t.day(), t.year(), t.hour(), t.minute())
    })
}

/// "2026-08-21 21:05"
pub fn short_date(iso: &str) -> String {
    moment(iso).map_or_else(String::new, |t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// "The Great Pug 2026-08-21_21-05-00 card.jpg"
pub fn file_name(world: &str, taken: &str, what: &str) -> String {
    let clean: String = world.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.trim_matches([' ', '.']).chars().take(60).collect();
    let stamp: String = taken.replace(':', "-").replace('T', "_").chars().take(19).collect();
    format!("{} {} {what}.jpg", if clean.is_empty() { "VRChat" } else { clean.trim_end() }, if stamp.is_empty() { "photo" } else { &stamp })
}

fn xml(s: &str) -> String {
    // characters XML does not have at all would make the whole file unreadable
    let s: String = s.chars().filter(|c| !c.is_control() || "\t\n\r".contains(*c)).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Taken where not everybody could come in.
pub fn private(instance: &str) -> bool {
    ["friends+", "friends", "invite+", "invite", "group-members"].contains(&instance)
}

pub fn sidecar(photo: &Path) -> PathBuf {
    photo.with_extension("xmp")
}

/// Somebody else's work: another program's crops and exposure live in a file of the same name.
pub fn foreign(file: &Path) -> bool {
    let Ok(b) = fs::read(file) else { return file.exists() };
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).into_owned();
    ![NAME, "VRGallery", "VRChronicle", "Aperture"].iter().any(|n| head.contains(&format!("x:xmptk=\"{n}")))
}

pub struct Facts<'a> {
    pub world: &'a str,
    pub taken: &'a str,
    pub people: &'a [&'a str],
    pub avatar: &'a str,
    pub instance: &'a str,
}

fn xmp(f: &Facts) -> String {
    let words: String = f.people.iter().chain([&f.world, &f.avatar]).filter(|s| !s.is_empty()).map(|s| format!("<rdf:li>{}</rdf:li>", xml(s))).collect();
    let mut bits = vec![f.world.to_owned(), long_date(f.taken)];
    if !f.people.is_empty() {
        bits.push(format!("with {}", f.people.join(", ")));
    }
    if !f.instance.is_empty() {
        bits.push(format!("{} instance", f.instance));
    }
    bits.retain(|b| !b.is_empty());
    format!(
        r#"<?xpacket begin="{bom}" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="{NAME} {version}">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/">
   <xmp:CreateDate>{when}</xmp:CreateDate>
   <photoshop:Headline>{world}</photoshop:Headline>
   <dc:description><rdf:Alt><rdf:li xml:lang="x-default">{about}</rdf:li></rdf:Alt></dc:description>
   <dc:subject><rdf:Bag>{words}</rdf:Bag></dc:subject>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"#,
        bom = '\u{feff}',
        version = env!("CARGO_PKG_VERSION"),
        when = xml(f.taken.get(..19).unwrap_or(f.taken)),
        world = xml(f.world),
        about = xml(&bits.join(" · ")),
    )
}

/// photo.xmp beside the photo, which itself is never touched. Another program's file is copied aside first.
pub fn write_sidecar(photo: &Path, f: &Facts) -> std::io::Result<()> {
    let to = sidecar(photo);
    if foreign(&to) {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        fs::copy(&to, format!("{}.bak-{stamp}", to.display()))?;
    }
    let part = photo.with_extension("xmp.part");
    fs::write(&part, xmp(f))?;
    crate::named(&part, &to).inspect_err(|_| drop(fs::remove_file(&part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_names() {
        assert_eq!(long_date("2026-08-21T21:05:09.123"), "Friday, August 21, 2026 · 21:05");
        assert_eq!((long_date("2026"), short_date("2026-08-21T21:05:09")), (String::new(), "2026-08-21 21:05".into()));
        assert_eq!(file_name(" A/B:  \"C\". ", "2026-08-21T21:05:09.123", "card"), "A_B_ _C_ 2026-08-21_21-05-09 card.jpg");
        assert_eq!(file_name("...", "", "sheet"), "VRChat photo sheet.jpg");
    }

    #[test]
    fn a_sidecar_keeps_what_was_there() {
        let dir = std::env::temp_dir().join(format!("vrg-xmp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("a.b.png");
        let f = Facts { world: "Cats & <Dogs>\u{1}", taken: "2026-08-21T21:05:09.123", people: &["Ann"], avatar: "", instance: "friends" };
        let files = || fs::read_dir(&dir).unwrap().count();
        write_sidecar(&photo, &f).unwrap();
        let text = fs::read_to_string(dir.join("a.b.xmp")).unwrap();
        assert!(text.contains("Cats &amp; &lt;Dogs&gt; · Friday, August 21, 2026 · 21:05 · with Ann · friends instance</rdf:li>"), "{text}");
        assert!(!foreign(&dir.join("a.b.xmp")) && !foreign(&dir.join("none.xmp")));
        write_sidecar(&photo, &f).unwrap();
        assert_eq!(files(), 1, "our own is written anew");
        fs::write(dir.join("a.b.xmp"), "<x:xmpmeta x:xmptk=\"Adobe XMP Core\">").unwrap();
        write_sidecar(&photo, &f).unwrap();
        assert_eq!(files(), 2, "Adobe's is copied aside");
        fs::remove_dir_all(dir).unwrap();
    }
}
