//! What must hold for a text, whatever is in it: all that looks at it ends, soon, and what is said about it is about places that exist.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::process;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::{Diagnostic, FileId};
use mosaic_check::{Project, check, codes, diagnose};
use mosaic_ir::Program;
use mosaic_syntax::format;

#[cfg(feature = "editor")]
use super::editor::Editor;
use crate::caught::caught;
use crate::compare::Finding;
use crate::compare::check::Checker;

/// What can be asked for, by the names that `--parts` takes.
pub const PARTS: &[&str] = &[
    "together",
    "format",
    "check",
    #[cfg(feature = "editor")]
    "editor",
];

/// How often fixes are made. Two can undo each other.
const ROUNDS: usize = 4;

/// What is being looked at, and since when.
type Now = Arc<Mutex<Option<(Instant, String, String)>>>;

/// Says how long something takes. After four times the time that it may take, the process ends, because nothing can stop a loop in it.
#[derive(Debug)]
pub struct Clock {
    within: Duration,
    now: Now,
}

impl Clock {
    /// Starts one.
    pub fn new(within: Duration) -> Self {
        let now = Now::default();
        let watched = now.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(200));
                let now = watched.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some((since, what, text)) = &*now
                    && since.elapsed() > within * 4
                {
                    eprintln!("{what} doesn't end\n{text}");
                    process::exit(3);
                }
            }
        });
        Self { within, now }
    }

    fn set(&self, now: Option<(Instant, String, String)>) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    /// Does something with a text, and says it if that takes too long.
    pub(super) fn time<T>(
        &self,
        what: &str,
        text: &str,
        run: impl FnOnce() -> T,
    ) -> (T, Option<Finding>) {
        let start = Instant::now();
        self.set(Some((start, what.into(), text.into())));
        let result = run();
        self.set(None);
        let time = start.elapsed();
        let slow = (time > self.within).then(|| {
            let detail = format!("{:.1} s", time.as_secs_f64());
            Finding::new(format!("{what} takes too long"), detail)
        });
        (result, slow)
    }
}

/// Looks at texts.
#[derive(Debug)]
pub struct Looker {
    parts: Vec<String>,
    clock: Clock,
    #[cfg(feature = "editor")]
    editor: Option<Editor>,
}

impl Looker {
    /// One that asks for these parts, or for all if none are named.
    pub fn new(parts: &[String], within: Duration) -> Result<Self, String> {
        if let Some(part) = parts.iter().find(|part| !PARTS.contains(&part.as_str())) {
            let known = PARTS.join(", ");
            return Err(format!("there is no part {part} here, only {known}"));
        }
        Ok(Self {
            parts: parts.to_vec(),
            clock: Clock::new(within),
            #[cfg(feature = "editor")]
            editor: None,
        })
    }

    /// Whether a part is asked for.
    pub fn has(&self, part: &str) -> bool {
        self.parts.is_empty() || self.parts.iter().any(|p| p == part)
    }

    /// Checks many texts as modules of one package. That is the fastest way, and what one of them has can matter for the others. It panics
    /// if the checker does.
    pub fn together(&self, texts: &[&str]) -> Option<Finding> {
        let look = || {
            let mut project = Project::new();
            let package = project.add_package("app", "app/");
            for (i, text) in texts.iter().enumerate() {
                let files = files(text);
                let is_one = files.len() == 1;
                for (path, text) in files.iter().filter(|(path, _)| is_code(path)) {
                    let path = match is_one {
                        true => format!("p{i}.mos"),
                        false => format!("p{i}/{path}"),
                    };
                    project.add_file(package, &path, *text);
                }
            }
            shown(&project, &diagnose(&project).diagnostics)
        };
        let (found, slow) = self.clock.time("checking many", &texts.join("\n"), look);
        found.or(slow)
    }

    /// What is wrong with how a text alone is formatted, checked and shown in an editor. `at` are the places that the editor asks about.
    pub fn alone(&mut self, text: &str, at: &[usize]) -> Vec<Finding> {
        let mut found = Vec::new();
        if self.has("format") {
            let (wrong, slow) = self.twice("formatting", text, || formats(text));
            found.extend(wrong.unwrap_or_else(Some).or(slow));
        }
        if self.has("check") {
            let (checked, slow) = self.twice("checking", text, || checks(text));
            found.extend(slow);
            match checked.and_then(|checked| checked) {
                // That takes the whole library with it, so how long it takes says nothing about the text.
                Ok(Some(program)) => {
                    let prepare = || caught(|| prepares(program));
                    let (wrong, _) = self.clock.time("preparing", text, prepare);
                    found.extend(wrong.unwrap_or_else(Some));
                }
                Ok(None) => {}
                Err(wrong) => found.push(wrong),
            }
        }
        #[cfg(feature = "editor")]
        if self.has("editor") {
            let mut editor = self.editor.take().unwrap_or_else(Editor::start);
            match editor.look(text, at, &self.clock) {
                // After a panic it can't go on.
                Some(finding) => found.push(finding),
                None => self.editor = Some(editor),
            }
        }
        #[cfg(not(feature = "editor"))]
        let _ = at;
        found
    }

