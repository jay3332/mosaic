//! The programs that once showed a mistake.
#![cfg(feature = "interp")]

use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::compare::corpus::{folder, programs};
use mosaic_fuzz::compare::parts::Parts;

#[test]
fn old_mistakes_stay_away() {
    on_large_stack(|| {
        #[cfg_attr(
            not(any(feature = "js", feature = "c")),
            allow(unused_mut, reason = "this build has no generators")
        )]
        let mut parts = Parts::default();
        #[cfg(feature = "js")]
        for is_dev in [false, true] {
            use mosaic_fuzz::compare::{js::JavaScript, page::Page};
            parts = parts.with(JavaScript::new(is_dev).expect("Node.js is there"));
            parts = parts.with(Page::new(is_dev).expect("Node.js is there"));
        }
        #[cfg(feature = "c")]
        {
            use mosaic_fuzz::compare::c::{C, Way};
            use mosaic_fuzz::compare::native::{self, Native};
            parts = parts.with(C::new(Way::Checked).expect("clang is there"));
            // The other one takes no programs with views.
            let mut ways = native::Way::ALL.into_iter();
            let way = ways.find(|way| way.name == "native").expect("it is one");
            parts = parts.with(Native::new(way).expect("clang is there"));
        }
        let mut wrong = String::new();
        for (path, entry) in programs(&folder()).expect("the files can be read") {
            for finding in entry.findings(&mut parts) {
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
    let open = folder().join("open");
    // Git has no folder without files, so there is none when nothing is open.
    if open.is_dir() {
        programs(&open).expect("the files can be read");
    }
}
