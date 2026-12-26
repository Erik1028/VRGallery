//! Photos for other people and other places: Discord, copies with a caption, contact sheets, the
//! desktop, the frame in the world, and notes for photo programs.

use crate::{draw, me, shell, web, Gallery};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tauri::State;
use vrg_core::{export, library, settings, thumbs, write::Answer, Library, Pages, Photo, Settings};

/// A webhook takes 10 MB; this leaves room for whatever else counts.
const MOST: usize = 8 << 20;

fn picture(lib: &Library, id: i64) -> Answer<&Photo> {
    let p = lib.photo(id).filter(|p| !p.missing).ok_or("The photo is not there any more.")?;
    if p.video { Err("That one is a recording, not a photo.".into()) } else { Ok(p) }
}

/// Who else was there.
fn others<'a>(g: &Gallery, lib: &'a Library, p: &Photo) -> Vec<&'a str> {
    let me = me(g, lib);
    let mut l: Vec<&str> = p.players.iter().map(|&n| lib.names[n as usize].as_str()).filter(|n| !me.iter().any(|m| m == n)).collect();
    l.sort_unstable();
    l
}

fn set(g: &Gallery) -> Settings {
    g.settings.read().unwrap().clone()
}

fn whole(to: &Path, bytes: &[u8]) -> Answer<()> {
    let part = to.with_extension("part");
    fs::write(&part, bytes).and_then(|()| vrg_core::named(&part, to)).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("It could not be written: {e}")
    })
}

/// Into the library's exports folder, beside whatever is there already. -> the name it got
fn keep(g: &Gallery, name: &str, img: &image::RgbImage) -> Answer<String> {
    let dir = g.dir.join("exports");
    fs::create_dir_all(&dir).map_err(|e| format!("The exports folder could not be made: {e}"))?;
    let stem = name.trim_end_matches(".jpg");
    let name = (1..).map(|n| if n == 1 { name.to_owned() } else { format!("{stem} ({n}).jpg") }).find(|n| !dir.join(n).exists()).unwrap_or_default();
    whole(&dir.join(&name), &thumbs::jpg(img, 92)?)?;
    Ok(name)
}

/// Shows something from the exports folder in Explorer.
#[tauri::command]
pub fn show_export(g: State<Gallery>, name: String) {
    if let Some(name) = Path::new(&name).file_name() {
        shell::reveal(&g.dir.join("exports").join(name).to_string_lossy());
    }
}

#[tauri::command(async)]
pub fn card(g: State<Gallery>, id: i64) -> Answer<String> {
    let lib = g.lib();
    let p = picture(&lib, id)?;
    let img = draw::card(p, &others(&g, &lib, p), settings::accent(&set(&g).accent), 2560)?;
    keep(&g, &export::file_name(&p.world, &p.taken, "card"), &img)
}

/// Up to 24 photos on one page, taken evenly from all of them. -> its name, and how many are on it
#[tauri::command(async)]
pub fn sheet(g: State<Gallery>, ids: Vec<i64>, title: String, sub: String) -> Answer<(String, usize)> {
    let lib = g.lib();
    let mut l: Vec<&Photo> = ids.iter().filter_map(|&i| picture(&lib, i).ok()).collect();
    l.sort_by(|a, b| a.taken.cmp(&b.taken));
    if l.len() > 24 {
        l = (0..24).map(|i| l[i * (l.len() - 1) / 23]).collect();
    }
    let first = l.first().ok_or("A contact sheet needs photos.")?;
    let sub = if sub.is_empty() { export::long_date(&first.taken) } else { sub };
    let title = if title.is_empty() { "VRChat" } else { &title };
    let img = draw::sheet(&g.thumbs, &l, title, &sub, settings::accent(&set(&g).accent))?;
    Ok((keep(&g, &export::file_name(title, &first.taken, "sheet"), &img)?, l.len()))
}

#[tauri::command(async)]
pub fn poster(g: State<Gallery>, year: String) -> Answer<String> {
    let lib = g.lib();
    if year.len() != 4 || !year.bytes().all(|c| c.is_ascii_digit()) {
        return Err("Which year?".into());
    }
    let me = me(&g, &lib);
    let pages = Pages::new(&lib, &me);
    let s = pages.stats(&year);
    if s.photos == 0 {
        return Err(format!("There are no photos from {year}."));
    }
    let best: Vec<&Photo> = pages.best_of(&year, 9).into_iter().filter_map(|i| lib.photo(i)).collect();
    let days = lib.visible().filter(|p| p.day.starts_with(&year)).map(|p| &p.day).collect::<HashSet<_>>().len();
    let img = draw::year(&g.thumbs, &year, &s, days, &best, settings::accent(&set(&g).accent))?;
    keep(&g, &format!("VR Gallery {year}.jpg"), &img)
}

/// What Discord would make of a name: * _ ~ and the like are written as they are.
fn plain(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).flat_map(|c| "\\*_~`|<>[]#@".contains(c).then_some('\\').into_iter().chain([c])).collect()
}