    /// Does something, and once more if it takes too long. The machine can have been busy with others.
    fn twice<T>(
        &self,
        what: &str,
        text: &str,
        run: impl Fn() -> T,
    ) -> (Result<T, Finding>, Option<Finding>) {
        let time = || self.clock.time(what, text, || caught(&run));
        let (result, slow) = time();
        (result, slow.and_then(|_| time().1))
    }
}

fn is_code(path: &str) -> bool {
    mosaic_base::source::is_code(path)
}

/// The files of a text. A line that starts one can be there twice by now.
fn files(text: &str) -> Vec<(&str, &str)> {
    let mut files = codes::files(text);
    let mut known = HashSet::new();
    files.retain(|(path, _)| known.insert(*path));
    files
}

fn formats(text: &str) -> Option<Finding> {
    let formatted = format(text).ok()?;
    let second = format(&formatted);
    let wrong = second.err()?;
    let first = wrong.first().map_or("", |d| d.code);
    Some(Finding::new(
        format!("the formatted text is wrong: {first}"),
        formatted,
    ))
}

/// A project with one package that has the files of a text.
fn project(text: &str) -> Project {
    let mut project = Project::new();
    let package = project.add_package("app", "app/");
    for (path, text) in files(text) {
        let languages = path.strip_prefix("languages/");
        let tag = languages.and_then(|name| name.strip_suffix(".toml"));
        if is_code(path) {
            project.add_file(package, path, text);
        } else if let Some(tag) = tag {
            project.add_translations(package, tag, path, text);
        } else {
            project.add_asset(package, path, text);
        }
    }
    project
}

/// Checks a text, makes the fixes that are offered, and checks what that gives, a few times. Gives the first program without mistakes.
fn checks(text: &str) -> Result<Option<Program>, Finding> {
    let mut project = project(text);
    let mut program = None;
    for _ in 0..ROUNDS {
        let checked = check(&project);
        if let Some(wrong) = shown(&project, &checked.diagnostics) {
            return Err(wrong);
        }
        let changed = fixed(&project, &checked.diagnostics);
        if program.is_none() && !checked.diagnostics.iter().any(Diagnostic::is_error) {
            program = Some(checked.program);
        }
        if changed.is_empty() {
            break;
        }
        for (file, text) in changed {
            project.set_file(file, text);
        }
    }
    Ok(program)
}

/// Makes a program ready for the backends.
fn prepares(program: Program) -> Option<Finding> {
    let wrong = Checker::prepared(program).err()?;
    // A program can still have a type that never ends.
    (!wrong.kind.starts_with("mono: ")).then_some(wrong)
}

/// Writes everything that is said, as people see it. Gives what can't be right.
fn shown(project: &Project, all: &[Diagnostic]) -> Option<Finding> {
    let sources = project.sources();
    for d in all {
        let labels = d.labels.iter().map(|label| label.span);
        let edits = d.fixes.iter().flat_map(|fix| &fix.edits);
        let spans = labels.chain(edits.map(|edit| edit.span)).chain([d.span]);
        for span in spans {
            let text = &sources.file(span.file).text;
            if text.get(span.start as usize..span.end as usize).is_none() {
                return Some(Finding::new(
                    format!("{}: a place that isn't there", d.code),
                    format!("{}\n{span:?}", d.message),
                ));
            }
        }
        mosaic_base::render::text(sources, d, false);
    }
    None
}

/// The files with all fixes that don't touch each other.
fn fixed(project: &Project, all: &[Diagnostic]) -> Vec<(FileId, String)> {
    let mut edits: BTreeMap<FileId, Vec<(Range<usize>, &str)>> = BTreeMap::new();
    for fix in all.iter().filter_map(|d| d.fixes.first()) {
        let is_free = fix.edits.iter().all(|edit| {
            let others = edits.get(&edit.span.file).into_iter().flatten();
            let (start, end) = (edit.span.start as usize, edit.span.end as usize);
            is_code(&project.sources().file(edit.span.file).path)
                && !project.is_std(edit.span.file)
                && others
                    .into_iter()
                    .all(|(o, _)| end < o.start || o.end < start)
        });
        if is_free {
            for edit in &fix.edits {
                let range = edit.span.start as usize..edit.span.end as usize;
                edits
                    .entry(edit.span.file)
                    .or_default()
                    .push((range, &edit.text));
            }
        }
    }
    let change = |(file, mut edits): (FileId, Vec<(Range<usize>, &str)>)| {
        // Those of one fix can stand at the same place, where the first comes first.
        edits.sort_by_key(|(range, _)| (range.start, range.end));
        let old = &project.sources().file(file).text;
        let (mut new, mut at) = (String::new(), 0);
        for (range, text) in edits
            .into_iter()
            .filter(|(range, _)| range.start <= range.end)
        {
            if range.start >= at {
                new.push_str(&old[at..range.start]);
                new.push_str(text);
                at = range.end;
            }
        }
        new.push_str(&old[at..]);
        (file, new)
    };
    let changed = edits.into_iter().map(change);
    changed
        .filter(|(file, new)| **new != *project.sources().file(*file).text)
        .collect()
}
