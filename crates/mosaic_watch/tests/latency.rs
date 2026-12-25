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
                let new = folder.join(file).with_file_name(".new");
                fs::write(&new, format!("{turn}")).unwrap();
                fs::rename(&new, folder.join(file)).unwrap();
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

/// Each file is a place of its own, as pictures are that a program names.
#[test]
fn single_files() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    let folder = std::env::temp_dir().join(format!("mosaic single {}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let count = 1000;
    let name = |i: usize| format!("pictures/f{}/n{i}.svg", i % 10);
    for i in 0..count {
        fs::create_dir_all(folder.join(format!("pictures/f{}", i % 10))).unwrap();
        fs::write(folder.join(name(i)), "one").unwrap();
    }
    let folder = fs::canonicalize(folder).unwrap();
    let mut listener = Listener::new();
    let places = (0..count).map(|i| Place {
        path: folder.join(name(i)),
        counts: is_code,
    });
    let places: Vec<Place> = places.collect();
    let mut out = std::io::stderr();
    for turn in ["first", "again"] {
        let start = Instant::now();
        listener.follow(places.clone());
        writeln!(
            out,
            "LATENCY {count} single files, follow {turn}: {:?}, hears all: {}",
            start.elapsed(),
            listener.hears_all()
        )
        .unwrap();
    }
    while listener.wait(Some(Duration::from_millis(500))) != Heard::Nothing {}
    let (mut times, mut missed, mut wide) = (Vec::new(), 0, 0);
    for turn in 0..25usize {
        let file = folder.join(name(turn * 37 % count));
        let start = Instant::now();
        fs::write(&file, format!("{turn}")).unwrap();
        let heard = listener.wait(Some(Duration::from_secs(5)));
        times.push(start.elapsed());
        missed += usize::from(heard == Heard::Nothing);
        wide += usize::from(heard != Heard::At(vec![file]));
        while listener.wait(Some(Duration::from_millis(300))) != Heard::Nothing {}
    }
    times.sort();
    writeln!(
        out,
        "LATENCY {count} single files: {:?} ({:?} to {:?}), {missed} missed, {wide} told wider",
        times[12], times[0], times[24]
    )
    .unwrap();
    let _ = fs::remove_dir_all(&folder);
}

/// In a container: files that are in a layer below, and are copied when somebody writes to them.
#[test]
fn a_layer_below() {
    let Some(folder) = std::env::var_os("MOSAIC_LAYER") else {
        return;
    };
    let folder = fs::canonicalize(folder).unwrap();
    let mut listener = Listener::new();
    let place = |name: &str| Place {
        path: folder.join(name),
        counts: is_code,
    };
    listener.follow(vec![place("mosaic.toml"), place("src")]);
    let mut out = std::io::stderr();
    writeln!(out, "LAYER hears all: {}", listener.hears_all()).unwrap();
    let mut hear = |what: &str, act: &dyn Fn(), expected: &[&str]| {
        while listener.wait(Some(Duration::from_millis(200))) != Heard::Nothing {}
        let start = Instant::now();
        act();
        let heard = listener.wait(Some(Duration::from_secs(5)));
        let expected: Vec<_> = expected.iter().map(|name| folder.join(name)).collect();
        writeln!(out, "LAYER {what}: {:?} after {:?}", heard, start.elapsed()).unwrap();
        assert_eq!(heard, Heard::At(expected), "{what}");
    };
    let at = |name: &str| folder.join(name);
    hear(
        "in place",
        &|| fs::write(at("src/a.mos"), "two").unwrap(),
        &["src/a.mos"],
    );
    hear(
        "in place again",
        &|| fs::write(at("src/a.mos"), "three").unwrap(),
        &["src/a.mos"],
    );
    hear(
        "in place, deeper",
        &|| fs::write(at("src/deep/b.mos"), "two").unwrap(),
        &["src/deep/b.mos"],
    );
    hear(
        "the manifest",
        &|| fs::write(at("mosaic.toml"), "two").unwrap(),
        &["mosaic.toml"],
    );
    hear(
        "replaced",
        &|| {
            fs::write(at("src/deep/.new"), "three").unwrap();
            fs::rename(at("src/deep/.new"), at("src/deep/b.mos")).unwrap();
        },
        &["src/deep/b.mos"],
    );
    hear(
        "deleted",
        &|| fs::remove_file(at("src/c.mos")).unwrap(),
        &["src/c.mos"],
    );
    hear(
        "new",
        &|| fs::write(at("src/deep/d.mos"), "one").unwrap(),
        &["src/deep/d.mos"],
    );
    fs::write(at("src/other/e.mos"), "two").unwrap();
    hear(
        "a folder is deleted",
        &|| fs::remove_dir_all(at("src/other")).unwrap(),
        &["src/other", "src/other/e.mos"],
    );
}
