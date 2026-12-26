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
}
