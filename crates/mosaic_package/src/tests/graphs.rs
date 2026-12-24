//! Programs with many packages, or with ones that are made to be hard.

use std::thread;
use std::time::{Duration, Instant};

use super::changes::texts;
use super::stores::Folder;
use crate::Packages;

impl Folder {
    /// Packages `p0`, `p1` and so on, each with paths to others.
    fn chain(&self, count: usize, to: impl Fn(usize) -> Vec<usize>) {
        for at in 0..count {
            let mut text = format!("name = \"p{at}\"\nversion = \"1.0.0\"\n[dependencies]\n");
            for other in to(at) {
                text += &format!("p{other} = {{ path = \"../p{other}\" }}\n");
            }
            self.write(&format!("p{at}/mosaic.toml"), &text);
        }
    }

    fn packages(&self, name: &str) -> Packages {
        self.resolver().packages(&self.at(name), &mut texts())
    }
}

/// Each way back is a circle, so there are more of them than of anything else, and one is enough to know.
#[test]
fn packages_that_all_depend_on_each_other() {
    let folder = Folder::new("circles");
    folder.chain(120, |at| (0..120).filter(|other| *other != at).collect());
    let start = Instant::now();
    let found = folder.packages("p0");
    assert!(start.elapsed() < Duration::from_secs(20));
    let errors = &found.diagnostics;
    assert!((1..=10).contains(&errors.len()), "{}", errors.len());
    for error in errors {
        assert_eq!(error.code, "package.cycle");
        let notes: usize = error.notes.iter().map(String::len).sum();
        assert!(notes < 1000, "{notes}");
    }
}

/// The language server finds packages in a thread with a small stack.
#[test]
fn a_long_chain_of_packages() {
    let folder = Folder::new("chain");
    folder.chain(3000, |at| vec![(at + 1).min(2999)]);
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(512 << 10);
        let found = thread.spawn_scoped(scope, || folder.packages("p0"));
        let found = found.unwrap().join().unwrap();
        assert_eq!(found.list.len(), 3000);
        assert_eq!(found.diagnostics.len(), 1);
        let names = found.list.iter().map(|one| one.manifest.name.clone());
        assert!(names.eq((0..3000).map(|at| format!("p{at}"))));
    });
}
