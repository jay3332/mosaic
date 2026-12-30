//! Formatting files, folders and texts.

use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use mosaic_base::json::Json;
use mosaic_base::source::is_code_at;
use mosaic_base::{Diagnostic, FileId, FixStatus, Severity, SourceMap, Span, obj};

use crate::answer::{Answer, Exit, Failure};
use crate::files::{describe, line_break, modules_below, replace, shown, with_breaks};
use crate::position::line_col;
use crate::report::{LIMIT, Report, View, count};
use crate::style::{Style, printable};

/// The code of files that aren't formatted.
pub const NOT_FORMATTED: &str = "format.style";

/// What formatting files has done, or with `check` would do.
#[derive(Clone, Debug, Default)]
pub struct FormatReport {
    /// How many files were looked at.
    pub files: usize,
    /// Paths of files that are different now, or would be.
    pub changed: Vec<String>,
    /// Files that weren't formatted, or have mistakes in how they are written. Those are left alone.
    sources: SourceMap,
    /// What is wrong with them.
    pub problems: Vec<Diagnostic>,
    /// Files that can't be read or written, each with the reason.
    pub failures: Vec<(String, String)>,
    /// Whether nothing was written.
    pub check: bool,
    /// How many problems are shown, if somebody has said it.
    pub limit: Option<usize>,
}

/// The formatted form of a text, with its own line breaks, or what is wrong with it.
pub fn format_text(text: &str) -> Result<String, Vec<Diagnostic>> {
    let formatted = mosaic_syntax::format(text)?;
    Ok(with_breaks(&formatted, line_break(text)))
}

/// The text of a program that isn't in a file.
pub fn decode(bytes: &[u8]) -> Result<&str, Failure> {
    mosaic_syntax::decode(FileId::default(), bytes).map_err(|mistake| {
        let mut failure = Failure::usage(mistake.message);
        failure.exit = Exit::Problem;
        failure
    })
}

/// The files with code that paths lead to: files themselves, and everything in folders. Without a path, those of the package
/// around the current folder.
pub fn files_of(paths: &[PathBuf]) -> Result<Vec<PathBuf>, Failure> {
    if paths.is_empty() {
        let here = crate::workspace::one_path(Path::new("."));
        let package = here.ancestors().find(|f| f.join("mosaic.toml").is_file());
        let Some(package) = package else {
            return Err(Failure::usage(
                "there is no `mosaic.toml` here or in a folder around, so this isn't a package",
            )
            .hint("Name what to format: `mosaic fmt main.mos`, or `mosaic fmt .` for everything in this folder."));
        };
        return files_of(&[package.to_owned()]);
    }
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            files.extend(modules_below(path).0);
        } else if !path.exists() {
            let message = format!("there is no file or folder `{}`", path.display());
            return Err(Failure::usage(message));
        } else if is_code_at(path) {
            files.push(path.clone());
        } else {
            let message = format!("`{}` isn't a `.mos` or `.mosaic` file", path.display());
            return Err(Failure::usage(message));
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// What happened to a file.
enum Outcome {
    Fine,
    Changed { before: String, after: String },
    Mistakes(String, Vec<Diagnostic>),
    Failed(String),
}

/// Formats files. With `check`, they are only compared.
pub fn format_files(files: &[PathBuf], check: bool) -> FormatReport {
    let mut report = FormatReport {
        files: files.len(),
        check,
        ..FormatReport::default()
    };
    for (place, outcome) in files
        .iter()
        .zip(for_each(files, |file| format_file(file, check)))
    {
        let path = shown(place);
        match outcome {
            Outcome::Fine => {}
            Outcome::Failed(reason) => report.failures.push((path, reason)),
            Outcome::Mistakes(text, mistakes) => report.mistakes(path, text, mistakes),
            Outcome::Changed { before, after } => {
                if check {
                    report.difference(&path, before, &after);
                }
                report.changed.push(path);
            }
        }
    }
    report
}

/// Compares a text that isn't in a file, or says what is wrong with it.
pub fn check_text(name: &str, text: &str) -> FormatReport {
    let mut report = FormatReport {
        files: 1,
        check: true,
        ..FormatReport::default()
    };
    match format_text(text) {
        Ok(after) if after == text => {}
        Ok(after) => {
            report.difference(name, text.to_owned(), &after);
            report.changed.push(name.to_owned());
        }
        Err(mistakes) => report.mistakes(name.to_owned(), text.to_owned(), mistakes),
    }
    report
}

fn format_file(place: &Path, check: bool) -> Outcome {
    let bytes = match fs::read(place) {
        Ok(bytes) => bytes,
        Err(error) => return Outcome::Failed(format!("can't be read: {}", describe(&error))),
    };
    let text = match mosaic_syntax::decode(FileId::default(), &bytes) {
        Ok(text) => text,
        Err(mistake) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            return Outcome::Mistakes(text, vec![*mistake]);
        }
    };
    match format_text(text) {
        Ok(after) if after == text => Outcome::Fine,
        Ok(after) => {
            if !check && let Err(error) = replace(place, after.as_bytes()) {
                return Outcome::Failed(format!("can't be written: {}", describe(&error)));
            }
            Outcome::Changed {
                before: text.to_owned(),
                after,
            }
        }
        Err(mistakes) => Outcome::Mistakes(text.to_owned(), mistakes),
    }
}

