//! From files to a program that can run, again and again.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Span, obj};
use mosaic_interp::Trap;
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};

use crate::build::no_scene;
use crate::report;
use crate::style::{Style, printable};
use crate::watch::Watcher;
use crate::workspace::Workspace;

/// Room for the checker, whose recursion follows the program.
const STACK: usize = 128 << 20;
/// How long the watcher looks at files before it asks whether somebody still needs it.
const PATIENCE: Duration = Duration::from_millis(500);

/// What the files of a program give.
#[derive(Debug)]
pub struct Made {
    /// The program, unless something is wrong with it.
    pub program: Result<Program, Vec<Trouble>>,
    /// Where its pictures are, by their names in the program.
    pub assets: HashMap<String, PathBuf>,
    /// The files, for saying where something is.
    pub sources: SourceMap,
}

/// Something that is wrong, for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    /// What is wrong.
    pub found: Diagnostic,
    /// Whether anybody knows where. If not, the place of `found` means nothing.
    pub is_placed: bool,
    /// The places that it is about: the most important one first.
    pub places: Vec<Excerpt>,
    /// What else there is to know, and what would correct it.
    pub notes: Vec<String>,
}

/// A line of a file with something in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    /// `src/main.mos:12:5`
    pub at: String,
    /// The number of the line, from 1.
    pub line: usize,
    /// The line.
    pub text: String,
    /// Where in the line it begins and how long it is, in characters.
    pub mark: (usize, usize),
    /// What is there.
    pub message: String,
}

impl Excerpt {
    fn new(sources: &SourceMap, span: Span, message: &str) -> Self {
        let file = sources.file(span.file);
        let at = file.line_col(span.start);
        let whole = file.line_text(at.line as usize - 1);
        let end = file.line_start(at.line as usize - 1) as usize + whole.len();
        let end = (span.end as usize).min(end).max(span.start as usize);
        let marked = file.text.get(span.start as usize..end);
        // Nothing is lost at the start of a line but room.
        let text = whole.trim_start();
        let gone = whole.chars().count() - text.chars().count();
        Self {
            at: sources.locate(span),
            line: at.line as usize,
            text: text.trim_end().replace('\t', " "),
            mark: (
                (at.col as usize - 1).saturating_sub(gone),
                marked.map_or(1, |text| text.chars().count()).max(1),
            ),
            message: message.to_owned(),
        }
    }
}

impl Trouble {
    fn of(sources: &SourceMap, found: &Diagnostic) -> Self {
        let mut places = vec![Excerpt::new(sources, found.span, "")];
        for label in &found.labels {
            places.push(Excerpt::new(sources, label.span, &label.message));
        }
        let mut notes = found.notes.clone();
        notes.extend(found.fixes.iter().map(|fix| format!("Fix: {}", fix.title)));
        Self {
            found: found.clone(),
            is_placed: true,
            places,
            notes,
        }
    }

    /// Why a program has stopped.
    pub(super) fn stop(sources: &SourceMap, trap: &Trap) -> Self {
        let span = trap.span().unwrap_or_default();
        let mut found = Diagnostic::error(trap.code().name(), span, trap.message());
        if let Some(turn) = trap.turn() {
            found = found.note(format!("it ran because of {turn}"));
        }
        if trap.span().is_some() {
            return Self::of(sources, &found);
        }
        Self {
            is_placed: false,
            places: Vec::new(),
            notes: found.notes.clone(),
            found,
        }
    }

    /// For people, as `mosaic check` says it.
    pub fn text(&self, sources: &SourceMap, style: Style) -> String {
        if self.is_placed {
            return report::text(sources, &self.found, style);
        }
        let head = style.error(&format!("error[{}]", self.found.code));
        let mut out = format!("{head}: {}\n", printable(&self.found.message));
        for note in &self.notes {
            let _ = writeln!(out, "  = {}", printable(note));
        }
        out
    }

    /// For programs, as `mosaic check` says it.
    pub fn json(&self, sources: &SourceMap) -> Json {
        if self.is_placed {
            return report::json(sources, &self.found);
        }
        let notes = self.notes.iter().map(|note| note.as_str().into());
        obj! {
            "code" => self.found.code,
            "severity" => self.found.severity.name(),
            "message" => self.found.message.as_str(),
            "notes" => Json::Arr(notes.collect()),
        }
    }
}

/// Makes the program of a package, or says why there is none.
pub fn make(workspace: &Workspace) -> Made {
    let project = workspace.project();
    let mut checked = mosaic_check::check(project);
    let assets = checked.assets.iter().filter_map(|asset| {
        let place = project.place_of_asset(asset)?;
        Some((asset.name.clone(), place))
    });
    let assets = assets.collect();
    let of_package = workspace.loaded().diagnostics.iter();
    let errors = of_package
        .chain(&checked.diagnostics)
        .filter(|d| d.is_error());
    let troubles = errors.map(|d| Trouble::of(workspace.sources(), d));
    let troubles: Vec<Trouble> = troubles.collect();
    let program = if troubles.is_empty() {
        mosaic_check::start(project, &mut checked)
            .and_then(|()| mono_with(checked.program, &MonoOptions::app()))
            .and_then(
                |program| match no_scene(&program, "programs in a terminal") {
                    Some(found) => Err(Box::new(found)),
                    None => Ok(program),
                },
            )
            .map(|program| opt(program, &OptOptions::default()))
            .map_err(|wrong| vec![Trouble::of(workspace.sources(), &wrong)])
    } else {
        Err(troubles)
    };
    Made {
        program,
        assets,
        sources: workspace.sources().clone(),
    }
}

/// Makes the program again whenever its files change.
#[derive(Debug)]
pub(super) struct Changes {
    is_over: Arc<AtomicBool>,
}

impl Changes {
    /// Starts to look at the files. `first` is what was made from them; `tell` is called after each new one was sent.
    pub fn follow(
        mut workspace: Workspace,
        first: &Made,
        to: Sender<Made>,
        tell: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let is_over = Arc::new(AtomicBool::new(false));
        let over = is_over.clone();
        let mut assets: Vec<PathBuf> = first.assets.values().cloned().collect();
        let places = |workspace: &Workspace, assets: &[PathBuf]| {
            let mut places = workspace.watched();
            places.extend_from_slice(assets);
            places
        };
        let mut watcher = Watcher::for_sources(places(&workspace, &assets));
        let work = move || {
            while !over.load(Ordering::Relaxed) {
                let goes_on = || !over.load(Ordering::Relaxed);
                let changed = watcher.wait(Some(PATIENCE), &goes_on);
                if changed.is_empty() {
                    continue;
                }
                // The package can be gone for a moment, as when somebody goes to another commit.
                let has_changed = workspace.refresh().unwrap_or(false);
                if !has_changed && !changed.iter().any(|place| assets.contains(place)) {
                    continue;
                }
                let made = make(&workspace);
                assets = made.assets.values().cloned().collect();
                watcher.set_places(places(&workspace, &assets));
                if to.send(made).is_err() {
                    return;
                }
                tell();
            }
        };
        let thread = thread::Builder::new().name("changes".into());
        thread.stack_size(STACK).spawn(work)?;
        Ok(Self { is_over })
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}
