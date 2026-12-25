//! Trees, diagnostics and fixes for small sources, compared with reviewed files in `tests/golden`.

mod common;

use common::{apply_fixes, check_invariants, golden, parse_text, show_diagnostics};
use mosaic_base::FixStatus;
use mosaic_syntax::tree::Tree;

/// Mistakes that are easily misunderstood, with what `mosaic fix` makes of them: it asks nobody, so what comes out
/// must still say what was meant.
#[test]
fn certain() {
    golden("certain.txt", |source| {
        let parsed = parse_text(source);
        if let Err(error) = check_invariants(source, &parsed) {
            return format!("BROKEN {error}");
        }
        let mut out = show_diagnostics(source, &parsed.diagnostics);
        let mut diagnostics = parsed.diagnostics;
        for d in &mut diagnostics {
            d.fixes.retain(|f| f.status == FixStatus::Certain);
        }
        let fixed = apply_fixes(source, &diagnostics);
        if fixed != source {
            out.push_str(&format!("---\n{fixed}\n"));
            out.push_str(&show_diagnostics(&fixed, &parse_text(&fixed).diagnostics));
        }
        out
    });
}

/// Correct sources give these trees and no diagnostics.
#[test]
fn trees() {
    golden("trees.txt", |source| {
        let parsed = parse_text(source);
        check_invariants(source, &parsed).unwrap();
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}\n{}",
            show_diagnostics(source, &parsed.diagnostics)
        );
        Tree::from(&parsed.module).to_string()
    });
}

/// Unfinished code, as while typing, gives a useful tree and one diagnostic for each thing that is missing.
#[test]
fn unfinished() {
    golden("unfinished.txt", |source| {
        let parsed = parse_text(source);
        check_invariants(source, &parsed).unwrap();
        format!(
            "{}\n{}",
            Tree::from(&parsed.module),
            show_diagnostics(source, &parsed.diagnostics)
        )
    });
}

/// Habits from other languages and other mistakes. When every diagnostic of a case has a fix, applying them gives a
/// file without any.
#[test]
fn mistakes() {
    golden("mistakes.txt", |source| {
        let parsed = parse_text(source);
        if let Err(error) = check_invariants(source, &parsed) {
            return format!("BROKEN {error}");
        }
        let mut out = show_diagnostics(source, &parsed.diagnostics);
        if out.is_empty() {
            return "fine".to_owned();
        }
        if parsed.diagnostics.iter().all(|d| !d.fixes.is_empty()) {
            let fixed = apply_fixes(source, &parsed.diagnostics);
            let again = parse_text(&fixed);
            out.push_str(&format!("---\n{fixed}\n"));
            if !again.diagnostics.is_empty() {
                out.push_str("--- LEFT\n");
                out.push_str(&show_diagnostics(&fixed, &again.diagnostics));
            }
        }
        out
    });
    let path = common::root().join("crates/mosaic_syntax/tests/golden/mistakes.txt");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains("--- LEFT"), "some fixes don't fix");
    assert!(!text.contains("\nBROKEN"), "some trees are broken");
}
