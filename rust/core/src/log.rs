//! VRChat's output_log: which worlds, who was there when, which avatar was worn. After vrclog.py.
//! A log grows to hundreds of megabytes in one evening, so a Reader goes on from where it stopped.

use crate::meta::instance;
use memchr::memmem;
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// vrclog.PARSER_VERSION
pub const VERSION: &str = "3";

#[derive(Clone, Debug, PartialEq)]
pub struct Stay {
    pub name: String,
    pub user: Option<String>,
    pub join: String,
    /// None: still there when the session ended.
    pub leave: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id: i64,
    /// The log it was in; only filled in when it comes from the library.
    pub file: String,
    pub world_id: String,
    pub world: String,
    pub start: String,
    pub end: String,
    pub instance: String,
    pub region: String,
    pub players: Vec<Stay>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Log {
    pub sessions: Vec<Session>,
    /// Who logged in: the names of the person this library belongs to.
    pub me: BTreeSet<String>,
    /// (when, who, avatar)
    pub avatars: Vec<(String, String, String)>,
}

/// Where VRChat keeps its logs.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    home.join("AppData").join("LocalLow").join("VRChat").join("VRChat")
}

/// The logs in there, the oldest first.
pub fn find(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with("output_log") && n.ends_with(".txt")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    l.sort();
    l.into_iter().map(|x| x.1).collect()
}

#[derive(Default)]
pub struct Reader {
    pub path: PathBuf,
    /// Everything before this is read.
    at: u64,
    open: Option<Session>,
    pending: String,
    last: Option<[u8; 19]>,
    log: Log,
}

/// "2026.01.02 20:38:27" -> "2026-01-02T20:38:27"
fn iso(t: &[u8; 19]) -> String {
    let mut o = *t;
    (o[4], o[7], o[10]) = (b'-', b'-', b'T');
    String::from_utf8_lossy(&o).into_owned()
}

fn after<'a>(line: &'a [u8], mark: &str) -> Option<&'a [u8]> {
    memmem::find(line, mark.as_bytes()).map(|i| &line[i + mark.len()..])
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().to_owned()
}

/// "Some One (usr_12ab-...)" -> the name, and the id when there is one
fn person(b: &[u8]) -> (String, Option<String>) {
    let s = text(b);
    if let Some(i) = s.strip_suffix(')').and_then(|x| x.rfind("(usr_")) {
        let id = &s[i + 1..s.len() - 1];
        let ok = id.len() > 4 && id[4..].bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f' | b'-'));
        if ok && s[..i].ends_with(char::is_whitespace) && !s[..i].trim().is_empty() {
            return (s[..i].trim().to_owned(), Some(id.to_owned()));
        }
    }
    (s, None)
}

impl Reader {
    pub fn new(path: &Path) -> Self {
        Reader { path: path.to_owned(), ..Default::default() }
    }

