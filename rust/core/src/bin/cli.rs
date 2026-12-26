//! The core without a window, for checking it against the Python app (tools/parity.py).
//!
//!   vrg-cli <library folder> queries < one JSON filter per line   -> one JSON list of ids per line
//!   vrg-cli <library folder> thumbs                               -> how many thumbnails are found by name
//!   vrg-cli <library folder> scan                                 -> what the disk adds and takes away
//!   vrg-cli <library folder> meta                                 -> per photo, what its file says

use std::{io::BufRead, path::Path, time::Instant};
use vrg_core::{library::Settings, meta, scan, thumbs::Thumbs, Filter, Library};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, what] = args.as_slice() else {
        eprintln!("vrg-cli <library folder> queries|thumbs|scan|meta");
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
        _ => eprintln!("queries, thumbs, scan or meta"),
    }
    eprintln!("{what} in {:.0?}", t.elapsed());
}
