//! Somebody does random things with files, and whoever looks only where it was told knows the same as somebody who looks at everything.

use std::collections::BTreeMap;

use super::*;

/// What is in the files that count, by their paths.
type Known = BTreeMap<PathBuf, Vec<u8>>;

/// Random numbers that are the same each time.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }
}

/// Looks at a file, or at everything below a folder, as the tools of Mosaic do it.
fn look(path: &Path, known: &mut Known) {
    known.retain(|file, _| !file.starts_with(path));
    let Ok(about) = fs::metadata(path) else {
        return;
    };
    if about.is_file() {
        if let Ok(text) = fs::read(path) {
            known.insert(path.to_owned(), text);
        }
        return;
    }
    // Links to folders aren't followed.
    if fs::symlink_metadata(path).is_ok_and(|about| about.is_symlink()) {
        return;
    }
    for entry in fs::read_dir(path).into_iter().flatten().flatten() {
        let path = entry.path();
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_hidden(&entry.file_name()) && (is_folder || is_code(&path)) {
            look(&path, known);
        }
    }
}

/// All paths that can be there. A few names are enough for things to happen to the same ones again and again.
fn some_path(random: &mut Random) -> String {
    let mut path = ["src", "src", "src", "src", "else"][random.below(5)].to_owned();
    for _ in 0..random.below(3) {
        path += ["/one", "/two", "/three"][random.below(3)];
    }
    path
}

fn some_file(random: &mut Random) -> String {
    let names = [
        "a.mos",
        "b.mos",
        "c.mos",
        "d.mos",
        "note.txt",
        ".hidden.mos",
    ];
    format!("{}/{}", some_path(random), names[random.below(names.len())])
}

/// Does one thing. If it can't be done, nothing happens.
fn act(folder: &Folder, random: &mut Random, turn: usize) -> String {
    let (one, other) = (some_file(random), some_file(random));
    let (from, to) = (some_path(random), some_path(random));
    let text = format!("text {turn}");
    let write = |path: &str, text: &str| {
        let path = folder.at(path);
        let _ = fs::create_dir_all(path.parent().unwrap());
        let _ = fs::write(path, text);
    };
    match random.below(14) {
        0..4 => {
            write(&one, &text);
            format!("write {one}")
        }
        4 => {
            write(&one, "");
            format!("empty {one}")
        }
        5 => {
            write("else/.new", &text);
            let _ = fs::create_dir_all(folder.at(&one).parent().unwrap());
            let _ = fs::rename(folder.at("else/.new"), folder.at(&one));
            format!("replace {one}")
        }
        6 => {
            let _ = fs::remove_file(folder.at(&one));
            format!("delete {one}")
        }
        7 => {
            let _ = fs::rename(folder.at(&one), folder.at(&other));
            format!("rename {one} to {other}")
        }
        8 | 9 if from.contains('/') && to.contains('/') => {
            let _ = fs::rename(folder.at(&from), folder.at(&to));
            format!("rename {from} to {to}")
        }
        10 if from != "else" => {
            let _ = fs::remove_dir_all(folder.at(&from));
            format!("delete {from}")
        }
        11 | 12 if cfg!(unix) => {
            let _ = fs::remove_file(folder.at(&one));
            let _ = fs::create_dir_all(folder.at(&one).parent().unwrap());
            #[cfg(unix)]
            let _ = std::os::unix::fs::symlink(folder.at(&other), folder.at(&one));
            format!("link {one} to {other}")
        }
        _ => {
            write(&one, &text);
            write(&other, &text);
            format!("write {one} and {other}")
        }
    }
}

fn run(seed: u64, turns: usize) {
    let folder = Folder::new(&["src/a.mos", "src/one/b.mos", "else/c.mos"]);
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut listener = Listener::new();
    listener.follow(folder.places(&["src", "else/one/a.mos"]));
    let places = [folder.at("src"), folder.at("else/one/a.mos")];
    let mut known = Known::new();
    places.iter().for_each(|place| look(place, &mut known));
    let mut done = Vec::new();
    for turn in 0..turns {
        for _ in 0..=random.below(5) {
            done.push(act(&folder, &mut random, turn));
        }
        // A message may still be on its way when everything is quiet for the first time.
        let start = Instant::now();
        loop {
            let limit = Duration::from_millis(if cfg!(target_os = "linux") { 1 } else { 100 });
            match listener.wait(Some(limit)) {
                Heard::At(told) => told.iter().for_each(|place| look(place, &mut known)),
                Heard::Anywhere => places.iter().for_each(|place| look(place, &mut known)),
                Heard::Nothing => {
                    let mut all = Known::new();
                    places.iter().for_each(|place| look(place, &mut all));
                    if all == known {
                        break;
                    }
                    let last = &done[done.len().saturating_sub(12)..];
                    assert!(
                        start.elapsed() < Duration::from_secs(5),
                        "seed {seed}, turn {turn}: after {last:#?}\nit knows {known:#?}\nbut there is {all:#?}"
                    );
                }
            }
        }
    }
    assert!(listener.hears_all());
}

#[test]
fn whoever_looks_where_it_is_told_knows_everything() {
    let turns = if cfg!(target_os = "linux") { 150 } else { 40 };
    let more = std::env::var("MOSAIC_RANDOM")
        .ok()
        .and_then(|n| n.parse().ok());
    thread::scope(|scope| {
        for seed in 0..more.unwrap_or(4) {
            scope.spawn(move || run(seed, turns));
        }
    });
}