    /// Whole lines only: the game may be in the middle of writing the last one.
    pub fn read_on(&mut self) -> std::io::Result<()> {
        let mut f = File::open(&self.path)?;
        if f.metadata()?.len() < self.at {
            *self = Reader::new(&self.path); // another file by the same name
        }
        f.seek(SeekFrom::Start(self.at))?;
        let mut f = BufReader::with_capacity(1 << 20, f);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = f.read_until(b'\n', &mut line)?;
            if line.last() != Some(&b'\n') {
                return Ok(());
            }
            self.at += n as u64;
            self.line(line.trim_ascii_end());
        }
    }

    fn line(&mut self, l: &[u8]) {
        const SHAPE: &[u8; 19] = b"0000.00.00 00:00:00";
        if let Some(t) = l.first_chunk::<19>() {
            if t.iter().zip(SHAPE).all(|(c, s)| if *s == b'0' { c.is_ascii_digit() } else { c == s }) {
                self.last = Some(*t);
            }
        }
        if let Some(rest) = after(l, "User Authenticated: ") {
            if let Some(i) = memmem::find(rest, b" (usr_") {
                self.log.me.insert(text(&rest[..i]));
            }
            return;
        }
        let Some(rest) = after(l, "[Behaviour] ") else { return };
        let now = self.last.as_ref().map(iso);
        if let Some(r) = rest.strip_prefix(b"Entering Room:") {
            self.pending = text(r);
        } else if rest.starts_with(b"Joining wrld_") {
            let Some(now) = now else { return };
            let r = &rest[8..];
            let end = r.iter().skip(5).position(|c| !(c.is_ascii_hexdigit() || *c == b'-')).map_or(r.len(), |i| i + 5);
            if end == 5 {
                return;
            }
            self.close(&now);
            let place = r[end..].strip_prefix(b":").map(|d| text(d.split(u8::is_ascii_whitespace).next().unwrap_or_default())).unwrap_or_default();
            let (instance, region) = instance(&place);
            self.open = Some(Session { world_id: text(&r[..end]), world: std::mem::take(&mut self.pending), start: now, instance, region, ..Default::default() });
        } else if let Some(r) = rest.strip_prefix(b"Joining or Creating Room:") {
            if let (Some(s), name) = (&mut self.open, text(r)) {
                if !name.is_empty() {
                    s.world = name;
                }
            }
        } else if let Some(r) = rest.strip_prefix(b"OnPlayerJoined ") {
            if let (Some(s), Some(now), (name, user)) = (&mut self.open, now, person(r)) {
                if !name.is_empty() {
                    s.players.push(Stay { name, user, join: now, leave: None });
                }
            }
        } else if let Some(r) = rest.strip_prefix(b"OnPlayerLeft ") {
            if let (Some(s), Some(now)) = (&mut self.open, now) {
                let name = person(r).0;
                if let Some(p) = s.players.iter_mut().rev().find(|p| p.name == name).filter(|p| p.leave.is_none()) {
                    p.leave = Some(now);
                }
            }
        } else if let Some(r) = rest.strip_prefix(b"Switching ") {
            if let (Some(i), Some(now)) = (memmem::find(r, b" to avatar "), now) {
                let (who, avatar) = (text(&r[..i]), text(&r[i + 11..]));
                if !who.is_empty() && !avatar.is_empty() {
                    self.log.avatars.push((now, who, avatar));
                }
            }
        }
    }

    fn close(&mut self, end: &str) {
        if let Some(mut s) = self.open.take() {
            s.end = end.to_owned();
            self.log.sessions.push(s);
        }
    }

    /// What is known by now; a session still going on ends with the last line.
    pub fn so_far(&self) -> Log {
        let mut log = self.log.clone();
        if let Some(mut s) = self.open.clone() {
            s.end = self.last.as_ref().map_or_else(|| s.start.clone(), iso);
            log.sessions.push(s);
        }
        for s in &mut log.sessions {
            if s.world.is_empty() {
                s.world = s.world_id.chars().take(13).chain(['…']).collect();
            }
        }
        log
    }
}

/// Milliseconds on the wall clock; for differences only.
pub fn millis(iso: &str) -> Option<i64> {
    let s = iso.get(..19)?;
    let ms: i64 = iso.get(20..23).and_then(|x| x.parse().ok()).unwrap_or(0);
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok().map(|t| t.and_utc().timestamp_millis() + ms)
}

/// Which world, which people and which avatar at a moment.
pub struct Matcher {
    sessions: Vec<(i64, i64, Session)>,
    avatars: Vec<(i64, String)>,
}

impl Matcher {
    /// A photo may come this long after the log's last line.
    const MARGIN: i64 = 90_000;
    const PAD: i64 = 2_000;
    /// An avatar change older than this says nothing any more.
    const STALE: i64 = 7 * 86_400_000;

    pub fn new(sessions: Vec<Session>, avatars: Vec<(String, String)>) -> Self {
        let mut sessions: Vec<_> = sessions.into_iter().filter_map(|s| Some((millis(&s.start)?, millis(&s.end).or_else(|| millis(&s.start))?, s))).collect();
        sessions.sort_by_key(|s| s.0);
        let mut avatars: Vec<_> = avatars.into_iter().filter_map(|(t, a)| Some((millis(&t)?, a))).collect();
        avatars.sort_by_key(|a| a.0);
        Matcher { sessions, avatars }
    }

    pub fn knows_avatars(&self) -> bool {
        !self.avatars.is_empty()
    }

    pub fn at(&self, t: i64) -> Option<(&Session, Vec<(&str, Option<&str>)>)> {
        let i = self.sessions.partition_point(|s| s.0 <= t).checked_sub(1)?;
        let (_, end, s) = &self.sessions[i];
        if t > end + Self::MARGIN {
            return None;
        }
        let mut people: Vec<(&str, Option<&str>)> = Vec::new();
        for p in &s.players {
            let Some(join) = millis(&p.join) else { continue };
            let left = p.leave.as_deref().and_then(millis);
            if join - Self::PAD <= t && left.is_none_or(|l| l + Self::PAD >= t) && !people.iter().any(|x| x.0 == p.name) {
                people.push((&p.name, p.user.as_deref()));
            }
        }
        people.sort_unstable();
        Some((s, people))
    }

