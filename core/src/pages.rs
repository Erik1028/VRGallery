//! What the pages beside the photos show, worked out from the library in memory. The same answers as
//! the Python app's db.py, moments.py and cleanup page; tools/pages.py holds the two together.

use crate::{
    library::{Library, Photo},
    log::{millis, Session},
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A world, a person or an avatar.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Card {
    pub key: String,
    pub name: String,
    pub count: usize,
    /// The day of the last photo.
    pub last: String,
    /// The latest picture; 0 when there are only videos.
    pub cover: i64,
}

#[derive(Debug, Serialize)]
pub struct Moment {
    /// The world when most of it was there, else "With A & B", else "".
    pub title: String,
    pub ids: Vec<i64>,
    pub start: String,
    pub end: String,
    pub world: String,
    pub people: Vec<String>,
}

/// Time in one instance that left photos behind.
#[derive(Debug, Serialize)]
pub struct Visit {
    pub id: i64,
    pub world_id: String,
    pub world: String,
    pub start: String,
    pub end: String,
    pub instance: String,
    pub region: String,
    pub count: usize,
    pub bytes: u64,
    pub ids: Vec<i64>,
    pub people: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Person {
    pub name: String,
    pub photos: usize,
    pub first: String,
    pub last: String,
    pub sessions: usize,
    pub worlds: usize,
    pub cover: i64,
    pub top_worlds: Vec<Card>,
    pub months: Vec<(String, usize)>,
    pub together: Vec<(String, usize)>,
    /// Where and when the logs saw them first.
    pub met: Option<(String, String)>,
}

#[derive(Debug, Default, Serialize)]
pub struct Stats {
    pub years: Vec<String>,
    pub photos: usize,
    pub bytes: u64,
    pub worlds: usize,
    pub people: usize,
    pub sessions: usize,
    pub days: usize,
    pub busiest: Option<(String, usize)>,
    pub months: Vec<(String, usize, u64)>,
    pub hours: Vec<usize>,
    pub top_worlds: Vec<Card>,
    pub top_people: Vec<Card>,
    pub top_avatars: Vec<Card>,
    pub instances: Vec<(String, usize)>,
    pub regions: Vec<(String, usize)>,
    pub png: (usize, u64),
}

#[derive(Debug, Serialize)]
pub struct Memory {
    pub day: String,
    pub years: i32,
    pub count: usize,
    pub cover: i64,
}

/// A year or a month on the Years page, by its best photo.
#[derive(Debug, Serialize)]
pub struct Period {
    /// "2026" or "2026-10"
    pub key: String,
    pub count: usize,
    pub bytes: u64,
    pub cover: i64,
    /// A year's, the latest first.
    pub months: Vec<Period>,
}

/// Someone who was in many photos over a while, and in none lately.
#[derive(Debug, Serialize)]
pub struct Drifted {
    pub name: String,
    pub photos: usize,
    /// Days since the last photo, and from the first to the last.
    pub gone: i64,
    pub over: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Mate {
    pub name: String,
    pub minutes: f64,
    /// Still there when the log ended.
    pub present: bool,
    /// The name photos know them by; empty when no photo has them.
    pub photo_name: String,
}

/// The latest stretch of time in VRChat.
#[derive(Debug, Serialize)]
pub struct Sitting {
    pub start: String,
    pub end: String,
    pub minutes: f64,
    /// Where the last session was.
    pub world: String,
    pub instance: String,
    pub file: String,
    /// The most time first: (id, name, minutes).
    pub worlds: Vec<(String, String, f64)>,
    pub people: Vec<Mate>,
    pub people_total: usize,
    pub ids: Vec<i64>,
    pub avatar: String,
}

#[derive(Debug, Serialize)]
pub struct Home {
    pub photos: usize,
    pub bytes: u64,
    pub days: usize,
    pub worlds: usize,
    pub sitting: Option<Sitting>,
    pub memories: Vec<Memory>,
    pub lately: Vec<Card>,
    pub people: Vec<Card>,
    pub drifted: Vec<Drifted>,
    pub drifted_total: usize,
}

/// Photos that belong together on the cleanup page.
#[derive(Debug, Serialize)]
pub struct Group {
    pub kind: &'static str,
    pub ids: Vec<i64>,
    pub taken: String,
    pub bytes: u64,
    /// What would be free with only the first one left.
    pub spare: u64,
}

pub struct Pages<'a> {
    lib: &'a Library,
    me: HashSet<u32>,
}

/// Count, most first; equal ones stay in the order they came in.
struct Tally<K>(Vec<(K, usize)>, HashMap<K, usize>);

impl<K: Eq + std::hash::Hash + Clone> Tally<K> {
    fn new() -> Self {
        Tally(Vec::new(), HashMap::new())
    }
    fn add(&mut self, k: K) {
        let next = self.0.len();
        let i = *self.1.entry(k.clone()).or_insert(next);
        if i == next {
            self.0.push((k, 0));
        }
        self.0[i].1 += 1;
    }
    fn most(mut self) -> Vec<(K, usize)> {
        self.0.sort_by(|a, b| b.1.cmp(&a.1));
        self.0
    }
}

fn day_number(day: &str) -> Option<i64> {
    millis(&format!("{}T00:00:00", day.get(..10)?)).map(|t| t.div_euclid(86_400_000))
}

/// Minutes between two moments on the wall clock. The night the clocks go back, a session inside the
/// repeated hour ends before it began: that hour is given back.
fn span(a: i64, b: i64) -> f64 {
    let d = (b - a) as f64 / 60_000.0;
    (if (-60.0..0.0).contains(&d) { d + 60.0 } else { d }).max(0.0)
}

impl<'a> Pages<'a> {
    pub fn new(lib: &'a Library, me: &[String]) -> Self {
        Pages { lib, me: me.iter().filter_map(|n| lib.find_name(n)).collect() }
    }

    fn name(&self, n: u32) -> &'a str {
        &self.lib.names[n as usize]
    }

    /// Everyone in a photo but the owner of the library.
    fn others<'p>(&'p self, p: &'p Photo) -> impl Iterator<Item = u32> + 'p {
        p.players.iter().copied().filter(|n| !self.me.contains(n))
    }

    /// Photos come oldest first, so the last word on a name, a day or a cover is the latest one.
    fn gather<K: Eq + std::hash::Hash + Clone>(&self, photos: impl Iterator<Item = &'a Photo>, keys: impl Fn(&'a Photo) -> Vec<K>, name: impl Fn(&K, &'a Photo) -> &'a str) -> Vec<Card>
    where
        K: ToString,
    {
        let mut at: HashMap<K, usize> = HashMap::new();
        let mut out: Vec<Card> = Vec::new();
        for p in photos {
            for k in keys(p) {
                let i = *at.entry(k.clone()).or_insert_with(|| {
                    out.push(Card { key: k.to_string(), ..Default::default() });
                    out.len() - 1
                });
                let c = &mut out[i];
                c.count += 1;
                c.last.clone_from(&p.taken);
                let n = name(&k, p);
                if !n.is_empty() {
                    c.name = n.to_owned();
                }
                if !p.video {
                    c.cover = p.id;
                }
            }
        }
        for c in &mut out {
            if c.name.is_empty() {
                c.name.clone_from(&c.key);
            }
        }
        out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| b.last.cmp(&a.last)));
        out
    }

    fn worlds_in(&self, photos: impl Iterator<Item = &'a Photo>) -> Vec<Card> {
        self.gather(photos, |p| if p.world_id.is_empty() { vec![] } else { vec![p.world_id.clone()] }, |_, p| &p.world)
    }
    fn people_in(&self, photos: impl Iterator<Item = &'a Photo>) -> Vec<Card> {
        let mut l = self.gather(photos, |p| self.others(p).collect(), |n, _| self.name(*n));
        l.iter_mut().for_each(|c| c.key.clone_from(&c.name));
        l
    }
    fn avatars_in(&self, photos: impl Iterator<Item = &'a Photo>) -> Vec<Card> {
        self.gather(photos, |p| if p.avatar.is_empty() { vec![] } else { vec![p.avatar.clone()] }, |_, p| &p.avatar)
    }

    pub fn worlds(&self) -> Vec<Card> {
        self.worlds_in(self.lib.visible())
    }
    pub fn people(&self) -> Vec<Card> {
        self.people_in(self.lib.visible())
    }
    pub fn avatars(&self) -> Vec<Card> {
        self.avatars_in(self.lib.visible())
    }

    pub fn person(&self, name: &str) -> Option<Person> {
        let who = self.lib.find_name(name)?;
        let with: Vec<&Photo> = self.lib.visible().filter(|p| p.players.contains(&who)).collect();
        let worlds = self.worlds_in(with.iter().copied());
        let (mut months, mut together) = (BTreeMap::<&str, usize>::new(), Tally::new());
        for p in &with {
            *months.entry(p.day.get(..7).unwrap_or_default()).or_default() += 1;
            self.others(p).filter(|n| *n != who).for_each(|n| together.add(n));
        }
        let first = self.lib.sessions.iter().filter(|s| s.players.iter().any(|x| x.name == name)).min_by(|a, b| a.start.cmp(&b.start));
        Some(Person {
            name: name.to_owned(),
            photos: with.len(),
            first: with.first().map(|p| p.taken.clone()).unwrap_or_default(),
            last: with.last().map(|p| p.taken.clone()).unwrap_or_default(),
            sessions: with.iter().map(|p| p.session).filter(|s| *s != 0).collect::<HashSet<_>>().len(),
            worlds: worlds.len(),
            cover: with.iter().rev().find(|p| !p.video).map_or(0, |p| p.id),
            top_worlds: worlds.into_iter().take(5).collect(),
            months: months.into_iter().filter(|m| !m.0.is_empty()).map(|(m, n)| (m.to_owned(), n)).collect(),
            together: together.most().into_iter().take(6).map(|(n, c)| (self.name(n).to_owned(), c)).collect(),
            met: first.map(|s| (s.world.clone(), s.start.clone())),
        })
    }

    /// Runs of photos without four quiet hours in them, six or more. The latest first.
    pub fn moments(&self) -> Vec<Moment> {
        const QUIET: i64 = 4 * 3_600_000;
        let mut out = Vec::new();
        let mut run: Vec<&Photo> = Vec::new();
        let mut last = i64::MIN / 2;
        for p in self.lib.visible() {
            let Some(t) = millis(&p.taken) else { continue };
            if t - last > QUIET {
                out.extend(self.moment(&std::mem::take(&mut run)));
            }
            run.push(p);
            last = t;
        }
        out.extend(self.moment(&run));
        out.reverse();
        out
    }

    fn moment(&self, run: &[&Photo]) -> Option<Moment> {
        if run.len() < 6 {
            return None;
        }
        let (mut people, mut worlds) = (Tally::new(), Tally::new());
        for p in run {
            self.others(p).for_each(|n| people.add(n));
            if !p.world.is_empty() {
                worlds.add(p.world.as_str());
            }
        }
        let (people, worlds) = (people.most(), worlds.most());
        let world = worlds.first().filter(|w| w.1 as f64 / run.len() as f64 >= 0.6);
        let title = match world {
            Some(w) => w.0.to_owned(),
            None if people.is_empty() => String::new(),
            None => format!("With {}", people.iter().take(2).map(|p| self.name(p.0)).collect::<Vec<_>>().join(" & ")),
        };
        Some(Moment {
            title,
            ids: run.iter().map(|p| p.id).collect(),
            start: run[0].taken.clone(),
            end: run[run.len() - 1].taken.clone(),
            world: worlds.first().map(|w| w.0.to_owned()).unwrap_or_default(),
            people: people.iter().map(|p| self.name(p.0).to_owned()).collect(),
        })
    }

    /// Sessions that left photos, the latest first.
    pub fn visits(&self) -> Vec<Visit> {
        let mut by: HashMap<i64, Vec<&Photo>> = HashMap::new();
        for p in self.lib.visible().filter(|p| p.session != 0) {
            by.entry(p.session).or_default().push(p);
        }
        let mut out: Vec<Visit> = self
            .lib
            .sessions
            .iter()
            .filter_map(|s| {
                let l = by.get(&s.id)?;
                let mut people: Vec<String> = s.players.iter().map(|x| x.name.clone()).filter(|n| !self.is_me(n)).collect();
                people.sort_by_key(|n| (n.to_ascii_lowercase(), n.clone()));
                people.dedup();
                Some(Visit {
                    id: s.id,
                    world_id: s.world_id.clone(),
                    world: s.world.clone(),
                    start: s.start.clone(),
                    end: s.end.clone(),
                    instance: s.instance.clone(),
                    region: s.region.clone(),
                    count: l.len(),
                    bytes: l.iter().map(|p| p.size).sum(),
                    ids: l.iter().map(|p| p.id).collect(),
                    people,
                })
            })
            .collect();
        out.sort_by(|a, b| b.start.cmp(&a.start));
        out
    }

    fn is_me(&self, name: &str) -> bool {
        self.lib.find_name(name).is_some_and(|n| self.me.contains(&n))
    }

    /// The whole library, or the one year asked for.
    pub fn stats(&self, year: &str) -> Stats {
        let l: Vec<&Photo> = self.lib.visible().filter(|p| year.is_empty() || p.day.get(..4) == Some(year)).collect();
        let mut s = Stats { hours: vec![0; 24], photos: l.len(), bytes: l.iter().map(|p| p.size).sum(), ..Default::default() };
        let (mut days, mut months) = (BTreeMap::<&str, usize>::new(), BTreeMap::<&str, (usize, u64)>::new());
        let (mut instances, mut regions) = (Tally::new(), Tally::new());
        for p in &l {
            if let Some(m) = p.day.get(..7) {
                *days.entry(&p.day).or_default() += 1;
                let m = months.entry(m).or_default();
                *m = (m.0 + 1, m.1 + p.size);
            }
            if let Some(h) = p.taken.get(11..13).and_then(|h| h.parse::<usize>().ok()).filter(|h| *h < 24) {
                s.hours[h] += 1;
            }
            if !p.instance.is_empty() {
                instances.add(p.instance.as_str());
            }
            if !p.region.is_empty() {
                regions.add(p.region.as_str());
            }
            if p.path.to_ascii_lowercase().ends_with(".png") {
                s.png = (s.png.0 + 1, s.png.1 + p.size);
            }
        }
        let own = |t: Tally<&str>| t.most().into_iter().map(|(k, n)| (k.to_owned(), n)).collect();
        (s.instances, s.regions) = (own(instances), own(regions));
        s.days = days.len();
        s.busiest = days.iter().max_by_key(|d| (d.1, d.0)).map(|(d, n)| ((*d).to_owned(), *n));
        s.months = months.into_iter().map(|(m, (n, b))| (m.to_owned(), n, b)).collect();
        s.sessions = l.iter().map(|p| p.session).filter(|s| *s != 0).collect::<HashSet<_>>().len();
        let ten = |c: Vec<Card>| (c.len(), c.into_iter().take(10).collect());
        (s.worlds, s.top_worlds) = ten(self.worlds_in(l.iter().copied()));
        (s.people, s.top_people) = ten(self.people_in(l.iter().copied()));
        s.top_avatars = ten(self.avatars_in(l.iter().copied())).1;
        let mut years: Vec<String> = self.lib.visible().filter_map(|p| p.day.get(..4)).collect::<HashSet<_>>().into_iter().map(str::to_owned).collect();
        years.sort_by(|a, b| b.cmp(a));
        s.years = years;
        s
    }

    /// `now` on this PC's clock; `live` when VRChat is running and writing the latest session.
    /// The photos that stand for a year: favorites first, then the ones with the most people, spread
    /// over days and worlds, and no two alike. yearreview._pick_variety.
    pub fn best_of(&self, year: &str, want: usize) -> Vec<i64> {
        let mut l: Vec<&Photo> = self.lib.visible().filter(|p| !p.video && p.day.starts_with(year) && p.luma.is_none_or(|l| l > 18.0)).collect();
        l.sort_by(|a, b| (b.favorite, b.players.len(), &b.taken).cmp(&(a.favorite, a.players.len(), &a.taken)));
        l.truncate(400);
        let (mut picked, mut days, mut worlds, mut looks) = (Vec::new(), HashSet::new(), HashMap::<&str, usize>::new(), Vec::<u64>::new());
        for a_day_twice in [false, true] {
            for p in &l {
                if picked.len() >= want {
                    return picked;
                }
                let there = worlds.get(p.world_id.as_str()).copied().unwrap_or(0);
                if picked.contains(&p.id) || (!a_day_twice && days.contains(&p.day)) || (there >= 3 && !p.world_id.is_empty()) {
                    continue;
                }
                if let Some(h) = p.dhash {
                    if looks.iter().any(|o| (h ^ o).count_ones() <= 14) {
                        continue;
                    }
                    looks.push(h);
                }
                picked.push(p.id);
                days.insert(&p.day);
                *worlds.entry(&p.world_id).or_default() += 1;
            }
        }
        picked
    }

    /// Every year and its months, the latest first, each with its best photo: a favorite, else the one
    /// with the most stars, else the newest. db.period_summary. The month the year's own photo is from
    /// shows its second best, so that no photo is there twice.
    pub fn years(&self) -> Vec<Period> {
        let mut by_month: BTreeMap<&str, Vec<&Photo>> = BTreeMap::new();
        for p in self.lib.visible().filter(|p| !p.video && p.day.len() == 10) {
            by_month.entry(&p.day[..7]).or_default().push(p);
        }
        let period = |key: &str, l: &[&Photo], not: i64| {
            let best = |l: &mut dyn Iterator<Item = &&Photo>| l.max_by_key(|p| (p.favorite, p.rating, p.taken.clone(), p.id)).map(|p| p.id);
            let cover = best(&mut l.iter().filter(|p| p.id != not)).or_else(|| best(&mut l.iter())).unwrap_or(0);
            Period { key: key.to_owned(), count: l.len(), bytes: l.iter().map(|p| p.size).sum(), cover, months: vec![] }
        };
        let mut by_year: BTreeMap<&str, Vec<&Photo>> = BTreeMap::new();
        for (month, l) in &by_month {
            by_year.entry(&month[..4]).or_default().extend(l);
        }
        by_year.iter().rev().map(|(key, l)| {
            let mut year = period(key, l, 0);
            year.months = by_month.iter().rev().filter(|(m, _)| m.starts_with(key)).map(|(m, l)| period(m, l, year.cover)).collect();
            year
        }).collect()
    }

    /// Days with enough on them to be worth going back to.
    pub fn rich_days(&self) -> Vec<&'a str> {
        let mut n: BTreeMap<&str, usize> = BTreeMap::new();
        for p in self.lib.visible().filter(|p| p.day.len() == 10) {
            *n.entry(&p.day).or_default() += 1;
        }
        n.into_iter().filter(|(_, n)| *n >= 5).map(|(d, _)| d).collect()
    }

    pub fn home(&self, now: &str, live: impl Fn(&str) -> bool) -> Home {
        let today = now.get(..10).unwrap_or_default();
        let worlds = self.worlds();
        let mut lately: Vec<Card> = worlds.iter().filter(|w| w.count >= 3 && w.name != w.key).cloned().collect();
        lately.sort_by(|a, b| b.last.cmp(&a.last));
        lately.truncate(6);

        let mut days: BTreeMap<&str, Vec<&Photo>> = BTreeMap::new();
        for p in self.lib.visible().filter(|p| p.day.len() == 10) {
            days.entry(&p.day).or_default().push(p);
        }
        let year = |d: &str| d.get(..4).and_then(|y| y.parse::<i32>().ok()).unwrap_or(0);
        let memories = days
            .iter()
            .rev()
            .filter(|(d, _)| d[4..] == today[4..] && year(d) < year(today))
            .take(5)
            .map(|(d, l)| Memory {
                day: (*d).to_owned(),
                years: year(today) - year(d),
                count: l.len(),
                cover: l.iter().find(|p| !p.video).map_or(0, |p| p.id),
            })
            .collect();

        let people = self.people();
        let mut first: HashMap<u32, &str> = HashMap::new();
        for p in self.lib.visible() {
            for n in self.others(p) {
                first.entry(n).or_insert(&p.day);
            }
        }
        let mut drifted: Vec<Drifted> = people
            .iter()
            .filter(|c| c.count >= 8)
            .filter_map(|c| {
                let (last, begin) = (day_number(&c.last)?, day_number(first.get(&self.lib.find_name(&c.name)?)?)?);
                let (gone, over) = (day_number(today)? - last, last - begin);
                // a while as well as a gap: eight photos in one week and never again was a night out
                (gone >= 90 && over >= 30).then(|| Drifted { name: c.name.clone(), photos: c.count, gone, over })
            })
            .collect();
        drifted.sort_by(|a, b| b.gone.cmp(&a.gone));
        let drifted_total = drifted.len();
        drifted.truncate(6);
        let mut people = people;
        people.truncate(6);
        Home {
            photos: self.lib.visible().count(),
            bytes: self.lib.visible().map(|p| p.size).sum(),
            days: days.len(),
            worlds: worlds.len(),
            sitting: self.sitting(now, live),
            memories,
            lately,
            people,
            drifted,
            drifted_total,
        }
    }

    /// Not a calendar day: evenings cross midnight. A run of sessions without a break of 90 minutes.
    pub fn sitting(&self, now: &str, live: impl Fn(&str) -> bool) -> Option<Sitting> {
        const BREAK: i64 = 90 * 60_000;
        let mut all: Vec<(i64, i64, &Session)> = self.lib.sessions.iter().filter_map(|s| {
            let a = millis(&s.start)?;
            Some((a, millis(&s.end).unwrap_or(a), s))
        }).collect();
        all.sort_by_key(|s| s.0);
        let mut from = all.len().checked_sub(1)?;
        while from > 0 && all[from].0 - all[from - 1].1 <= BREAK {
            from -= 1;
        }
        let sit = &all[from..];
        let last = sit[sit.len() - 1].2;
        let end = sit.iter().map(|s| s.1).max()?;

        let mut worlds: Vec<(String, String, f64)> = Vec::new();
        let mut minutes = 0.0;
        for (a, b, s) in sit {
            let m = span(*a, *b);
            minutes += m;
            let i = worlds.iter().position(|w| w.0 == s.world_id).unwrap_or_else(|| {
                worlds.push((s.world_id.clone(), String::new(), 0.0));
                worlds.len() - 1
            });
            worlds[i].2 += m;
            if !s.world.is_empty() {
                worlds[i].1.clone_from(&s.world);
            }
        }
        worlds.sort_by(|a, b| b.2.total_cmp(&a.2));

        // one person is one user id, whatever they were called that week; you are you under every name
        let my_ids: HashSet<&str> = sit.iter().flat_map(|s| &s.2.players).filter(|p| self.is_me(&p.name)).filter_map(|p| p.user.as_deref()).collect();
        let mut people: Vec<(String, Mate, i64)> = Vec::new();
        for (_, close, s) in sit {
            for p in &s.players {
                if self.is_me(&p.name) || p.user.as_deref().is_some_and(|u| my_ids.contains(u)) {
                    continue;
                }
                let Some(join) = millis(&p.join) else { continue };
                // no leave time: they stayed longer than you did
                let left = p.leave.as_deref().and_then(millis).unwrap_or(*close);
                let key = p.user.clone().unwrap_or_else(|| format!("name:{}", p.name));
                let i = people.iter().position(|x| x.0 == key).unwrap_or_else(|| {
                    people.push((key, Mate { name: p.name.clone(), ..Default::default() }, join));
                    people.len() - 1
                });
                let (_, m, seen) = &mut people[i];
                m.minutes += span(join, left);
                if join >= *seen {
                    (*seen, m.name) = (join, p.name.clone());
                }
                m.present |= s.id == last.id && p.leave.is_none();
            }
        }
        let people_total = people.len();
        people.sort_by(|a, b| b.1.minutes.total_cmp(&a.1.minutes));
        let mut extra = 0;
        let mut at = 0;
        people.retain(|x| {
            at += 1;
            at <= 8 || (x.1.present && { extra += 1; extra <= 8 })
        });
        for (key, m, _) in &mut people {
            // by id first: a friend photographed under an older name
            let by_name = || self.lib.find_name(&m.name).filter(|n| self.lib.visible().any(|p| p.players.contains(n)));
            m.photo_name = self.lib.known_as.get(key.as_str()).copied().or_else(by_name).map(|n| self.name(n).to_owned()).unwrap_or_default();
        }

        let is_live = live(&last.file);
        let to = if is_live { end.max(millis(now).unwrap_or(end)) } else { end } + 600_000;
        let ids_of: HashSet<i64> = sit.iter().map(|s| s.2.id).collect();
        let start = sit[0].0;
        let ids = self.lib.visible().filter(|p| !p.video && (ids_of.contains(&p.session) || millis(&p.taken).is_some_and(|t| t >= start && t <= to))).map(|p| p.id).collect();
        let worn = self.lib.worn.iter().filter(|w| self.is_me(&w.1)).filter_map(|w| Some((millis(&w.0)?, &w.2))).filter(|w| w.0 >= start && w.0 <= to).max_by_key(|w| w.0);
        Some(Sitting {
            start: sit[0].2.start.clone(),
            end: sit.iter().max_by_key(|s| s.1)?.2.end.clone(),
            minutes,
            world: last.world.clone(),
            instance: last.instance.clone(),
            file: if is_live { last.file.clone() } else { String::new() },
            worlds,
            people: people.into_iter().map(|p| p.1).collect(),
            people_total,
            ids,
            avatar: worn.map(|w| w.1.clone()).unwrap_or_default(),
        })
    }

    pub fn cleanup(&self, what: &str) -> Vec<Group> {
        let group = |kind, l: &[&Photo]| Group {
            kind,
            ids: l.iter().map(|p| p.id).collect(),
            taken: l[0].taken.clone(),
            bytes: l.iter().map(|p| p.size).sum(),
            spare: l[1..].iter().map(|p| p.size).sum(),
        };
        let mut photos: Vec<&Photo> = self.lib.visible().collect();
        match what {
            "dark" => {
                photos.retain(|p| p.luma.is_some_and(|l| l <= 8.0));
                photos.reverse();
                if photos.is_empty() { vec![] } else { vec![group("dark", &photos)] }
            }
            "large" => {
                photos.retain(|p| !p.video && p.size >= 4 << 20);
                photos.sort_by_key(|p| std::cmp::Reverse(p.size));
                photos.truncate(200);
                if photos.is_empty() { vec![] } else { vec![group("large", &photos)] }
            }
            "bursts" => {
                photos.retain(|p| !p.video);
                let mut out = Vec::new();
                let (mut run, mut last) = (Vec::new(), None::<i64>);
                for p in photos {
                    let t = millis(&p.taken);
                    if !matches!((last, t), (Some(a), Some(b)) if b - a <= 2500) {
                        run.clear();
                    }
                    run.push(p);
                    last = t;
                    // a run is written down while it grows
                    if run.len() == 3 {
                        out.push(run.clone());
                    } else if run.len() > 3 {
                        out.last_mut().unwrap().push(p);
                    }
                }
                out.iter().map(|g: &Vec<&Photo>| group("burst", g)).collect()
            }
            _ => self.doubles().iter().map(|g| group("double", g)).collect(),
        }
    }

    /// Nearly the same picture anywhere in the library. Around a seed and not chained: A like B and B like
    /// C does not make A like C, and these are offered for deletion.
    fn doubles(&self) -> Vec<Vec<&'a Photo>> {
        const BITS: u32 = 3;
        const LIGHT: f64 = 7.0;
        let items: Vec<&Photo> = self.lib.visible().filter(|p| p.dhash.is_some_and(|h| h != 0 && h != u64::MAX)).collect();
        let hash = |i: usize| items[i].dhash.unwrap_or_default();
        // four pieces of 16 bits: with at most 3 bits different one of them is the same
        let mut slot: HashMap<(usize, u16), usize> = HashMap::new();
        let mut buckets: Vec<Vec<usize>> = Vec::new();
        for i in 0..items.len() {
            for c in 0..4 {
                let b = *slot.entry((c, (hash(i) >> (16 * c)) as u16)).or_insert_with(|| {
                    buckets.push(Vec::new());
                    buckets.len() - 1
                });
                buckets[b].push(i);
            }
        }
        let mut near: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
        let mut order = Vec::new();
        for m in buckets.iter().filter(|m| (2..=400).contains(&m.len())) {
            for (k, &i) in m.iter().enumerate() {
                for &j in &m[k + 1..] {
                    let light = items[i].luma.zip(items[j].luma).is_none_or(|(a, b)| (a - b).abs() <= LIGHT);
                    if (hash(i) ^ hash(j)).count_ones() > BITS || !light || near[i].contains(&j) {
                        continue;
                    }
                    for (a, b) in [(i, j), (j, i)] {
                        if near[a].is_empty() {
                            order.push(a);
                        }
                        near[a].push(b);
                    }
                }
            }
        }
        order.sort_by_key(|&i| std::cmp::Reverse(near[i].len()));
        let mut taken = HashSet::new();
        let mut out: Vec<Vec<&Photo>> = Vec::new();
        for seed in order {
            if taken.contains(&seed) {
                continue;
            }
            let mut g: Vec<usize> = near[seed].iter().copied().filter(|j| !taken.contains(j)).collect();
            if g.is_empty() {
                continue;
            }
            g.push(seed);
            taken.extend(g.iter().copied());
            let mut g: Vec<&Photo> = g.into_iter().map(|i| items[i]).collect();
            // the one to keep comes first: a favorite, else the biggest file
            g.sort_by(|a, b| b.favorite.cmp(&a.favorite).then(b.size.cmp(&a.size)).then_with(|| a.taken.cmp(&b.taken)));
            out.push(g);
        }
        out.sort_by_key(|g| std::cmp::Reverse(g[1..].iter().map(|p| p.size).sum::<u64>()));
        out
    }
}
