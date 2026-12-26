//! Photos taken by VRChat running on the headset itself, over USB debugging.
//!
//! This talks to the adb server, the program every adb tool shares. Asking it directly works with
//! whichever version runs already; an adb.exe of another version would end it first.

use crate::{meta, write::Answer};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

/// Where VRChat may keep its pictures there, months in folders or not.
const PLACES: [&str; 6] = [
    "/sdcard/Pictures/VRChat",
    "/sdcard/DCIM/VRChat",
    "/sdcard/Android/data/com.vrchat.oculus.quest/files/VRChat",
    "/sdcard/Android/data/com.vrchat.oculus.quest/files/Pictures",
    "/sdcard/Android/data/com.vrchat.mobile.playstore/files/VRChat",
    "/sdcard/Android/data/com.vrchat.mobile.playstore/files/Pictures",
];

pub struct Device {
    serial: String,
    /// "device" when it lets us in, "unauthorized" when nobody said yes on it.
    pub state: String,
    pub model: String,
}

#[derive(Clone, Debug)]
pub struct Shot {
    path: String,
    pub name: String,
    pub bytes: u64,
    time: u32,
}

impl Shot {
    /// A folder for each month, as VRChat makes them on a PC.
    pub fn month(&self) -> String {
        meta::shot_time(&self.name).unwrap_or_else(|| meta::local_time(f64::from(self.time)))[..7].to_owned()
    }
}

pub fn stem(name: &str) -> String {
    name.rsplit_once('.').map_or(name, |x| x.0).to_lowercase()
}

/// Names from the headset become names here: nothing that could lead anywhere else.
fn fine(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg"].contains(&kind.as_str()) && !name.starts_with('.') && !name.contains(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c))
}

