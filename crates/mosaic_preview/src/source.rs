//! From files to a program that can run, again after each change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::thread;

use mosaic_base::{Diagnostic, SourceMap, Symbol};
use mosaic_interp::Trap;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{CompKind, Component, Program};
use mosaic_shell::Waker;
use mosaic_tools::report::{Report, count};
use mosaic_tools::watch::Watcher;
use mosaic_tools::{Answer, Color, Failure, Style, View, Workspace};

use crate::say;

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
const STACK: usize = 128 << 20;

/// A program without mistakes, with what is needed to run it.
pub struct Loaded {
    pub program: Program,
    /// The path of the component to show. Nothing for the `app` of the program.
    pub component: Option<String>,
    /// For the places of stops.
    pub sources: SourceMap,
    /// Where the files are that `asset` names.
    pub assets: HashMap<String, PathBuf>,
    /// The folder of the package.
    pub folder: PathBuf,
}

/// Wakes the window when a program was loaded, once there is a window.
pub type Bell = Arc<OnceLock<Waker>>;

/// Loads a program on a thread of its own, and again whenever a file changes. What is wrong with it is printed there. The channel ends when
/// nothing more will come: when there is nothing to open, or after the first try if nobody `watches`.
pub fn load(path: PathBuf, component: Option<String>, watches: bool) -> (Receiver<Loaded>, Bell) {
    let (sender, receiver) = channel();
    let bell = Bell::default();
    let window = bell.clone();
    let work = move || {
        let mut workspace = match Workspace::open(&path) {
            Ok(workspace) => workspace,
            Err(failure) => return say(&failure.text(style())),
        };
        let mut watcher = Watcher::for_sources(workspace.watched());
        loop {
            match compile(&workspace, &path, component.as_deref()) {
                Ok(loaded) => {
                    if sender.send(loaded).is_err() {
                        return;
                    }
                    if let Some(waker) = window.get() {
                        waker.wake();
                    }
                }
                Err(problems) => say(&problems),
            }
            if !watches {
                return;
            }
            while !has_changed(&mut workspace, &mut watcher) {}
        }
    };
    let thread = thread::Builder::new().stack_size(STACK).spawn(work);
    thread.expect("the system gives a thread");
    (receiver, bell)
}

/// Waits until files are different, and gives whether the program is.
fn has_changed(workspace: &mut Workspace, watcher: &mut Watcher) -> bool {
    watcher.wait(None, &|| true);
    match workspace.refresh() {
        Ok(changed) => {
            watcher.set_places(workspace.watched());
            changed
        }
        // The package is gone. It may come back.
        Err(failure) => {
            say(&failure.text(style()));
            false
        }
    }
}

/// How messages look.
fn style() -> Style {
    Style::for_stderr(Color::Auto)
}

fn compile(workspace: &Workspace, path: &Path, wanted: Option<&str>) -> Result<Loaded, String> {
    if workspace.diagnostics().any(Diagnostic::is_error) {
        let first = path.is_file().then(|| workspace.file_at(path)).flatten();
        let view = View {
            first,
            ..View::default()
        };
        return Err(workspace.report(view).text(style()));
    }
    let checked = workspace.checked();
    let program = &checked.program;
    let component = match (wanted, &program.app) {
        (None, Some(_)) => None,
        _ => Some(choose(workspace, program, wanted).map_err(|why| why.text(style()))?),
    };
    let options = MonoOptions {
        tests: false,
        explores: false,
        specs: false,
        roots: component.iter().map(|path| Symbol::new(path)).collect(),
        ..MonoOptions::default()
    };
    let program = mono_with(program.clone(), &options)
        .map_err(|problem| problem_text(workspace.sources(), &problem))?;
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::default()
    };
    let project = workspace.project();
    let place =
        |asset: &mosaic_check::Asset| Some((asset.name.clone(), project.place_of_asset(asset)?));
    Ok(Loaded {
        program: opt(program, &options),
        component,
        sources: workspace.sources().clone(),
        assets: checked.assets.iter().filter_map(place).collect(),
        folder: workspace.package().folder.clone(),
    })
}

/// Finds the component to show, by its path: the wanted one, `Main`, `App`, or the first of those that need no values.
fn choose(
    workspace: &Workspace,
    program: &Program,
    wanted: Option<&str>,
) -> Result<String, Failure> {
    let files: Vec<_> = workspace.files().collect();
    let is_own =
        |comp: &&Component| matches!(comp.kind, CompKind::View) && files.contains(&comp.span.file);
    let mut own: Vec<&Component> = program.comps.iter().filter(is_own).collect();
    own.sort_by_key(|comp| (comp.span.file, comp.span.start));
    let names = |comps: &[&Component]| {
        let names: Vec<_> = comps.iter().map(|comp| comp.name.as_str()).collect();
        names.join(", ")
    };
    if let Some(wanted) = wanted {
        let is_it = |comp: &&&Component| comp.name.as_str() == wanted || comp.path == wanted;
        let found = own.iter().find(is_it).ok_or_else(|| {
            Failure::usage(format!("there is no component `{wanted}`"))
                .hint(format!("There are: {}", names(&own)))
        })?;
        return Ok(found.path.to_string());
    }
    let needs_nothing = |comp: &Component| comp.props.iter().all(|prop| prop.default.is_some());
    own.retain(|comp| needs_nothing(comp));
    let called = |name: &str| own.iter().find(|comp| comp.name.as_str() == name);
    if let Some(comp) = called("Main").or_else(|| called("App")) {
        return Ok(comp.path.to_string());
    }
    match own[..] {
        [] => Err(Failure::usage(
            "there is no `app`, and no component that can be shown without values",
        )
        .hint("Give the properties of one defaults, or add a component `Main` that uses it.")),
        [only] => Ok(only.path.to_string()),
        [first, ..] => {
            say(&format!(
                "Shows `{}`. `--component` chooses another one: {}\n",
                first.name,
                names(&own)
            ));
            Ok(first.path.to_string())
        }
    }
}

fn problem_text(sources: &SourceMap, problem: &Diagnostic) -> String {
    Report::new(
        sources,
        "the program",
        [problem],
        &|_| false,
        View::default(),
    )
    .text(style())
}

/// Why a program stopped, with the place.
pub fn stop_text(sources: &SourceMap, trap: &Trap) -> String {
    let Some(span) = trap.span() else {
        return Failure::tool(trap.to_string()).text(style());
    };
    let mut problem = Diagnostic::error(trap.code().name(), span, trap.message());
    if let Some(turn) = trap.turn() {
        problem = problem.note(format!("it happened during {turn}"));
    }
    if let Some([left, right]) = trap.sides() {
        problem = problem.note(format!("left is {left}, right is {right}"));
    }
    problem_text(sources, &problem)
}

/// What to say when a changed program goes on.
pub fn kept_text(kept: usize, lost: usize) -> String {
    let lost = match lost {
        0 => String::new(),
        lost => format!(", {lost} new"),
    };
    style().dim(&format!(
        "Loaded again: {} kept{lost}",
        count(kept, "value")
    )) + "\n"
}
