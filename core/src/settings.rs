//! config.json: the settings the Python app keeps. Read whole, changed one value at a time, and
//! whatever else is in the file stays as it is.

use crate::{backup, index, write::{now, Answer}};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

const FILE: &str = "config.json";
/// How many days of copies stay.
const KEEP: usize = 14;
pub const ACCENTS: [&str; 5] = ["vrblue", "green", "mint", "orchid", "amber"];
pub const PALETTES: [&str; 2] = ["midnight", "ember"];
pub const SKINS: [&str; 3] = ["modern", "cyber", "win95"];

/// Only what this app uses so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub self_names: Vec<String>,
    pub accent: String,
    pub palette: String,
    pub thumb_px: u32,
    pub sort_desc: bool,
    /// Copying one photo: at most this many pixels a side; 0 leaves it as it is.
    pub copy_px: u32,
    pub jpeg_quality: u8,
    /// One of SKINS.
    pub skin: String,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub phone_enabled: bool,
    pub phone_port: u16,
    /// Who holds it gets in; it stays out of whatever is printed.
    #[serde(skip)]
    pub phone_token: String,
    /// The phone may change things, not only look.
    pub phone_edit: bool,
    pub api_enabled: bool,
    pub api_port: u16,
    #[serde(skip)]
    pub api_token: String,
    pub slideshow_secs: u32,
    /// Discord's address for one channel. Whoever has it can post there: it stays out of whatever is printed.
    #[serde(skip)]
    pub webhook: String,
    /// Photos go out with the world, the date and the names under them.
    pub share_captioned: bool,
    /// Where the picture for the frame in the world goes, and what to run after it.
    pub frame_dir: String,
    #[serde(skip)]
    pub frame_cmd: String,
    pub frame_captioned: bool,
    pub frame_px: u32,
    /// Where photos are copied to when asked, and whether each copy is read back.
    pub backup_dir: String,
    pub backup_check: bool,
    pub adb: String,
    /// The first question was answered: photos and logs may be read.
    pub onboarded: bool,
    pub check_updates: bool,
}

/// An accent's two colours.
pub fn accent(name: &str) -> [&'static str; 2] {
    match name {
        "green" => ["#34d97a", "#8ae05e"],
        "mint" => ["#3be0a0", "#2ac0e0"],
        "orchid" => ["#c064ff", "#ff6b9e"],
        "amber" => ["#ffb04a", "#ff7a59"],
        _ => ["#3d8bff", "#5ad4ff"],
    }
}

/// Where VRChat puts its photos: OneDrive may have moved the pictures of this person elsewhere.
pub fn usual_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    let cloud = std::env::var_os("OneDrive").map(|d| PathBuf::from(d).join("Pictures"));
    let all: Vec<PathBuf> = [pictures(), Some(home.join("Pictures")), cloud].into_iter().flatten().map(|p| p.join("VRChat")).collect();
    all.iter().find(|p| p.is_dir()).unwrap_or(&all[0]).clone()
}

/// What Windows calls Pictures.
fn pictures() -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(id: *const [u8; 16], how: u32, who: isize, out: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(what: *mut u16);
    }
    // {33E28130-4E1E-4676-835A-98395C3BC3BB}
    const PICTURES: [u8; 16] = [0x30, 0x81, 0xe2, 0x33, 0x1e, 0x4e, 0x76, 0x46, 0x83, 0x5a, 0x98, 0x39, 0x5c, 0x3b, 0xc3, 0xbb];
    let mut at = std::ptr::null_mut();
    unsafe {
        let ok = SHGetKnownFolderPath(&PICTURES, 0, 0, &mut at) == 0 && !at.is_null();
        let path = ok.then(|| OsString::from_wide(std::slice::from_raw_parts(at, (0..).take_while(|i| *at.add(*i) != 0).count())));
        CoTaskMemFree(at);
        path.map(PathBuf::from)
    }
}

/// One change at a time: each reads the file, changes a value and writes it back.
static CHANGING: Mutex<()> = Mutex::new(());