fn number(s: &mut TcpStream) -> io::Result<u32> {
    let mut b = [0; 4];
    s.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn text(s: &mut TcpStream, n: usize) -> io::Result<String> {
    let mut b = vec![0; n.min(1 << 20)];
    s.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

pub struct Adb(SocketAddr);

impl Adb {
    /// The server, if one runs.
    pub fn there() -> Option<Self> {
        let port = std::env::var("ANDROID_ADB_SERVER_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(5037);
        let at = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&at, Duration::from_secs(1)).ok().map(|_| Adb(at))
    }

    fn ask(&self, what: &[&str]) -> io::Result<TcpStream> {
        let mut s = TcpStream::connect_timeout(&self.0, Duration::from_secs(2))?;
        s.set_read_timeout(Some(Duration::from_secs(20)))?;
        for w in what {
            s.write_all(format!("{:04x}{w}", w.len()).as_bytes())?;
            let ok = text(&mut s, 4)?;
            if ok != "OKAY" {
                let n = text(&mut s, 4).ok().and_then(|n| usize::from_str_radix(&n, 16).ok()).unwrap_or(0);
                return Err(io::Error::other(text(&mut s, n).unwrap_or_default()));
            }
        }
        Ok(s)
    }

    pub fn devices(&self) -> io::Result<Vec<Device>> {
        let mut s = self.ask(&["host:devices-l"])?;
        let n = usize::from_str_radix(&text(&mut s, 4)?, 16).unwrap_or(0);
        let l = text(&mut s, n)?;
        Ok(l.lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace();
                let (serial, state) = (w.next()?.to_owned(), w.next()?.to_owned());
                let model = w.find_map(|x| x.strip_prefix("model:")).unwrap_or("headset").replace('_', " ");
                Some(Device { serial, state, model })
            })
            .collect())
    }

    /// Its file service, with one question asked.
    fn files(&self, d: &Device, what: &[u8; 4], path: &str) -> io::Result<TcpStream> {
        let mut s = self.ask(&[&format!("host:transport:{}", d.serial), "sync:"])?;
        s.write_all(&[what.as_slice(), &(path.len() as u32).to_le_bytes(), path.as_bytes()].concat())?;
        Ok(s)
    }

    /// Every photo of VRChat's on it.
    pub fn shots(&self, d: &Device) -> io::Result<Vec<Shot>> {
        const KIND: u32 = 0o170_000;
        let (mut out, mut seen) = (Vec::new(), HashSet::new());
        let mut todo: Vec<(String, u32)> = PLACES.iter().rev().map(|p| ((*p).to_owned(), 0)).collect();
        while let Some((dir, deep)) = todo.pop() {
            let mut s = self.files(d, b"LIST", &dir)?;
            loop {
                match text(&mut s, 4)?.as_str() {
                    "DENT" => {}
                    "DONE" => break,
                    _ => return Err(io::Error::other("an answer nobody expected")),
                }
                let (mode, size, time, n) = (number(&mut s)?, number(&mut s)?, number(&mut s)?, number(&mut s)?);
                let name = text(&mut s, n as usize)?;
                let path = format!("{dir}/{name}");
                match mode & KIND {
                    0o040_000 if deep < 2 && !name.starts_with('.') => todo.push((path, deep + 1)),
                    0o100_000 if fine(&name) && size > 0 && seen.insert(name.to_lowercase()) => out.push(Shot { path, name, bytes: u64::from(size), time }),
                    _ => {}
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// One photo into that folder, whole or not at all. -> false when there is a file of that name
    pub fn pull(&self, d: &Device, shot: &Shot, dir: &Path, step: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
        let to = dir.join(&shot.name);
        if to.exists() {
            return Ok(false);
        }
        fs::create_dir_all(dir)?;
        let part = dir.join(format!("{}.part", shot.name));
        let done = (|| {
            let (mut s, mut f, mut n) = (self.files(d, b"RECV", &shot.path)?, fs::File::create(&part)?, 0u64);
            loop {
                let (what, len) = (text(&mut s, 4)?, number(&mut s)?);
                match what.as_str() {
                    "DATA" => {
                        let got = io::copy(&mut (&mut s).take(u64::from(len)), &mut f)?;
                        n += got;
                        if got < u64::from(len) {
                            return Err(io::ErrorKind::UnexpectedEof.into());
                        }
                        if !step(got) {
                            return Err(io::ErrorKind::Interrupted.into());
                        }
                    }
                    "DONE" => break,
                    _ => return Err(io::Error::other(text(&mut s, len as usize).unwrap_or_default())),
                }
            }
            if n != shot.bytes {
                return Err(io::Error::other("not all of it came over"));
            }
            let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(shot.time.into()));
            drop(f);
            crate::named(&part, &to)
        })();
        done.inspect_err(|_| drop(fs::remove_file(&part))).map(|()| true)
    }
}

/// The one to copy from, or what to do about it.
pub fn choose(l: Vec<Device>) -> Answer<Vec<Device>> {
    let waits = l.iter().any(|d| d.state == "unauthorized");
    let ready: Vec<Device> = l.into_iter().filter(|d| d.state == "device").collect();
    match (ready.is_empty(), waits) {
        (false, _) => Ok(ready),
        (_, true) => Err("The headset is connected, but it does not let this PC in yet. Put it on and allow USB debugging, then try again.".into()),
        _ => Err("No headset found. Connect it with a USB cable, with USB debugging turned on in it, and wake it up.".into()),
    }
}

/// An adb.exe on this PC: the one from the settings, or where the usual tools put theirs.
pub fn program(chosen: &str) -> Option<PathBuf> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).unwrap_or_default();
    let (local, files, home) = (var("LOCALAPPDATA"), var("ProgramFiles"), var("USERPROFILE"));
    const SIDEQUEST: &str = "SideQuest/resources/app.asar.unpacked/build/platform-tools/adb.exe";
    let mut l = vec![PathBuf::from(chosen), local.join("Android/Sdk/platform-tools/adb.exe"), files.join(SIDEQUEST), local.join("Programs").join(SIDEQUEST),
        home.join("platform-tools/adb.exe"), PathBuf::from("C:/platform-tools/adb.exe")];
    // whoever builds worlds for the Quest has it with Unity
    let editors = fs::read_dir(files.join("Unity/Hub/Editor")).into_iter().flatten().flatten();
    l.extend(editors.map(|e| e.path().join("Editor/Data/PlaybackEngines/AndroidPlayer/SDK/platform-tools/adb.exe")));
    l.extend(std::env::split_paths(&var("PATH")).map(|d| d.join("adb.exe")));
    l.into_iter().find(|p| p.is_absolute() && p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_nowhere_else() {
        assert!(fine("VRChat_2026-10-12_21-05-00.000_1920x1080.png"));
        for bad in ["../x.png", "a\\b.png", "C:x.png", ".x.png", "x.exe", "x.png\n", "x"] {
            assert!(!fine(bad), "{bad}");
        }
        assert_eq!(stem("A.b.PNG"), "a.b");
        let s = Shot { path: String::new(), name: "VRChat_2026-10-12_21-05-00.000_1920x1080.png".into(), bytes: 1, time: 0 };
        assert_eq!(s.month(), "2026-10");
    }
}
