use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
        assert_eq!(super::clash(&a, &b, true), super::clash(&b, &a, true));
        super::clash(&a, &b, true)
    };
    assert!(clash((0, 5, "x"), (4, 6, "y")));
    assert!(clash((0, 9, "x"), (4, 6, "y")));
    assert!(!clash((0, 5, "x"), (5, 6, "y")));
    assert!(clash((0, 5, "x"), (5, 5, "y")));
    assert!(clash((0, 5, "x"), (0, 0, "y")));
    assert!(clash((3, 3, "x"), (3, 3, "y")));
    assert!(!clash((3, 3, "x\n"), (3, 3, "y\n")));
    assert!(!clash((3, 3, "x"), (4, 4, "y")));
    assert!(!clash((3, 3, "\nimport a"), (3, 3, "\nimport b.{C}")));
    assert!(clash((3, 3, "\nimport a"), (3, 3, "x")));
    assert!(!clash((3, 3, ", A"), (3, 3, ", B")));
    assert!(clash((3, 3, ", A"), (3, 3, ", B: 3")));
    let imports = [edit(3, 3, "\nimport a"), edit(3, 3, "\nimport b")];
    assert!(super::clash(&imports[0], &imports[1], false));

    let taken = [edit(3, 3, "import a\n")];
    assert_eq!(
        fits(&taken, &[edit(3, 3, "import a\n")], true),
        Some(vec![])
    );
    assert_eq!(
        fits(&taken, &[edit(3, 3, "import a\n"), edit(9, 9, "x")], true),
        None
    );
    assert_eq!(
        fits(&taken, &[edit(9, 9, "x")], true),
        Some(vec![edit(9, 9, "x")])
    );
}

#[test]
fn imports_at_one_place_are_joined() {
    let edits = [
        edit(3, 3, "\nimport b.{D}\n\n"),
        edit(9, 9, "x"),
        edit(3, 3, "\nimport b.{C}\n\n"),
        edit(3, 3, "\nimport a\n\n"),
    ];
    let joined = [
        edit(3, 3, "\nimport a\nimport b.{C, D}\n\n"),
        edit(9, 9, "x"),
    ];
    assert_eq!(with_joined_imports(&edits), joined);
}