/// Room for programs that are nested as deeply as the parser allows.
const STACK: usize = 64 << 20;

/// Does something with every file, on several threads if there are many. The results have the order of the files.
fn for_each<T: Send>(files: &[PathBuf], f: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let threads = thread::available_parallelism().map_or(1, |n| n.get());
    let threads = threads.min(files.len().div_ceil(8)).clamp(1, 8);
    let (next, results) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let work = || {
        while let Some((at, file)) = {
            let at = next.fetch_add(1, Ordering::Relaxed);
            files.get(at).map(|file| (at, file))
        } {
            let result = f(file);
            results
                .lock()
                .unwrap_or_else(|broken| broken.into_inner())
                .push((at, result));
        }
    };
    thread::scope(|scope| {
        let started: Vec<_> = (0..threads)
            .map(|_| {
                thread::Builder::new()
                    .stack_size(STACK)
                    .spawn_scoped(scope, work)
                    .expect("starting a thread")
            })
            .collect();
        for thread in started {
            if let Err(problem) = thread.join() {
                panic::resume_unwind(problem);
            }
        }
    });
    let results = results.into_inner();
    let mut results = results.unwrap_or_else(|broken| broken.into_inner());
    results.sort_by_key(|(at, _)| *at);
    results.into_iter().map(|(_, result)| result).collect()
}

impl FormatReport {
    /// The first problem, for when the answer goes where a program should be.
    pub fn into_failure(self) -> Failure {
        let report = self.report();
        let Some(first) = report.problems.first() else {
            return Failure::tool("nothing is wrong");
        };
        let file = self.sources.file(first.span.file);
        let at = line_col(file, first.span.start);
        let mut failure = Failure::usage(format!("{}:{}: {}", at.line, at.col, first.message));
        failure.exit = Exit::Problem;
        failure.hint("Nothing was formatted.")
    }

    fn mistakes(&mut self, path: String, text: String, mistakes: Vec<Diagnostic>) {
        let file = self.sources.add(path, text);
        // Warnings don't keep a file from being formatted. `mosaic check` tells them.
        let errors = mistakes.into_iter().filter(Diagnostic::is_error);
        self.problems.extend(errors.map(|mut d| {
            let spans = [&mut d.span].into_iter();
            let spans = spans.chain(d.labels.iter_mut().map(|label| &mut label.span));
            let edits = d.fixes.iter_mut().flat_map(|fix| &mut fix.edits);
            for span in spans.chain(edits.map(|edit| &mut edit.span)) {
                span.file = file;
            }
            d
        }));
    }