fn read(dir: &Path) -> Answer<Map<String, Value>> {
    match fs::read(dir.join(FILE)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "config.json is damaged, so nothing was changed.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(format!("The settings cannot be read: {e}")),
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let v = Value::Object(read(dir).unwrap_or_default());
        let list = |k: &str| -> Vec<String> {
            let items = v[k].as_array().map(Vec::as_slice).unwrap_or_default();
            items.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_owned).collect()
        };
        let is = |k: &str| v[k].as_bool().unwrap_or(false);
        let key = |k: &str| v[k].as_str().unwrap_or("").trim().to_owned();
        let port = |k: &str, or: u16| v[k].as_u64().and_then(|n| u16::try_from(n).ok()).filter(|n| *n >= 1024).unwrap_or(or);
        let mut folders: Vec<PathBuf> = list("folders").into_iter().map(PathBuf::from).collect();
        if folders.is_empty() {
            folders.extend(Some(usual_folder()).filter(|p| p.is_dir()));
        }
        Settings {
            folders,
            self_names: list("self_names"),
            accent: v["accent"].as_str().unwrap_or("vrblue").to_owned(),
            palette: v["palette"].as_str().unwrap_or("midnight").to_owned(),
            thumb_px: v["thumb_px"].as_u64().unwrap_or(176).clamp(100, 480) as u32,
            sort_desc: v["sort_desc"].as_bool().unwrap_or(true),
            copy_px: if v["copy_mode"] == "original" { 0 } else { v["copy_max_px"].as_u64().unwrap_or(2560).clamp(64, 16384) as u32 },
            jpeg_quality: v["jpeg_quality"].as_u64().unwrap_or(92).clamp(60, 100) as u8,
            skin: v["skin"].as_str().filter(|s| SKINS.contains(s)).unwrap_or("modern").to_owned(),
            close_to_tray: v["close_to_tray"].as_bool().unwrap_or(true),
            start_minimized: is("start_minimized"),
            phone_enabled: is("phone_enabled"),
            phone_port: port("phone_port", 8772),
            phone_token: key("phone_token"),
            phone_edit: is("phone_allow_changes"),
            api_enabled: is("api_enabled"),
            api_port: port("api_port", 8771),
            api_token: key("api_token"),
            slideshow_secs: v["slideshow_secs"].as_u64().unwrap_or(5).clamp(2, 60) as u32,
            webhook: key("webhook_url"),
            share_captioned: is("share_captioned"),
            frame_dir: key("frame_dir"),
            frame_cmd: key("frame_publish_cmd"),
            frame_captioned: is("frame_captioned"),
            frame_px: v["frame_max_px"].as_u64().unwrap_or(2048).clamp(256, 8192) as u32,
            backup_dir: key("backup_dir"),
            backup_check: is("backup_verify_hash"),
            adb: key("adb_path"),
            onboarded: is("onboarded"),
            check_updates: v["check_updates"].as_bool().unwrap_or(true),
        }
    }

    /// One value. The file as it was before the first change of a day stays in backups/.
    pub fn change(dir: &Path, key: &str, value: &Value) -> Answer<()> {
        if index::other_app(dir) {
            return Err("Close the old VR Gallery first: it would write its own settings over this.".into());
        }
        let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let value = allowed(&Self::load(dir), key, value)?;
        let mut all = read(dir)?;
        if all.get(key) == Some(&value) {
            return Ok(());
        }
        keep_a_copy(dir)?;
        all.insert(key.to_owned(), value);
        let part = dir.join(format!("{FILE}.part"));
        fs::write(&part, serde_json::to_vec_pretty(&all).unwrap_or_default())
            .and_then(|()| crate::named(&part, dir.join(FILE)))
            .inspect_err(|_| drop(fs::remove_file(&part)))
            .map_err(|e| format!("The settings could not be written: {e}"))
    }
}

/// The value as it goes into the file, or why it does not.
fn allowed(now: &Settings, key: &str, value: &Value) -> Answer<Value> {
    let no = || Err(format!("{value} is not a setting for {key}."));
    let one_of = |l: &[&str]| if value.as_str().is_some_and(|v| l.contains(&v)) { Ok(value.clone()) } else { no() };
    let texts = || -> Option<Vec<String>> {
        let l: Option<Vec<&str>> = value.as_array()?.iter().map(Value::as_str).collect();
        let mut out: Vec<String> = Vec::new();
        for s in l?.into_iter().map(str::trim).filter(|s| !s.is_empty()) {
            if !out.iter().any(|o| o.to_lowercase() == s.to_lowercase()) {
                out.push(s.to_owned());
            }
        }
        Some(out)
    };
    match key {
        "accent" => one_of(&ACCENTS),
        "palette" => one_of(&PALETTES),
        "skin" => one_of(&SKINS),
        "phone_enabled" | "phone_allow_changes" | "api_enabled" | "close_to_tray" | "start_minimized" | "share_captioned" | "frame_captioned" | "backup_verify_hash" | "onboarded" | "check_updates" if value.is_boolean() => Ok(value.clone()),
        "phone_port" | "api_port" => match value.as_u64() {
            Some(1024..=65535) => Ok(value.clone()),
            _ => Err("A port is a number from 1024 to 65535.".into()),
        },
        "phone_token" | "api_token" => match value.as_str() {
            Some(t) if t.len() >= 16 && t.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)) => Ok(value.clone()),
            _ => Err("That is not a key.".into()),
        },
        "slideshow_secs" => match value.as_u64() {
            Some(2..=60) => Ok(value.clone()),
            _ => no(),
        },
        "webhook_url" => match value.as_str().map(str::trim) {
            Some("") => Ok(json!("")),
            Some(u) if u.starts_with("https://") && u.len() <= 400 && u.bytes().all(|c| c.is_ascii_graphic()) => Ok(json!(u)),
            _ => Err("A webhook address starts with https:// and has no spaces in it.".into()),
        },
        "frame_dir" => match value.as_str().map(str::trim) {
            Some("") => Ok(json!("")),
            Some(d) if Path::new(d).is_absolute() => Ok(json!(d)),
            _ => Err("That is not a folder.".into()),
        },
        "backup_dir" => match value.as_str().map(str::trim) {
            Some("") => Ok(json!("")),
            Some(d) if Path::new(d).is_absolute() => backup::problem(Path::new(d), &now.folders).map_or_else(|| Ok(json!(d)), Err),
            _ => Err("That is not a folder.".into()),
        },
        // it is started: nothing else than what it is called
        "adb_path" => match value.as_str().map(|p| Path::new(p.trim())) {
            Some(p) if p.is_absolute() && p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("adb.exe")) => Ok(json!(p)),
            _ => Err("There is no adb.exe in that folder.".into()),
        },
        "frame_publish_cmd" => match value.as_str().map(str::trim) {
            Some(c) if c.len() <= 2000 && !c.contains(['\n', '\r', '\0']) => Ok(json!(c)),
            _ => no(),
        },
        "copy_mode" => one_of(&["jpeg", "original"]),
        "jpeg_quality" => match value.as_u64() {
            Some(60..=100) => Ok(value.clone()),
            _ => no(),
        },
        "self_names" => texts().map_or_else(no, |l| Ok(json!(l))),
        "folders" => {
            let Some(l) = texts().filter(|l| !l.is_empty()) else { return Err("At least one folder has to stay.".into()) };
            for f in &l {
                let p = Path::new(f);
                // one that is already there may be on a drive that is not
                if !now.folders.iter().any(|o| o == p) && !(p.is_absolute() && p.is_dir()) {
                    return Err(format!("{f} is not a folder."));
                }
            }
            Ok(json!(l))
        }
        _ => no(),
    }
}

