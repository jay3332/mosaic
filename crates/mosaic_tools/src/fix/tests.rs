use std::fs;

use super::*;
use crate::testing::TestFolder;

fn fix_text(text: &str, likely: bool) -> (Fixes, String) {
    let folder = TestFolder::package(text);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let fixes = fix(&mut workspace, likely).unwrap();
    // The workspace knows what is in the file now.
    let main = workspace.file_at(&folder.join("src/main.mos")).unwrap();
    let text = folder.read("src/main.mos");
    assert_eq!(*workspace.sources().file(main).text, *text);
    assert!(!workspace.refresh().unwrap());
    (fixes, text)
}

fn edit(start: u32, end: u32, text: &str) -> Edit {
    Edit {
        span: Span::new(FileId(0), start, end),
        text: text.into(),
    }
}

#[test]
fn which_edits_fit_together() {
    let clash = |a: (u32, u32, &str), b: (u32, u32, &str)| {
        let (a, b) = (edit(a.0, a.1, a.2), edit(b.0, b.1, b.2));
        assert_eq!(super::clash(&a, &b), super::clash(&b, &a));
        super::clash(&a, &b)
    };
    assert!(clash((0, 5, "x"), (4, 6, "y")));
    assert!(clash((0, 9, "x"), (4, 6, "y")));
    assert!(!clash((0, 5, "x"), (5, 6, "y")));
    assert!(clash((0, 5, "x"), (5, 5, "y")));
    assert!(clash((0, 5, "x"), (0, 0, "y")));
    assert!(clash((3, 3, "x"), (3, 3, "y")));
    assert!(!clash((3, 3, "x\n"), (3, 3, "y\n")));
    assert!(!clash((3, 3, "x"), (4, 4, "y")));

    let taken = [edit(3, 3, "import a\n")];
    assert_eq!(fits(&taken, &[edit(3, 3, "import a\n")]), Some(vec![]));
    assert_eq!(
        fits(&taken, &[edit(3, 3, "import a\n"), edit(9, 9, "x")]),
        None
    );
    assert_eq!(
        fits(&taken, &[edit(9, 9, "x")]),
        Some(vec![edit(9, 9, "x")])
    );
}

#[test]
fn places_move_with_the_text() {
    let edits = [edit(2, 4, "abc"), edit(10, 10, "xy"), edit(20, 25, "")];
    let to = |at| moved(&edits, FileId(0), at);
    assert_eq!(
        [to(0), to(2), to(5), to(10), to(11), to(30)],
        [0, 2, 6, 11, 14, 28]
    );
    assert_eq!(moved(&edits, FileId(1), 11), 11);
}

#[test]
fn certain_fixes_until_nothing_changes() {
    // The parser knows this from other languages, and then the checker has something to say about it.
    let text = "import json\n\nfunction total(items: List<int>) -> int {\n  let sum = items.sum()\n  sum\n}\n";
    let (fixes, after) = fix_text(text, false);
    assert!(!fixes.applied.is_empty());
    assert_eq!(fixes.changed.len(), 1);
    let folder = TestFolder::package(&after);
    let workspace = Workspace::open(folder.path()).unwrap();
    assert!(workspace.report(View::default()).is_ok(), "{after}");
    assert!(after.contains("func total"), "{after}");
    assert!(after.contains("return sum"), "{after}");
}

#[test]
fn nothing_to_do() {
    let folder = TestFolder::package("const a = 1\n");
    let place = folder.join("src/main.mos");
    let before = fs::metadata(&place).unwrap().modified().unwrap();
    let mut workspace = Workspace::open(folder.path()).unwrap();
    assert_eq!(fix(&mut workspace, true).unwrap(), Fixes::default());
    assert_eq!(fs::metadata(&place).unwrap().modified().unwrap(), before);
}

#[test]
fn likely_fixes_only_when_asked_for() {
    let text = "const answer = 1\nconst b = answr\n";
    let folder = TestFolder::package(text);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let is_likely = workspace.diagnostics().any(|d| {
        d.fixes
            .first()
            .is_some_and(|f| f.status == FixStatus::Likely)
    });
    assert!(
        is_likely,
        "{:?}",
        workspace.diagnostics().collect::<Vec<_>>()
    );
    assert_eq!(fix(&mut workspace, false).unwrap(), Fixes::default());
    assert_eq!(folder.read("src/main.mos"), text);
    let fixes = fix(&mut workspace, true).unwrap();
    assert_eq!(fixes.applied.len(), 1);
    assert_eq!(
        folder.read("src/main.mos"),
        "const answer = 1\nconst b = answer\n"
    );
}

#[test]
fn an_import_stays_while_there_are_errors() {
    let files = [
        ("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n"),
        ("src/a.mos", "export const answer = 1\n"),
        ("src/main.mos", "import a.{answer}\n\nconst b = answr\n"),
    ];
    let folder = TestFolder::new(&files);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let codes: Vec<_> = workspace.diagnostics().map(|d| d.code).collect();
    assert!(codes.contains(&"import.unused"), "{codes:?}");
    fix(&mut workspace, false).unwrap();
    assert_eq!(folder.read("src/main.mos"), files[2].1);
    fix(&mut workspace, true).unwrap();
    assert_eq!(
        folder.read("src/main.mos"),
        "import a.{answer}\n\nconst b = answer\n"
    );
}

#[test]
fn line_breaks_of_windows_stay() {
    let text = "import json\r\n\r\nfunction one() -> int = 1\r\n";
    let (_, after) = fix_text(text, false);
    assert!(
        !after.replace("\r\n", "").contains(['\r', '\n']),
        "{after:?}"
    );
    assert!(after.contains("func one"), "{after:?}");
}

#[test]
fn files_that_others_change_are_left_alone() {
    let folder = TestFolder::package("function one() -> int = 1\n");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    workspace.report(View::default());
    folder.write("src/main.mos", "function two() -> int = 2\n");
    let failure = fix(&mut workspace, false).unwrap_err();
    assert_eq!(failure.exit, Exit::Failure);
    assert_eq!(folder.read("src/main.mos"), "function two() -> int = 2\n");
}

#[test]
fn a_package_file_is_fixed_too() {
    let folder = TestFolder::new(&[
        ("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n"),
        ("main.mos", "function one() -> int = 1\n"),
    ]);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    // Its fix is to use the folder of `mosaic.toml`, a guess. The modules are only found afterwards.
    let fixes = fix(&mut workspace, true).unwrap();
    assert!(
        folder.read("mosaic.toml").contains("source = \".\""),
        "{fixes:?}"
    );
    assert!(folder.read("main.mos").starts_with("func one"), "{fixes:?}");
    assert!(workspace.report(View::default()).is_ok());
    assert_eq!(fixes.changed.len(), 2);
}