    /// Reports where a file first differs from its formatted form.
    fn difference(&mut self, path: &str, before: String, after: &str) {
        let (old, new) = (lines(&before), lines(after));
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        // The change ends where the texts meet again.
        let (mut old_end, mut new_end) = (old.len(), new.len());
        'meet: for distance in 1..=MEET {
            for i in 0..=distance {
                let (a, b) = (same + i, same + distance - i);
                let meets = |n| old.get(a + n).is_some() && old.get(a + n) == new.get(b + n);
                // An empty line can be any other.
                if meets(0) && (meets(1) || !old[a].trim().is_empty()) {
                    (old_end, new_end) = (a, b);
                    break 'meet;
                }
            }
        }
        let start: usize = old[..same].iter().map(|line| line.len()).sum();
        let len: usize = old[same..old_end].iter().map(|line| line.len()).sum();
        let text = new[same..new_end].concat();
        let file = self.sources.add(path, before);
        let place = Span::new(file, start as u32, start as u32);
        let changed = Span::new(file, start as u32, (start + len) as u32);
        let message = "this file isn't formatted";
        let problem = Diagnostic::new(Severity::Warning, NOT_FORMATTED, place, message).fix(
            FixStatus::Certain,
            "run `mosaic fmt`",
            changed,
            text,
        );
        self.problems.push(problem);
    }

    fn report(&self) -> Report<'_> {
        let subject = count(self.files, "file");
        let view = View {
            limit: self.limit.unwrap_or(LIMIT),
            first: None,
        };
        Report::new(&self.sources, subject, &self.problems, &|_| false, view).with_limit()
    }
}

/// How far to look for the end of a change.
const MEET: usize = 40;

/// Lines with their line breaks.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

impl Answer for FormatReport {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for (path, reason) in &self.failures {
            let message = format!("`{path}` {reason}");
            out.push_str(&Failure::tool(message).text(style));
        }
        if !self.check {
            for path in &self.changed {
                out.push_str(&format!(
                    "{} {}\n",
                    style.good("formatted"),
                    printable(path)
                ));
            }
        }
        if self.problems.is_empty() {
            if self.changed.is_empty() && self.failures.is_empty() {
                out.push_str(&match self.files {
                    0 => "there are no `.mos` or `.mosaic` files here\n".to_owned(),
                    1 => "1 file is formatted\n".to_owned(),
                    n => format!("{} are formatted\n", count(n, "file")),
                });
            }
            return out;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out + &self.report().text(style)
    }

    fn json(&self) -> Json {
        let paths = self.changed.iter().map(|path| path.as_str().into());
        let failures = self.failures.iter().map(|(path, reason)| {
            obj! { "file" => path.as_str(), "reason" => reason.as_str() }
        });
        let mut answer = obj! {
            "ok" => self.exit() == Exit::Fine,
            "files" => self.files,
            "changed" => Json::Arr(paths.collect()),
            "failures" => Json::Arr(failures.collect()),
        };
        if let (Json::Obj(fields), Json::Obj(rest)) = (&mut answer, self.report().json()) {
            fields.extend(rest.into_iter().filter(|(key, _)| key != "ok"));
        }
        answer
    }