#[test]
fn all_imports_of_a_file_in_one_round() {
    let files = [
        ("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n"),
        (
            "src/a.mos",
            "export const one = 1\nexport struct Two { x: int }\n",
        ),
        ("src/b.mos", "export func three() -> int = 3\n"),
        (
            "src/main.mos",
            "// Mine.\n\n//! Some.\n\nconst c = one + three()\nconst d = Two(3)\n",
        ),
    ];
    let folder = TestFolder::new(&files);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    workspace.use_small_prelude();
    let fixes = fix(&mut workspace, false).unwrap();
    assert_eq!(fixes.applied.len(), 3);
    assert_eq!(
        folder.read("src/main.mos"),
        "// Mine.\n\n//! Some.\n\nimport a.{Two, one}\nimport b.{three}\n\nconst c = one + three()\nconst d = Two(3)\n"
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
fn fixes_of_warnings_wait_for_errors() {
    let text = "import std.csv\n\nconst wrong: int = \"a\"\n";
    let (fixes, after) = fix_text(text, false);
    assert_eq!((fixes.applied.len(), fixes.waiting), (0, 1));
    assert_eq!(after, text);
    let folder = TestFolder::package(text);
    let workspace = Workspace::open(folder.path()).unwrap();
    let report = FixReport {
        fixes,
        rest: workspace.report(View::default()),
        limit: 50,
    };
    let said = report.text(Style::default());
    assert!(said.contains("1 fix waits for the errors"), "{said}");
    assert_eq!(report.json().get("waiting"), Some(&1usize.into()));

    let (fixes, _) = fix_text("import std.csv\n\nconst right: int = 1\n", false);
    assert_eq!((fixes.applied.len(), fixes.waiting), (1, 0));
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

/// Everything behind a bare `true` gets its name too, comments stay where they are, and lines that get too long are broken.
#[test]
fn a_bare_true_gets_its_name() {
    let text = r#"func save(name: string, overwrite: bool, change: (string) -> string) -> string =
  if overwrite { change(name) } else { name }

func again() -> string = save("the notes of yesterday evening", true, name => name.upper())

func inside() -> string = save("a", true, name => save(name, false, x => x))

func once() -> string = save(
  "a", // the name
  /* sure */ true,
  // then
  name => {
    return name
  },
)
"#;
    let after = r#"func save(name: string, overwrite: bool, change: (string) -> string) -> string =
  if overwrite { change(name) } else { name }

func again() -> string = save("the notes of yesterday evening", overwrite: true, change: name => name.upper())

func inside() -> string = save("a", overwrite: true, change: name => save(name, overwrite: false, change: x => x))

func once() -> string = save(
  "a", // the name
  /* sure */ overwrite: true,
  // then
  change: name => {
    return name
  },
)
"#;
    let (fixes, found) = fix_text(text, false);
    assert_eq!(fixes.applied.len(), 4);
    assert_eq!(found, after);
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
fn what_isnt_needed_goes_before_what_is_missing() {
    let text = "service log {\n  func write(text: string) { print(text) }\n}\n\nfunc load(name: string) needs { log } { print(name) }\n\ncomponent Main {\n  Button(on click => load(\"a\")) { \"Load\" }\n}\n";
    let (fixes, after) = fix_text(text, false);
    let done: Vec<&str> = fixes.applied.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(done, ["remove `log`"]);
    assert_eq!(after, text.replace(" needs { log }", ""));

    // What is needed stays, also if its name is wrong somewhere.
    let text = "service log {\n  func write(text: string) { print(text) }\n}\n\nfunc load(name: string) needs { log } { lgo.write(name) }\n\ncomponent Main {\n  Button(on click => load(\"a\")) { \"Load\" }\n}\n";
    let (_, after) = fix_text(text, false);
    assert!(after.contains("needs { log } {"), "{after}");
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

#[test]
fn places_after_formatting() {
    let (before, after) = ("a = 1\n  b(c , d)\ne", "a = 1\nb(c, d)\n\ne");
    let to = |at, from_end| aligned(before, after, at, from_end);
    // `a`, the space after it, `b`, `d` and `e`
    assert_eq!([0, 1, 8, 14, 17].map(|at| to(at, false)), [0, 2, 6, 11, 15]);
    assert_eq!(
        [0, 1, 8, 14, 17, 18].map(|at| to(at, true)),
        [0, 2, 6, 11, 15, 16]
    );
}

#[test]
fn a_fix_that_brings_back_its_problem_is_made_once() {
    let problem = |at| Problem {
        code: "name.unknown",
        file: FileId(0),
        at,
        titles: vec!["add it".into()],
    };
    // Whether the fix at 10 is given up, with the problems of its kind before and after it.
    let is_useless = |edits: &[Edit], before: &[u32], after: &[u32]| {
        let mut state = State {
            likely: true,
            useless: Vec::new(),
            changed: BTreeMap::new(),
            manifests: HashSet::new(),
            data: BTreeMap::new(),
        };
        let chosen = Chosen {
            code: "name.unknown",
            span: Span::new(FileId(0), 10, 15),
            fix: Fix {
                title: "add it".into(),
                status: FixStatus::Likely,
                edits: edits.to_vec(),
            },
        };
        let [before, after] = [before, after].map(|all| all.iter().map(|at| problem(*at)));
        let moves = Moves {
            edits,
            formatted: &[],
        };
        let (before, after): (Vec<_>, Vec<_>) = (before.collect(), after.collect());
        state.look_back(&[chosen], &before, &after, &moves);
        state.useless.first().map(|useless| useless.at)
    };
    let word = [edit(10, 10, "await ")];
    // The problem is where it was, or behind the new word.
    assert_eq!(is_useless(&word, &[10], &[10]), Some(10));
    assert_eq!(is_useless(&word, &[10], &[16]), Some(16));
    // It is gone, and others are elsewhere.
    assert_eq!(is_useless(&word, &[10, 40], &[46]), None);
    assert_eq!(is_useless(&word, &[10], &[5, 17]), None);
    // It is inside of what was written in its place.
    let call = [edit(10, 15, "float(\"x\")")];
    assert_eq!(is_useless(&call, &[10], &[16]), Some(16));
    // One of two is left, which had to wait.
    assert_eq!(is_useless(&call, &[10, 12], &[16]), None);
    assert_eq!(is_useless(&call, &[10, 12], &[10, 16]), Some(10));
}

#[test]
fn waiting_is_put_in_parentheses() {
    let text = "async func load(id: int) -> Result<string, string> needs { http } {\n  let answer = await http.get(\"https://example.com/$id\").map_error(e => e.message)?\n  return .ok(answer.text)\n}\n";
    let (fixes, text) = fix_text(text, true);
    assert_eq!(fixes.applied.len(), 1);
    assert!(
        text.contains("(await http.get(\"https://example.com/$id\")).map_error(e => e.message)?")
    );
}

/// The programs in the tests of the checker and the parser that get a certain fix, with their titles.
fn programs() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut all = Vec::new();
    for entry in fs::read_dir(crates.join("mosaic_check/tests/cases")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        for case in text.split("\n## ").skip(1) {
            let (title, lines) = case.split_once('\n').unwrap();
            let code = lines.lines().filter(|line| !line.starts_with(">>"));
            let code: Vec<&str> = code.collect();
            let code = format!("{}\n", code.join("\n").trim_end());
            // Those with several files are packages of their own kind.
            let is_one = !code.contains("// file: ") && !code.contains("# file: ");
            if is_one && lines.contains("fix (certain)") {
                all.push((title.to_owned(), code));
            }
        }
    }
    let path = crates.join("mosaic_syntax/tests/golden/mistakes.txt");
    let text = fs::read_to_string(path).unwrap();
    for case in text.split("\n=== ").skip(1) {
        let (title, rest) = case.split_once('\n').unwrap();
        let (code, found) = rest.split_once("\n---\n").unwrap();
        if found.contains("fix (Certain)") {
            all.push((title.to_owned(), format!("{}\n", code.trim_end())));
        }
    }
    all
}

/// How many errors there are of each kind.
fn errors(workspace: &Workspace) -> BTreeMap<&'static str, usize> {
    let mut all = BTreeMap::new();
    let view = View {
        limit: usize::MAX,
        first: None,
    };
    for problem in &workspace.report(view).problems {
        if problem.is_error() {
            *all.entry(problem.code).or_default() += 1;
        }
    }
    all
}

/// Makes the certain fixes of a program, and says what is worse then.
fn worse(title: &str, code: &str) -> Option<String> {
    let folder = TestFolder::package(code);
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let main = workspace.file_at(&folder.join("src/main.mos")).unwrap();
    let before = errors(&workspace);
    let fixes = fix_in_memory(&mut workspace, false);
    let after = errors(&workspace);
    // A file that can't be parsed says nothing about anything else.
    let was_parsed = !before.keys().any(|code| code.starts_with("syntax."));
    let new = after.iter().filter(|(code, count)| {
        **count > before.get(*code).copied().unwrap_or(0)
            && (was_parsed || code.starts_with("syntax."))
    });
    let mut problems: Vec<String> = new.map(|(code, count)| format!("{count} {code}")).collect();
    let again = fix_in_memory(&mut workspace, false).applied;
    problems.extend(
        again
            .iter()
            .map(|a| format!("again: {}, {}", a.code, a.title)),
    );
    if problems.is_empty() {
        return None;
    }
    let made = fixes.applied.iter();
    let made: Vec<String> = made.map(|a| format!("{}, {}", a.code, a.title)).collect();
    let text = &workspace.sources().file(main).text;
    Some(format!(
        "== {title}: {problems:?} after {made:#?} in\n{text}"
    ))
}

#[test]
fn certain_fixes_do_no_harm_together() {
    let programs = programs();
    assert!(programs.len() > 100);
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((title, code)) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = worse(title, code);
                    wrong.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