    pub fn avatar(&self, t: i64) -> Option<&str> {
        let i = self.avatars.partition_point(|a| a.0 <= t).checked_sub(1)?;
        let (when, name) = &self.avatars[i];
        (t - when <= Self::STALE).then_some(name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const DAY: &str = "\
2026.01.02 20:38:27 Debug      -  User Authenticated: Me (usr_aa11-22)\r
2026.01.02 20:38:35 Debug      -  [Behaviour] Entering Room: Some World\r
2026.01.02 20:38:35 Debug      -  [Behaviour] Joining wrld_12ab-34:00474~private(usr_1)~canRequestInvite~region(eu)\r
2026.01.02 20:38:36 Debug      -  [Behaviour] Joining or Creating Room: Some World\r
2026.01.02 20:38:49 Debug      -  [Behaviour] Switching Me to avatar Fox (v2)\r
2026.01.02 20:38:50 Debug      -  [Behaviour] OnPlayerJoined Me (usr_aa11-22)\r
2026.01.02 20:38:50 Debug      -  [Behaviour] OnPlayerJoined Sa (x) ble (usr_bb-1)\r
not a line of its own\r
2026.01.02 20:45:00 Debug      -  [Behaviour] OnPlayerLeft Sa (x) ble (usr_bb-1)\r
2026.01.02 20:50:00 Debug      -  [Behaviour] OnPlayerJoined Old Name\r
";
    const NEXT: &str = "\
2026.01.02 21:00:00 Debug      -  [Behaviour] Joining wrld_ff:1~region(us)
2026.01.02 21:00:01 Debug      -  something else
2026.01.02 21:10:00 Debug      -  [Behav";

    #[test]
    fn a_log_read_in_two_goes_is_the_log_read_at_once() {
        let file = std::env::temp_dir().join(format!("vrg-log-{}.txt", std::process::id()));
        std::fs::write(&file, DAY).unwrap();
        let mut r = Reader::new(&file);
        r.read_on().unwrap();
        let one = r.so_far();
        assert_eq!((one.sessions.len(), one.sessions[0].end.as_str()), (1, "2026-01-02T20:50:00"));
        std::fs::File::options().append(true).open(&file).unwrap().write_all(NEXT.as_bytes()).unwrap();
        r.read_on().unwrap();
        let mut whole = Reader::new(&file);
        whole.read_on().unwrap();
        let log = r.so_far();
        assert_eq!(log, whole.so_far());

        assert_eq!(log.me.iter().collect::<Vec<_>>(), ["Me"]);
        assert_eq!(log.avatars, [("2026-01-02T20:38:49".into(), "Me".into(), "Fox (v2)".into())]);
        let [a, b] = &log.sessions[..] else { panic!("{:?}", log.sessions) };
        assert_eq!((a.world.as_str(), a.instance.as_str(), a.region.as_str(), a.end.as_str()), ("Some World", "invite+", "eu", "2026-01-02T21:00:00"));
        assert_eq!((b.world.as_str(), b.instance.as_str(), b.end.as_str()), ("wrld_ff…", "public", "2026-01-02T21:00:01"));
        let p: Vec<_> = a.players.iter().map(|p| (p.name.as_str(), p.user.as_deref(), p.leave.is_some())).collect();
        assert_eq!(p, [("Me", Some("usr_aa11-22"), false), ("Sa (x) ble", Some("usr_bb-1"), true), ("Old Name", None, false)]);

        // who was there when
        let m = Matcher::new(log.sessions.clone(), vec![("2026-01-02T20:38:49".into(), "Fox".into())]);
        let who = |t: &str| m.at(millis(t).unwrap()).map(|x| x.1.iter().map(|p| p.0).collect::<Vec<_>>().join(","));
        assert_eq!(who("2026-01-02T20:44:00.500").unwrap(), "Me,Sa (x) ble");
        assert_eq!(who("2026-01-02T20:45:03.000").unwrap(), "Me");
        assert_eq!(who("2026-01-02T20:00:00.000"), None);
        assert_eq!(who("2026-01-02T21:01:31.000").unwrap(), "");
        assert_eq!(who("2026-01-02T21:01:31.001"), None, "long after the last line");
        assert_eq!(m.avatar(millis("2026-01-05T00:00:00").unwrap()), Some("Fox"));
        assert_eq!(m.avatar(millis("2026-01-12T00:00:00").unwrap()), None);
        let _ = std::fs::remove_file(file);
    }
}
