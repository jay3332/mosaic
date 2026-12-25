//! How long it takes until it is told. Only on the branch for trials.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

use mosaic_watch::{Heard, Listener, Place};

fn is_code(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "mos")
}

#[test]
fn latency() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    let folder = std::env::temp_dir().join("mosaic latency");
    let _ = fs::remove_dir_all(&folder);
    for i in 0..1000 {
        fs::create_dir_all(folder.join(format!("src/f{}", i % 40))).unwrap();
        fs::write(folder.join(format!("src/f{}/n{i}.mos", i % 40)), "one").unwrap();
    }
    fs::write(folder.join("mosaic.toml"), "one").unwrap();
    let folder = fs::canonicalize(folder).unwrap();
    let mut listener = Listener::new();
    let place = |name: &str| Place {
        path: folder.join(name),
        counts: is_code,
    };
    let start = Instant::now();
    listener.follow(vec![place("mosaic.toml"), place("src")]);
    let mut out = std::io::stderr();
    writeln!(out, "LATENCY follow {:?}", start.elapsed()).unwrap();
    while listener.wait(Some(Duration::from_millis(500))) != Heard::Nothing {}
    for (name, file, is_replaced) in [
        ("in place", "src/f1/n1.mos", false),
        ("replaced", "src/f1/n1.mos", true),
        ("mosaic.toml in place", "mosaic.toml", false),
        ("mosaic.toml replaced", "mosaic.toml", true),
    ] {
        let (mut times, mut more, mut wide) = (Vec::new(), 0, 0);
        for turn in 0..25u64 {
            thread::sleep(Duration::from_millis(50 + turn * 37 % 100));
            let start = Instant::now();
            if is_replaced {
                fs::write(folder.join("src/.new"), format!("{turn}")).unwrap();
                fs::rename(folder.join("src/.new"), folder.join(file)).unwrap();
            } else {
                fs::write(folder.join(file), format!("{turn}")).unwrap();
            }
            let heard = listener.wait(Some(Duration::from_secs(5)));
            times.push(start.elapsed());
            wide += usize::from(heard != Heard::At(vec![folder.join(file)]));
            while listener.wait(Some(Duration::from_millis(300))) != Heard::Nothing {
                more += 1;
            }
        }
        times.sort();
        writeln!(
            out,
            "LATENCY {name}: {:?} ({:?} to {:?}), {more} told later, {wide} told wider",
            times[times.len() / 2],
            times[0],
            times[times.len() - 1]
        )
        .unwrap();
    }
    let _ = fs::remove_dir_all(&folder);
}
