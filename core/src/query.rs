//! Which photos to show: the same answers as Database.query_photos in the Python app.
//! tools/parity.py holds the two against each other on a real library.

use crate::library::{Library, Photo};
use serde::Deserialize;

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    pub text: String,
    pub world_id: String,
    pub person: String,
    pub favorites: bool,
    pub album_id: i64,
    pub day: String,
    pub avatar: String,
    pub session_id: i64,
    pub date_from: String,
    pub date_to: String,
    pub instance_type: String,
    pub min_rating: u8,
    /// "", "photo" or "video"
    pub media: String,
    pub sort_asc: bool,
    /// What the app moved to the Recycle Bin instead, the latest first.
    pub deleted: bool,
    /// Only these.
    pub ids: Vec<i64>,
}

/// SQLite's LIKE '%needle%': upper and lower case are the same for ASCII letters only.
fn contains(hay: &str, needle: &str) -> bool {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    n.is_empty() || h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// Shots taken seconds apart, somebody lining a pose up: [the first one's place, how many], in the order they are
/// shown. The Python app's rule: three or more within 30 seconds of each other on one day, twelve at the most.
pub fn runs(photos: &[&Photo]) -> Vec<(u32, u32)> {
    const GAP: u64 = 30_000;
    let at: Vec<Option<i64>> = photos.iter().map(|p| crate::log::millis(&p.taken)).collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < photos.len() {
        let mut j = i + 1;
        while j < photos.len() && j - i < 12 && photos[j].day == photos[i].day && matches!((at[j - 1], at[j]), (Some(a), Some(b)) if a.abs_diff(b) <= GAP) {
            j += 1;
        }
        if j - i >= 3 {
            out.push((i as u32, (j - i) as u32));
        }
        i = j;
    }
    out
}

impl Library {
    pub fn query(&self, f: &Filter) -> Vec<&Photo> {
        // names are looked up once, not once per photo
        let person = if f.person.is_empty() { None } else { Some(self.find_name(&f.person)) };
        let named: Vec<bool> = if f.text.is_empty() {
            Vec::new()
        } else {
            self.names.iter().map(|n| contains(n, &f.text)).collect()
        };
        let only: std::collections::HashSet<i64> = f.ids.iter().filter_map(|&i| self.photo(i)).map(|p| p.id).collect();
        let keep = |p: &&Photo| -> bool {
            let is = |want: &str, have: &str| want.is_empty() || want == have;
            (if f.deleted { p.in_bin() } else { !p.missing })
                && (f.ids.is_empty() || only.contains(&p.id))
                && (!f.favorites || p.favorite)
                && is(&f.world_id, &p.world_id)
                && is(&f.day, &p.day)
                && is(&f.avatar, &p.avatar)
                && is(&f.instance_type, &p.instance)
                && (f.session_id == 0 || f.session_id == p.session)
                && (f.date_from.is_empty() || p.day.as_str() >= f.date_from.as_str())
                // a photo without a day is NULL in the database, and NULL is never <= anything
                && (f.date_to.is_empty() || (!p.day.is_empty() && p.day.as_str() <= f.date_to.as_str()))
                && p.rating >= f.min_rating
                && match f.media.as_str() {
                    "video" => p.video,
                    "photo" => !p.video,
                    _ => true,
                }
                && (f.album_id == 0 || p.albums.contains(&f.album_id))
                && match person {
                    None => true,
                    Some(None) => false,
                    Some(Some(n)) => p.players.contains(&n) || p.tags.contains(&n),
                }
                && (f.text.is_empty()
                    || contains(&p.world, &f.text)
                    || contains(&p.name, &f.text)
                    || p.players.iter().chain(&p.tags).any(|&n| named[n as usize]))
        };
        if f.deleted {
            let mut l: Vec<&Photo> = self.photos.iter().rev().filter(keep).collect();
            l.sort_by(|a, b| b.deleted.cmp(&a.deleted));
            l
        } else if f.sort_asc {
            self.photos.iter().filter(keep).collect()
        } else {
            self.photos.iter().rev().filter(keep).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::sample;

    #[test]
    fn filters() {
        let dir = sample("query");
        let lib = Library::load(&dir).unwrap();
        let ids = |json: &str| -> Vec<i64> {
            let f: Filter = serde_json::from_str(json).unwrap();
            lib.query(&f).iter().map(|p| p.id).collect()
        };
        assert_eq!(ids("{}"), [3, 2, 1]);
        assert_eq!(ids(r#"{"sort_asc":true}"#), [1, 2, 3]);
        assert_eq!(ids(r#"{"favorites":true}"#), [1]);
        assert_eq!(ids(r#"{"text":"black CAT"}"#), [1]);
        assert_eq!(ids(r#"{"text":"50%"}"#), [2], "% is a letter here, not a wildcard");
        assert_eq!(ids(r#"{"text":"sable"}"#), [2, 1]);
        assert_eq!(ids(r#"{"text":"willow"}"#), [3], "a hand-made tag counts");
        assert_eq!(ids(r#"{"text":"áRVÍZ"}"#), [1; 0], "only ASCII ignores case, as in SQLite");
        assert_eq!(ids(r#"{"person":"Sable"}"#), [2, 1]);
        assert_eq!(ids(r#"{"person":"Nobody"}"#), [1; 0]);
        assert_eq!(ids(r#"{"album_id":2}"#), [2], "a missing photo stays out of its album");
        assert_eq!(ids(r#"{"media":"video"}"#), [3]);
        assert_eq!(ids(r#"{"min_rating":4}"#), [1]);
        assert_eq!(ids(r#"{"date_from":"2026-08-02","media":"photo"}"#), [2]);
        assert!(serde_json::from_str::<Filter>(r#"{"txt":"typo"}"#).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn runs_of_shots() {
        let shot = |day: &str, time: &str| Photo { day: day.into(), taken: if time.is_empty() { String::new() } else { format!("{day}T{time}.000") }, ..Default::default() };
        let of = |l: &[Photo]| runs(&l.iter().collect::<Vec<_>>());
        let day = "2026-08-02";
        assert_eq!(of(&[]), []);
        assert_eq!(of(&[shot(day, "12:00:00"), shot(day, "12:00:30")]), [], "two are no run");
        // either way round, up to 30 seconds between two of them
        assert_eq!(of(&[shot(day, "12:01:00"), shot(day, "12:00:30"), shot(day, "12:00:00"), shot(day, "11:59:29")]), [(0, 3)]);
        // midnight ends one, and so does a photo nobody knows the time of
        assert_eq!(of(&[shot("2026-08-03", "00:00:05"), shot(day, "23:59:58"), shot(day, "23:59:50")]), []);
        assert_eq!(of(&[shot(day, "12:00:00"), shot(day, ""), shot(day, "12:00:01"), shot(day, "12:00:02"), shot(day, "12:00:03")]), [(2, 3)]);
        let long: Vec<Photo> = (0..27).map(|s| shot(day, &format!("12:00:{s:02}"))).collect();
        assert_eq!(of(&long), [(0, 12), (12, 12), (24, 3)]);
    }
}