    fn exit(&self) -> Exit {
        if !self.failures.is_empty() {
            Exit::Failure
        } else if self.problems.is_empty() {
            Exit::Fine
        } else {
            Exit::Problem
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    const PLAIN: Style = Style {
        color: false,
        width: None,
    };

    #[test]
    fn line_breaks_stay_and_the_mark_goes() {
        assert_eq!(
            format_text("const  a=1\r\n\r\n\r\nconst b = 2").unwrap(),
            "const a = 1\r\n\r\nconst b = 2\r\n"
        );
        assert_eq!(format_text("const  a=1\n").unwrap(), "const a = 1\n");
        let marked = format_text("\u{feff}const a = 1\n").unwrap();
        assert_eq!(format_text(&marked).unwrap(), marked);
        assert_eq!(format_text("").unwrap(), "");
    }

    #[test]
    fn files_and_folders() {
        let folder = TestFolder::new(&[
            ("mosaic.toml", ""),
            ("src/a.mos", "const  a=1\n"),
            ("src/b.mosaic", "const b = 1\n"),
            ("src/c.mos", "const c = = 1\n"),
        ]);
        let files = files_of(&[folder.path().to_owned(), folder.join("src/a.mos")]).unwrap();
        assert_eq!(files.len(), 3);

        let report = format_files(&files, true);
        assert_eq!((report.files, report.changed.len()), (3, 1));
        assert_eq!(folder.read("src/a.mos"), "const  a=1\n");
        let codes: Vec<_> = report.problems.iter().map(|d| d.code).collect();
        assert!(codes.contains(&NOT_FORMATTED), "{codes:?}");
        assert_eq!(report.exit(), Exit::Problem);

        let report = format_files(&files, false);
        assert_eq!(folder.read("src/a.mos"), "const a = 1\n");
        assert_eq!(folder.read("src/c.mos"), "const c = = 1\n");
        assert_eq!(report.changed.len(), 1);
        assert!(
            report.text(PLAIN).contains("src/c.mos:1:11"),
            "{}",
            report.text(PLAIN)
        );
        assert_eq!(report.exit(), Exit::Problem);

        fs::remove_file(folder.join("src/c.mos")).unwrap();
        let files = files_of(&[folder.path().to_owned()]).unwrap();
        let report = format_files(&files, false);
        assert_eq!(report.exit(), Exit::Fine);
        assert_eq!(report.text(PLAIN), "2 files are formatted\n");

        assert!(files_of(&[folder.join("nowhere")]).is_err());
        assert!(files_of(&[folder.join("mosaic.toml")]).is_err());
    }

    #[test]
    fn a_difference_shows_its_first_lines() {
        let text =
            "const a = 1\n\nfunc f()   -> int {\n  let x = 1\n  return x\n}\n\nconst  b = 2\n";
        let report = check_text("a.mos", text);
        assert_eq!(
            report.text(PLAIN),
            "\
warning[format.style]: this file isn't formatted
 --> a.mos:3:1
3 | func f()   -> int {
  | ^
fix: run `mosaic fmt`
3 + func f() -> int {

1 warning in 1 file
"
        );
        // Lines that go, lines that come, and the end of the file.
        for text in [
            "const a = 1\n\n\n\n\nconst b = 2\n",
            "const a = 1",
            "\n\nconst a = 1\n",
            "import b.{x}\nimport a.{y}\n",
            "const a = 1 const b = 2\n",
        ] {
            let report = check_text("a.mos", text);
            assert_eq!(report.problems.len(), 1, "{text:?}");
            let edit = &report.problems[0].fixes[0].edits[0];
            let (start, end) = (edit.span.start as usize, edit.span.end as usize);
            let after = format!("{}{}{}", &text[..start], edit.text, &text[end..]);
            let whole = format_text(text).unwrap();
            assert!(
                whole.starts_with(&after[..start + edit.text.len()]),
                "{after:?}"
            );
        }
    }

    #[test]
    fn only_what_keeps_a_file_from_being_formatted_is_said() {
        // The braces are worth a warning, because `$` is missing, and so is the end.
        let text = "func f(name: string) -> string = \"{name}\"\nfunc g() {\n";
        let all = format_text(text).unwrap_err();
        assert!(all.iter().any(|d| !d.is_error()), "{all:?}");
        let report = check_text("a.mos", text);
        assert!(!report.problems.is_empty());
        assert!(report.problems.iter().all(Diagnostic::is_error));
    }

    #[test]
    fn many_files_keep_their_order() {
        let files: Vec<PathBuf> = (0..500).map(|i| PathBuf::from(i.to_string())).collect();
        let results = for_each(&files, |file| file.to_string_lossy().into_owned());
        assert!(results.iter().enumerate().all(|(i, r)| *r == i.to_string()));
    }
}
