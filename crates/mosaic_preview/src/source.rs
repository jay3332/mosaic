//! From files to a program that can run, again after each change.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::thread;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap};
use mosaic_interp::Trap;
use mosaic_ir::Program;
use mosaic_syntax::ast::ItemKind;
use mosaic_tools::report::{Report, View};
use mosaic_tools::stage::{Play, Refusal, Subject, Surroundings};
use mosaic_tools::watch::Watcher;
use mosaic_tools::{Answer, Workspace};

use crate::tell;

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
const STACK: usize = 128 << 20;

/// What to run, and what somebody has said about what is around it.
pub struct Source {
    pub workspace: Workspace,
    pub subject: Subject,
    pub around: Surroundings,
}

/// A program without mistakes, with what is needed to run it.
pub struct Loaded {
    pub program: Program,
    /// The path of the component to show. Nothing for the `app` of the program.
    pub component: Option<String>,
    /// What implements services that the program doesn't provide itself.
    pub services: Vec<(String, String)>,
    /// For the places of stops.
    pub sources: SourceMap,
    /// Where the files are that `asset` names.
    pub assets: HashMap<String, PathBuf>,
    /// The folder of the package.
    pub folder: PathBuf,
}

/// What has come of the files.
pub enum News {
    /// A program that runs.
    Program(Box<Loaded>),
    /// The files have mistakes. They were told.
    Problems,
}

/// Wakes the window when there are news, once there is a window.
pub type Bell = Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>;

/// Rings.
pub fn ring(bell: &Bell) {
    if let Some(wake) = bell.get() {
        wake();
    }
}

/// Loads a program on a thread of its own, and again whenever a file changes. What is wrong with it is told there. The channel ends when
/// nothing more will come: after the first try if nobody `watches`.
pub fn load(source: Source, watches: bool) -> (Receiver<News>, Bell) {
    let (sender, receiver) = channel();
    let bell = Bell::default();
    let window = bell.clone();
    let work = move || {
        let Source {
            mut workspace,
            subject,
            around,
        } = source;
        let mut watcher = Watcher::for_sources(workspace.watched());
        loop {
            let news = match Play::new(&workspace, &subject, &around) {
                Ok(play) => {
                    let assets = assets(&workspace, &play);
                    // Pictures and fonts matter as much as the code that names them.
                    let mut places = workspace.watched();
                    places.extend(assets.values().cloned());
                    places.sort();
                    watcher.set_places(places);
                    News::Program(Box::new(loaded(&workspace, play, assets)))
                }
                Err(refusal) => {
                    tell_refusal(&workspace, refusal);
                    News::Problems
                }
            };
            if sender.send(news).is_err() {
                return;
            }
            ring(&window);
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

fn tell_refusal(workspace: &Workspace, refusal: Refusal) {
    match refusal {
        Refusal::Failure(failure) => tell::failed(&failure),
        Refusal::Errors(view) => {
            let report = workspace.report(view);
            tell::event("problems", report.json(), |style| report.text(style));
        }
    }
}

/// Waits until files are different, and gives whether the program is.
fn has_changed(workspace: &mut Workspace, watcher: &mut Watcher) -> bool {
    let changed = watcher.wait(None, &|| true);
    match workspace.refresh() {
        Ok(is_other) => {
            // Files without code matter by being there.
            is_other
                || changed
                    .iter()
                    .any(|place| workspace.file_at(place).is_none())
        }
        // The package is gone. It may come back, as it does when somebody goes to another commit.
        Err(failure) => {
            tell::failed(&failure);
            false
        }
    }
}

fn loaded(workspace: &Workspace, play: Play, assets: HashMap<String, PathBuf>) -> Loaded {
    fn own<T: Clone>(shared: std::rc::Rc<T>) -> T {
        std::rc::Rc::unwrap_or_clone(shared)
    }
    Loaded {
        program: own(play.program),
        component: play.setup.component,
        services: play.setup.services,
        sources: own(play.sources),
        assets,
        folder: workspace.package().folder.clone(),
    }
}

/// Where the files are that the program names with `asset`.
fn assets(workspace: &Workspace, play: &Play) -> HashMap<String, PathBuf> {
    let project = workspace.project();
    let place =
        |asset: &mosaic_check::Asset| Some((asset.name.clone(), project.place_of_asset(asset)?));
    play.assets.iter().filter_map(place).collect()
}

/// What the `app` of the package is made for, or nothing if it doesn't say.
pub fn targets(workspace: &Workspace) -> Vec<String> {
    let items = workspace.files().flat_map(|file| {
        let module = &workspace.project().parsed(file).module;
        module.items.iter()
    });
    let targets = items.filter_map(|item| match &item.kind {
        ItemKind::App(app) => Some(app.targets.iter().map(|target| target.name.to_string())),
        _ => None,
    });
    targets.flatten().collect()
}

/// What is shown, for messages: `garden`, `Card in garden`, `/articles/1 of garden`.
pub fn title(workspace: &Workspace, subject: &Subject) -> String {
    let package = workspace.name();
    match subject {
        Subject::App(None) => package,
        Subject::App(Some(address)) => format!("{address} of {package}"),
        Subject::Component { name, .. } if package.is_empty() => name.clone(),
        Subject::Component { name, .. } => format!("{name} of {package}"),
    }
}

/// Why a program stopped, with the place.
pub fn stop(sources: &SourceMap, trap: &Trap) -> Diagnostic {
    let mut problem = Diagnostic::error(
        trap.code().name(),
        trap.span().unwrap_or_default(),
        trap.message(),
    );
    if let Some(turn) = trap.turn() {
        problem = problem.note(format!("it happened during {turn}"));
    }
    if let Some([left, right]) = trap.sides() {
        problem = problem.note(format!("left is {left}, right is {right}"));
    }
    let _ = sources;
    problem
}

/// Tells why a program stopped.
pub fn tell_stop(sources: &SourceMap, trap: &Trap) {
    let problem = stop(sources, trap);
    if trap.span().is_none() {
        return tell::failed(&mosaic_tools::Failure::tool(trap.to_string()));
    }
    let json: Json = mosaic_tools::report::json(sources, &problem);
    tell::event("stopped", json, |style| {
        let text = Report::new(
            sources,
            "the program",
            [&problem],
            &|_| false,
            View::default(),
        );
        text.text(style)
    });
}