/// The photo as it is, or smaller when Discord would refuse it. -> name, kind, bytes
fn to_send(g: &Gallery, lib: &Library, p: &Photo, s: &Settings) -> Answer<(String, &'static str, Vec<u8>)> {
    let jpg = || Path::new(&p.name).with_extension("jpg").to_string_lossy().into_owned();
    if s.share_captioned {
        let img = draw::card(p, &others(g, lib, p), settings::accent(&s.accent), 2560)?;
        for quality in [92, 82, 70] {
            let b = thumbs::jpg(&img, quality)?;
            if b.len() <= MOST {
                return Ok((jpg(), "image/jpeg", b));
            }
        }
        return Err("The photo is too large for Discord.".into());
    }
    let kind = match Path::new(&p.name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    if fs::metadata(&p.path).map_err(|_| "The photo is not there any more.")?.len() <= MOST as u64 {
        return Ok((p.name.clone(), kind, fs::read(&p.path).map_err(|e| e.to_string())?));
    }
    for (px, quality) in [(2560, 90), (2560, 82), (1920, 80), (1600, 75)] {
        let b = thumbs::fit(Path::new(&p.path), px, quality)?;
        if b.len() <= MOST {
            return Ok((jpg(), "image/jpeg", b));
        }
    }
    Err("The photo is too large for Discord.".into())
}

#[tauri::command(async)]
pub fn discord(g: State<Gallery>, id: i64) -> Answer<String> {
    discord_now(&g, id)
}

pub fn discord_now(g: &Gallery, id: i64) -> Answer<String> {
    let (lib, s) = (g.lib(), set(g));
    let p = picture(&lib, id)?;
    // plain http only as far as this PC, which is what the tests use
    if !s.webhook.starts_with("https://") && !s.webhook.starts_with("http://127.0.0.1:") {
        return Err("Set up your Discord channel in Settings first.".into());
    }
    let (name, kind, photo) = to_send(g, &lib, p, &s)?;
    let mut words = vec![export::short_date(&p.taken)];
    if !p.world.is_empty() {
        words.insert(0, format!("**{}**", plain(&p.world)));
    }
    // nobody is to be called because a world is named @everyone
    let note = json!({"content": words.join(" · "), "allowed_mentions": {"parse": []}});
    let line = format!("vrg{}", crate::http::new_key().replace(['-', '_'], "0"));
    let name: String = name.chars().map(|c| if c == '"' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    let mut body = format!("--{line}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{note}\r\n--{line}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n").into_bytes();
    body.extend_from_slice(&photo);
    body.extend_from_slice(format!("\r\n--{line}--\r\n").as_bytes());
    match web::post(&s.webhook, &format!("multipart/form-data; boundary={line}"), &body) {
        Ok((200..=299, _)) => Ok("Sent to Discord.".into()),
        Ok((401 | 403 | 404, _)) => Err("Discord does not know this webhook. Was it deleted? Settings has the address.".into()),
        Ok((413, _)) => Err("Discord says the photo is too large.".into()),
        Ok((429, _)) => Err("Discord asks for a short break. Try again in a moment.".into()),
        Ok((code, _)) => Err(format!("Discord did not take it ({code}).")),
        Err(e) => Err(format!("Discord could not be reached: {e}.")),
    }
}

/// A copy goes on the desktop: Windows keeps hold of the file it shows.
#[tauri::command(async)]
pub fn wallpaper(g: State<Gallery>, id: i64) -> Answer<String> {
    wallpaper_now(&g, id)
}

pub fn wallpaper_now(g: &Gallery, id: i64) -> Answer<String> {
    let lib = g.lib();
    let to = g.dir.join("wallpaper.jpg");
    whole(&to, &thumbs::fit(Path::new(&picture(&lib, id)?.path), 3840, 94)?)?;
    // a copy of the library, for testing: the desktop is not its business
    if g.dir == library::default_dir() && !shell::set_wallpaper(&to) {
        return Err("Windows refused the wallpaper.".into());
    }
    Ok("It is on your desktop now.".into())
}

/// Some favorite, or a well rated one. For the tray menu.
pub fn any_wallpaper(g: &Gallery) -> Answer<String> {
    let lib = g.lib();
    let still = || lib.visible().filter(|p| !p.video);
    let mut l: Vec<i64> = still().filter(|p| p.favorite).map(|p| p.id).collect();
    if l.is_empty() {
        l = still().filter(|p| p.rating >= 4).map(|p| p.id).collect();
    }
    let mut dice = [0; 8];
    let _ = getrandom::fill(&mut dice);
    let i = (u64::from_ne_bytes(dice) % l.len().max(1) as u64) as usize;
    wallpaper_now(g, *l.get(i).ok_or("Mark a favorite first, and it can go on your desktop.")?)
}

/// The picture for the frame in the world, what is on it, and then the command that uploads them.
#[tauri::command(async)]
pub fn frame(g: State<Gallery>, id: i64) -> Answer<String> {
    let (lib, s) = (g.lib(), set(&g));
    let p = picture(&lib, id)?;
    let dir = PathBuf::from(&s.frame_dir);
    if s.frame_dir.is_empty() {
        return Err("Choose a folder for the frame in Settings first.".into());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("The frame's folder could not be made: {e}"))?;
    let people = others(&g, &lib, p);
    let bytes = if s.frame_captioned { thumbs::jpg(&draw::card(p, &people, settings::accent(&s.accent), s.frame_px)?, 88)? } else { thumbs::fit(Path::new(&p.path), s.frame_px, 88)? };
    whole(&dir.join("frame.jpg"), &bytes)?;
    let about = json!({"world": p.world, "taken_at": p.taken, "people": people, "published_at": vrg_core::write::now(), "source": p.name});
    whole(&dir.join("frame.json"), &serde_json::to_vec_pretty(&about).unwrap_or_default())?;
    if s.frame_cmd.is_empty() {
        return Ok(format!("The frame's picture is in {}.", s.frame_dir));
    }
    run(&s.frame_cmd, &dir, Duration::from_secs(180)).map(|()| "The frame has its new picture.".into()).map_err(|e| format!("The picture is written, but the command failed: {e}"))
}

fn run(line: &str, dir: &Path, most: Duration) -> Answer<()> {
    const HIDDEN: u32 = 0x0800_0000;
    // to files, not pipes: a full pipe nobody reads would hold the command up
    let said = std::env::temp_dir().join(format!("vrgallery-frame-{}.txt", crate::http::new_key()));
    let out = fs::File::create(&said).map_err(|e| e.to_string())?;
    let mut c = Command::new("cmd.exe");
    // cmd would look for "git" in this folder first, and other programs write here
    c.raw_arg(format!("/D /S /C \"{line}\"")).current_dir(dir).env("NoDefaultCurrentDirectoryInExePath", "1").creation_flags(HIDDEN);
    c.stdin(Stdio::null()).stdout(out.try_clone().map_err(|e| e.to_string())?).stderr(out);
    let done = (|| {
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        let from = Instant::now();
        loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(code) if code.success() => return Ok(()),
                Some(code) => {
                    let text = fs::read(&said).unwrap_or_default();
                    let last = String::from_utf8_lossy(&text).lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| l.chars().take(120).collect::<String>());
                    return Err(last.unwrap_or_else(|| code.to_string()));
                }
                None if from.elapsed() > most => {
                    // with everything it started
                    let _ = Command::new("taskkill.exe").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(HIDDEN).stdout(Stdio::null()).stderr(Stdio::null()).status();
                    let _ = child.wait();
                    return Err("it took too long.".into());
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    })();
    let _ = fs::remove_file(said);
    done
}

/// .xmp files beside the photos. Without `write`, only what would happen.
#[tauri::command(async)]
pub fn sidecars(g: State<Gallery>, ids: Vec<i64>, write: bool) -> Value {
    let lib = g.lib();
    let (mut seen, mut twice, mut foreign, mut done, mut bad) = (HashSet::new(), 0, 0, 0, String::new());
    for p in ids.iter().filter_map(|&i| lib.photo(i)).filter(|p| !p.missing) {
        let photo = Path::new(&p.path);
        let to = export::sidecar(photo);
        // photo.png and photo.jpg would share one
        if !seen.insert(to.to_string_lossy().to_lowercase()) {
            twice += 1;
            continue;
        }
        foreign += usize::from(export::foreign(&to));
        if write {
            let people = others(&g, &lib, p);
            match export::write_sidecar(photo, &export::Facts { world: &p.world, taken: &p.taken, people: &people, avatar: &p.avatar, instance: &p.instance }) {
                Ok(()) => done += 1,
                Err(e) => bad = e.to_string(),
            }
        }
    }
    json!({"count": seen.len(), "twice": twice, "foreign": foreign, "done": done, "error": bad})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_names() {
        assert_eq!(plain("@everyone *Cat*_\n"), "\\@everyone \\*Cat\\*\\_");
    }

    #[test]
    fn the_command_runs_there() {
        let dir = std::env::temp_dir().join(format!("vrg-run-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let most = Duration::from_secs(20);
        run("echo one&& echo \"two words\"> made.txt", &dir, most).unwrap();
        assert_eq!(fs::read_to_string(dir.join("made.txt")).unwrap().trim(), "\"two words\"");
        assert_eq!(run("echo no such remote 1>&2 & exit 3", &dir, most), Err("no such remote".into()));
        // a program of that name in the folder itself is not taken for the real one
        fs::write(dir.join("vrgfake.bat"), "echo taken> taken.txt").unwrap();
        assert!(run("vrgfake", &dir, most).is_err() && !dir.join("taken.txt").exists());
        let t = Instant::now();
        assert_eq!(run("ping -n 30 127.0.0.1", &dir, Duration::from_millis(300)), Err("it took too long.".into()));
        assert!(t.elapsed() < Duration::from_secs(10));
        fs::remove_dir_all(dir).unwrap();
    }
}
