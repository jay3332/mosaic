//! The programs that people copy: those in the guide and the skills, and what `mosaic new` starts with. Nothing is said
//! about them, not even a warning.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use common::{check_all, sound};
use mosaic_check::{Project, imports_for};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files of a program, by their paths. One without a path is a file by itself.
type Files = Vec<(String, String)>;

fn project(files: &Files) -> Project {
    let mut project = Project::new();
    let name = files
        .iter()
        .find(|(path, _)| path == "mosaic.toml")
        .and_then(|(_, text)| text.split("name = \"").nth(1)?.split('"').next())
        .unwrap_or("main");
    let package = project.add_package(name, "");
    for (path, text) in files {
        let path = path.strip_prefix("src/").unwrap_or(path);
        let path = if path.is_empty() { "main.mos" } else { path };
        if mosaic_base::source::is_code(path) {
            project.add_file(package, path, text.as_str());
        } else if path != "mosaic.toml" {
            project.add_asset(package, path, text.as_str());
        }
    }
    project
}

/// What the checker says, or what is wrong with the program that it makes.
fn wrong(files: &Files) -> String {
    let project = project(files);
    let checked = check_all(&project);
    let mut out = String::new();
    for diagnostic in &checked.diagnostics {
        out += &mosaic_base::render::text(project.sources(), diagnostic, false);
    }
    if out.is_empty() {
        for problem in sound(checked.program) {
            let _ = writeln!(out, "{problem}");
        }
    }
    out
}

/// The documents in a folder and those inside of it.
fn documents(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder can be read") {
        let path = entry.expect("the entry can be read").path();
        if path.is_dir() {
            documents(&path, found);
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }
    found.sort();
}

/// Blocks between fences: the number of the line, the language, the name of a file if there is one, and the text.
fn blocks(document: &str) -> Vec<(usize, String, String, String)> {
    let mut all = Vec::new();
    let mut open: Option<(usize, String, String, String, String)> = None;
    for (number, line) in document.lines().enumerate() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        match &mut open {
            None if trimmed.starts_with("```") => {
                let rest = trimmed.trim_start_matches('`');
                let fence = trimmed[..trimmed.len() - rest.len()].to_owned();
                let mut words = rest.split_whitespace().map(str::to_owned);
                let (language, name) = (words.next(), words.next());
                let (language, name) = (language.unwrap_or_default(), name.unwrap_or_default());
                open = Some((
                    number + 2,
                    format!("{indent}{fence}"),
                    language,
                    name,
                    String::new(),
                ));
            }
            None => {}
            Some((first, fence, language, name, text)) => {
                if line.trim_end() == fence {
                    all.push((*first, language.clone(), name.clone(), std::mem::take(text)));
                    open = None;
                } else {
                    let indent = fence.len() - fence.trim_start().len();
                    let is_indented = line.get(..indent).is_some_and(|s| s.trim().is_empty());
                    text.push_str(if is_indented {
                        &line[indent..]
                    } else {
                        trimmed
                    });
                    text.push('\n');
                }
            }
        }
    }
    assert!(open.is_none(), "a block isn't closed");
    all
}

#[test]
fn the_guide() {
    let mut paths = Vec::new();
    documents(&root().join("docs/guide"), &mut paths);
    let mut count = 0;
    let mut all = String::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap();
        // A program without a name is a file by itself. Files with names belong together, up to one that was there before.
        let mut programs: Vec<(usize, Files)> = Vec::new();
        let mut is_open = false;
        for (line, language, name, code) in blocks(&text) {
            if language != "mosaic" && name.is_empty() {
                continue;
            }
            match programs.last_mut() {
                Some((_, files))
                    if is_open && !name.is_empty() && files.iter().all(|(n, _)| *n != name) =>
                {
                    files.push((name, code));
                }
                _ => {
                    is_open = !name.is_empty();
                    programs.push((line, vec![(name, code)]));
                }
            }
        }
        for (line, files) in programs {
            count += 1;
            let wrong = wrong(&files);
            if !wrong.is_empty() {
                let _ = writeln!(all, "== {}:{line}\n{wrong}", path.display());
            }
        }
    }
    assert!(count > 50, "only {count} programs");
    assert!(all.is_empty(), "\n{all}");
}

