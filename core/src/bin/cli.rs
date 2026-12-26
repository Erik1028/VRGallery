//! The core without a window, for checking it against the Python app (tools/parity.py).
//!
//!   vrg-cli <library folder> queries < one JSON filter per line   -> one JSON list of ids per line
//!   vrg-cli <library folder> thumbs                               -> how many thumbnails are found by name
//!   vrg-cli <library folder> scan                                 -> what the disk adds and takes away
//!   vrg-cli <library folder> meta                                 -> per photo, what its file says
//!   vrg-cli <library folder> sigs                                 -> are our colour fingerprints the stored ones?
//!   vrg-cli <library folder> pages <now, 2026-12-26T05:40:00>     -> everything the pages show, as JSON
//!   vrg-cli <library folder> jpg <file.png> <quality>            -> makes a JPG beside it; the PNG stays
//!   vrg-cli <library folder> index [folder with logs]             -> one pass of the indexer. WRITES into that library

use std::{io::BufRead, path::Path, time::Instant};
use vrg_core::{convert, index::{self, Indexer}, log, meta, scan, thumbs::Thumbs, Filter, Library, Pages, Settings, Writer};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, what, more @ ..] = args.as_slice() else {
        eprintln!("vrg-cli <library folder> queries|thumbs|scan|meta|sigs|pages|jpg|index");
        std::process::exit(2);
    };
    let dir = Path::new(dir);
    let t = Instant::now();
    let mut lib = Library::load(dir).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    eprintln!("{} photos, {} names in {:.0?}", lib.visible().count(), lib.names.len(), t.elapsed());
    let t = Instant::now();
    match what.as_str() {
        "queries" => {
            for line in std::io::stdin().lock().lines() {
                let f: Filter = serde_json::from_str(&line.unwrap()).unwrap();
                let ids: Vec<i64> = lib.query(&f).iter().map(|p| p.id).collect();
                println!("{}", serde_json::to_string(&ids).unwrap());
            }
        }
        "thumbs" => {
            let thumbs = Thumbs::new(dir);
            let (mut have, mut lack, mut made) = (0, 0, 0);
            for p in lib.visible().filter(|p| !p.video) {
                if thumbs.on_disk(p).is_file() {
                    have += 1;
                } else {
                    lack += 1;
                    made += usize::from(thumbs.get(p).is_some());
                }
            }
            println!("{have} found, {lack} not, {made} of those made here");
        }
        "scan" => {
            let before = lib.visible().count();
            let found = scan::walk(&Settings::load(dir).folders);
            eprintln!("walked {} files in {:.0?}", found.files.len(), t.elapsed());
            scan::Fresh::default().apply(&mut lib, &found);
            let new: Vec<_> = lib.visible().filter(|p| p.id < 0).collect();
            println!("the Python app is {}", if index::other_app(dir) { "open" } else { "not open" });
            println!("{before} in the library, {} shown, {} new on disk", lib.visible().count(), new.len());
            for p in new.iter().take(5) {
                println!("  {} | {} | {} | {} people", p.taken, p.world, p.instance, p.players.len());
            }
        }
        "meta" => {
            for p in lib.visible().filter(|p| !p.video) {
                let m = meta::read(Path::new(&p.path));
                println!("{}", serde_json::json!([p.id, m.source, m.world_id, m.world, m.instance, m.region, m.author, m.players, m.width, m.height, meta::shot_time(&p.name)]));
            }
        }
        "sigs" => sigs(dir, &lib),
        "jpg" => {
            let m = convert::to_jpg(Path::new(&more[0]), more[1].parse().unwrap()).unwrap();
            println!("{} {} {}", m.size, t.elapsed().as_millis(), m.path.display());
        }
        "index" => {
            let (edit, settings) = (Writer::new(dir), Settings::load(dir));
            let logs = more.first().map_or_else(log::folder, Into::into);
            let mut ix = Indexer::new(dir, &logs, &edit);
            for turn in 1..=2 {
                let (t, look) = (Instant::now(), scan::walk(&settings.folders));
                let said = std::sync::Mutex::new((String::new(), Instant::now()));
                let r = ix.pass(&settings, &look, &|what, _, _| {
                    let mut s = said.lock().unwrap();
                    if s.0 != what {
                        eprintln!("   {:>6.1} s  {what}", t.elapsed().as_secs_f32());
                        *s = (what.into(), Instant::now());
                    }
                });
                println!("pass {turn}: {r:?} in {:.1} s", t.elapsed().as_secs_f32());
            }
        }
        "pages" => {
            let me = Settings::load(dir).self_names;
            let g = Pages::new(&lib, &me);
            let clean: Vec<_> = ["dark", "bursts", "doubles", "large"].iter().map(|w| g.cleanup(w)).collect();
            let people: Vec<_> = g.people().iter().take(25).filter_map(|c| g.person(&c.name)).collect();
            let years: Vec<_> = [""].into_iter().map(str::to_owned).chain(g.stats("").years).map(|y| g.stats(&y)).collect();
            let all = serde_json::json!({"worlds": g.worlds(), "people": g.people(), "avatars": g.avatars(), "moments": g.moments(), "visits": g.visits(),
                "best": g.stats("").years.iter().map(|y| g.best_of(y, 9)).collect::<Vec<_>>(), "stats": years, "years": g.years(), "persons": people, "clean": clean, "home": g.home(more.first().map_or("", String::as_str), |_| false)});
            println!("{all}");
        }
        _ => eprintln!("queries, thumbs, scan, meta, sigs, pages or index"),
    }
    eprintln!("{what} in {:.0?}", t.elapsed());
}

