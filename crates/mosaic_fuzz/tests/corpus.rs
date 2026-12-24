//! The programs that once showed a mistake.
#![cfg(feature = "interp")]

use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::compare::corpus::{folder, programs};

#[test]
fn old_mistakes_stay_away() {
    on_large_stack(|| {
        let mut wrong = String::new();
        for (path, entry) in programs(&folder()).expect("the files can be read") {
            for finding in entry.findings() {
                wrong.push_str(&format!(
                    "{}: {}\n{}\n",
                    path.display(),
                    finding.kind,
                    finding.detail
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    });
}

/// Mistakes that are known and not corrected yet. This test only makes sure that the files can be
/// read; `mosaic-fuzz corpus` with their folder says which are right by now and belong with the
/// others.
#[test]
fn known_mistakes_are_written_down() {
    programs(&folder().join("open")).expect("the files can be read");
}