fn keep_a_copy(dir: &Path) -> Answer<()> {
    let from = dir.join(FILE);
    let to = dir.join("backups");
    let file = to.join(format!("config-{}.json", &now()[..10]));
    if !from.is_file() || file.is_file() {
        return Ok(());
    }
    fs::create_dir_all(&to)
        .and_then(|()| fs::copy(&from, &file))
        .map_err(|e| format!("The settings could not be backed up, so nothing was changed: {e}"))?;
    let ours = |n: &str| n.strip_prefix("config-").and_then(|n| n.strip_suffix(".json")).is_some_and(|d| d.len() == 10 && d.starts_with("20"));
    let mut l: Vec<String> = fs::read_dir(&to).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| ours(n)).collect();
    l.sort();
    for old in l.iter().rev().skip(KEEP) {
        let _ = fs::remove_file(to.join(old));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_value_changes_and_the_rest_stays() {
        let dir = std::env::temp_dir().join(format!("vrg-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"accent": "vrblue", "webhook_url": "secret", "window": [1, 2, 3, 4, false], "folders": ["Q:\\gone"]}"#;
        fs::write(dir.join(FILE), old).unwrap();
        Settings::change(&dir, "accent", &json!("mint")).unwrap();
        let v = read(&dir).unwrap();
        assert_eq!((&v["accent"], &v["webhook_url"], &v["window"]), (&json!("mint"), &json!("secret"), &json!([1, 2, 3, 4, false])));
        assert_eq!(fs::read_to_string(dir.join("backups").join(format!("config-{}.json", &now()[..10]))).unwrap(), old);

        let here = dir.to_string_lossy().into_owned();
        Settings::change(&dir, "folders", &json!(["Q:\\gone", here, here.to_uppercase()])).unwrap();
        assert_eq!(Settings::load(&dir).folders, [PathBuf::from("Q:\\gone"), dir.clone()]);
        for (k, bad) in [("folders", json!(["Q:\\other"])), ("folders", json!([])), ("accent", json!("#fff")), ("skin", json!("win98")), ("jpeg_quality", json!(20)), ("webhook_url", json!("x")), ("webhook_url", json!("https://a b")), ("frame_dir", json!("here")), ("backup_dir", json!("here")), ("backup_dir", json!(here)), ("backup_dir", json!("Q:\\none")), ("adb_path", json!("C:\\Windows\\System32\\cmd.exe")), ("slideshow_secs", json!(1)),
            ("phone_enabled", json!(1)), ("onboarded", json!("yes")), ("phone_port", json!(80)), ("phone_token", json!("short")), ("api_token", json!("0123456789abcdef&x=1"))] {
            assert!(Settings::change(&dir, k, &bad).is_err(), "{k} {bad}");
        }
        let s = Settings::load(&dir);
        assert!(!s.onboarded && s.check_updates);
        assert!(pictures().unwrap().is_dir() && usual_folder().ends_with("VRChat"));
        fs::write(dir.join(FILE), "{ broken").unwrap();
        assert!(Settings::change(&dir, "accent", &json!("green")).is_err());
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{ broken", "a damaged file is left for a person to look at");
        fs::remove_dir_all(dir).unwrap();
    }
}