/// What the checker says about a part of a program: it uses something that isn't there.
const PARTS: [&str; 6] = [
    "syntax.",
    "name.unknown",
    "asset.missing",
    "test.with",
    "async.no_wait",
    "statement.return",
];

/// The programs in the comments of the library, which `mosaic docs` and editors show. Many are only parts of one, and those aren't looked at.
#[test]
fn the_library() {
    let mut paths = Vec::new();
    for folder in ["std/core", "std/ui"] {
        for entry in std::fs::read_dir(root().join(folder)).unwrap() {
            paths.push(entry.unwrap().path());
        }
    }
    paths.sort();
    let mut count = 0;
    let mut all = String::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap();
        // The numbers of the lines stay.
        let mut comments = String::new();
        for line in text.lines() {
            let comment = line.trim_start().strip_prefix("///").unwrap_or_default();
            comments.push_str(comment.strip_prefix(' ').unwrap_or(comment));
            comments.push('\n');
        }
        for (line, language, name, code) in blocks(&comments) {
            if language != "mosaic" {
                continue;
            }
            let wrong = wrong(&vec![(name, code)]);
            let is_part = |part: &str| wrong.contains(&format!("error[{part}"));
            if PARTS.iter().any(|part| is_part(part)) {
                continue;
            }
            count += 1;
            if !wrong.is_empty() {
                let _ = writeln!(all, "== {}:{line}\n{wrong}", path.display());
            }
        }
    }
    assert!(all.is_empty(), "\n{all}");
    // One that lacks something by mistake is missing here.
    assert!(count >= 14, "only {count} programs");
}

#[test]
fn the_skills() {
    let mut paths = Vec::new();
    documents(&root().join("skills"), &mut paths);
    let mut count = 0;
    let mut all = String::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap();
        for (line, _, _, code) in blocks(&text).into_iter().filter(|b| b.1 == "mosaic") {
            count += 1;
            // A block is a program, or what stands in a component, which may need something to show.
            // Only a program can import what it uses.
            let imports = imports_for(&code);
            let inside = format!("component Example {{\n{code}}}\n{imports}");
            let shown = format!("component Example {{\n{code}  Text(\"\")\n}}\n{imports}");
            let ways = [code, inside, shown];
            let answers = ways.map(|code| wrong(&vec![(String::new(), code)]));
            if answers.iter().all(|wrong| !wrong.is_empty()) {
                let _ = writeln!(all, "== {}:{line}\n{}", path.display(), answers[0]);
            }
        }
    }
    assert!(count > 15, "only {count} programs");
    assert!(all.is_empty(), "\n{all}");
}

#[test]
fn what_new_packages_start_with() {
    let folder = root().join("crates/mosaic_tools/templates");
    let mut packages: Vec<Vec<PathBuf>> = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let files = std::fs::read_dir(path).unwrap();
            packages.push(files.map(|file| file.unwrap().path()).collect());
        } else {
            packages.push(vec![path]);
        }
    }
    assert!(packages.len() >= 4, "only {} templates", packages.len());
    let mut all = String::new();
    for paths in packages {
        let read = |path: &PathBuf| {
            let text = std::fs::read_to_string(path).unwrap();
            let text = text.replace("__name__", "first_try");
            let text = text
                .replace("__Name__", "FirstTry")
                .replace("__title__", "First try");
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, text)
        };
        let files: Files = paths.iter().map(read).collect();
        let wrong = wrong(&files);
        if !wrong.is_empty() {
            let _ = writeln!(all, "== {}\n{wrong}", paths[0].display());
        }
    }
    assert!(all.is_empty(), "\n{all}");
}
