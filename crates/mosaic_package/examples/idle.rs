//! How long it takes to find out that nothing has to be done: `cargo run --release --example idle -- <package>`.
//!
//! The versions have to be in the store already, so the first round may fetch them and doesn't count.

use std::path::Path;
use std::time::Instant;

use mosaic_base::{FileId, SourceMap};
use mosaic_package::{Resolver, Sources, Store, canonical, default_cache};

struct Texts(SourceMap);

impl Sources for Texts {
    fn add(&mut self, _: &Path, shown: &str, text: &str) -> FileId {
        self.0.add(shown, text)
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let folder = canonical(Path::new(&path)).expect("the folder of a package");
    let resolver = Resolver {
        store: Store {
            cache: default_cache(),
            offline: false,
            files: None,
        },
        save_lock: true,
    };
    let mut times: Vec<f64> = Vec::new();
    let mut count = 0;
    for _ in 0..201 {
        let start = Instant::now();
        let found = resolver.packages(&folder, &mut Texts(SourceMap::new()));
        times.push(start.elapsed().as_secs_f64() * 1e3);
        for error in &found.diagnostics {
            eprintln!("{}: {}", error.code, error.message);
        }
        count = found.list.len();
    }
    let mut later = times.split_off(1);
    later.sort_by(f64::total_cmp);
    println!(
        "{count} packages: {:.3} ms at best, {:.3} ms in the middle, {:.1} ms the first time",
        later[0], later[100], times[0]
    );
}
