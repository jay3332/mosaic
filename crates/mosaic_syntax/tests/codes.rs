//! The list of codes is complete and has nothing that is no longer used.

use std::collections::BTreeSet;
use std::path::Path;

use mosaic_syntax::codes::{CODES, explain};

/// Adds every string that looks like a code in the Rust files under `folder`.
fn collect(folder: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("codes.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for part in text.split('"') {
                let name = part
                    .strip_prefix("syntax.")
                    .or_else(|| part.strip_prefix("naming."))
                    .or_else(|| part.strip_prefix("annotation."))
                    .or_else(|| part.strip_prefix("operator."));
                if name.is_some_and(|n| n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')) {
                    found.insert(part.to_owned());
                }
            }
        }
    }
}

#[test]
fn complete() {
    let mut used = BTreeSet::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut used,
    );
    let listed: BTreeSet<String> = CODES.iter().map(|(c, _)| (*c).to_owned()).collect();
    assert_eq!(used, listed);
}

#[test]
fn sorted() {
    assert!(CODES.is_sorted_by(|a, b| a.0 < b.0));
    assert!(explain("syntax.unclosed").is_some());
    assert!(explain("syntax.nothing").is_none());
}