/// Every named box again, from the photo: how far from the stored fingerprint, and whose name it finds
/// when its own photo is left out.
fn sigs(dir: &Path, lib: &Library) {
    use std::{collections::HashMap, sync::Mutex};
    use vrg_core::sig;
    let stored = Writer::new(dir).signatures().unwrap();
    let all: Vec<&Vec<u8>> = stored.values().flatten().collect();
    let todo: Vec<_> = lib.visible().filter(|p| !p.video && !p.tags.is_empty()).collect();
    let (next, out) = (std::sync::atomic::AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| while let Some(p) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let Ok(img) = image::open(&p.path) else { continue };
                let img = img.to_rgb8();
                for (n, f) in p.tags.iter().zip(&p.frames) {
                    let Some(ours) = sig::signature(&img, *f) else { continue };
                    let name = lib.names[*n as usize].as_str();
                    let Some(own) = stored.get(name).and_then(|l| l.iter().min_by_key(|s| sig::distance(&ours, s))) else { continue };
                    let nearest_other = all.iter().filter(|s| ***s != *own).map(|s| sig::distance(&ours, s)).min().unwrap_or(0);
                    let rest: HashMap<&str, Vec<Vec<u8>>> = stored.iter().map(|(k, l)| (k.as_str(), l.iter().filter(|s| *s != own).cloned().collect())).collect();
                    let there: Vec<&str> = p.players.iter().map(|&n| lib.names[n as usize].as_str()).collect();
                    let guess = sig::suggest(&ours, rest.iter().filter(|(k, l)| !l.is_empty() && (there.is_empty() || there.contains(k))).map(|(k, l)| (*k, l)));
                    out.lock().unwrap().push((sig::distance(&ours, own), nearest_other, guess.map(|(g, sure)| (g == name, sure))));
                }
            });
        }
    });
    let mut l = out.into_inner().unwrap();
    l.sort_by_key(|x| x.0);
    let n = l.len().max(1);
    println!("{} boxes; distance to their own stored fingerprint: median {}, 95% {}, worst {}", l.len(), l[n / 2].0, l[n * 95 / 100].0, l[n - 1].0);
    let mut others: Vec<u32> = l.iter().map(|x| x.1).collect();
    others.sort();
    println!("distance to the nearest other one: median {}", others[n / 2]);
    let sure = l.iter().filter(|x| x.2.is_some_and(|g| g.1)).count();
    let right = l.iter().filter(|x| x.2 == Some((true, true))).count();
    println!("speaks for {:.0}% of them and is right {:.0}% of the time", 100.0 * sure as f64 / n as f64, 100.0 * right as f64 / sure.max(1) as f64);
}
