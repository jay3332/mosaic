//! From files to a program that can run, again after each change.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::thread;

use mosaic_base::{Diagnostic, SourceMap, Span};
use mosaic_interp::Trap;
use mosaic_ir::Program;
use mosaic_syntax::ast::ItemKind;
use mosaic_tools::fix::fix;
use mosaic_tools::stage::{Play, Refusal, Subject, Surroundings};
use mosaic_tools::watch::Watcher;
use mosaic_tools::{Answer, Failure, Style, Workspace};

use crate::tell;

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
const STACK: usize = 128 << 20;

/// How many problems lie over the program. Whoever has more corrects these first.
const SHOWN: usize = 20;
/// How many letters are next to each other in the window.
const WIDTH: usize = 88;

/// What to run, and what somebody has said about what is around it.
pub struct Source {
    pub workspace: Workspace,
    pub subject: Subject,
    pub around: Surroundings,
}

/// A program without mistakes, with what is needed to run it.
#[derive(Clone)]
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
    /// Mistakes, because of which there is none. They were told.
    Trouble(Trouble),
    /// What shows trouble in the window: `problems.mos`. It comes once.
    Problems(Box<Loaded>),
}

/// Why there is no program, or why it has stopped.
#[derive(Clone, Debug, Default)]
pub struct Trouble {
    pub problems: Vec<Problem>,
    /// How many there are besides.
    pub others: usize,
    /// How many can be fixed with certainty.
    pub fixable: usize,
    /// The program has stopped.
    pub is_stop: bool,
}

/// One mistake, in words for the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub text: String,
    /// `src/main.mos:12:9`, or nothing.
    pub place: String,
    /// The lines around it.
    pub code: String,
}

/// What somebody wants done with the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Make all fixes that are certain.
    Fix,
}

/// The way to the thread that knows the files.
#[derive(Clone)]
pub struct Orders(Sender<Order>);

impl Orders {
    pub fn give(&self, order: Order) {
        // It has ended if nobody watches.
        let _ = self.0.send(order);
    }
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
pub fn load(source: Source, watches: bool) -> (Receiver<News>, Orders, Bell) {
    let (sender, receiver) = channel();
    let (orders, orders_here) = channel();
    let bell = Bell::default();
    let window = bell.clone();
    let send = move |news| {
        let is_heard = sender.send(news).is_ok();
        ring(&window);
        is_heard
    };
    let work = move || {
        let Source {
            mut workspace,
            subject,
            around,
        } = source;
        let mut watcher = Watcher::for_sources(workspace.watched());
        let mut is_first = true;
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
                Err(refusal) => News::Trouble(trouble(&workspace, &refusal)),
            };
            if !send(news) || !watches {
                return;
            }
            // The program is there already, so nobody waits for this.
            if std::mem::take(&mut is_first)
                && let Some(problems) = problems(around.terminal)
                && !send(News::Problems(Box::new(problems)))
            {
                return;
            }
            while !has_changed(&mut workspace, &mut watcher, &orders_here) {}
        }
    };
    let thread = thread::Builder::new().stack_size(STACK).spawn(work);
    thread.expect("the system gives a thread");
    (receiver, Orders(orders), bell)
}

/// The program that shows what is wrong. It is as right as the rest of this, but a mistake in it must not prevent somebody from working.
fn problems(terminal: bool) -> Option<Loaded> {
    let mut workspace = Workspace::in_memory("problems");
    workspace.set_modules(&[("problems.mos", include_str!("problems.mos"))]);
    let subject = Subject::find(&workspace, "Problems").ok()?;
    let around = Surroundings {
        terminal,
        ..Surroundings::default()
    };
    let play = Play::new(&workspace, &subject, &around).ok()?;
    Some(loaded(&workspace, play, HashMap::new()))
}

/// Tells why there is no program, and gives it in words for the window.
fn trouble(workspace: &Workspace, refusal: &Refusal) -> Trouble {
    match refusal {
        Refusal::Failure(failure) => {
            tell::failed(failure);
            Trouble {
                problems: vec![Problem {
                    text: sentence(&failure.message),
                    place: String::new(),
                    code: failure.hints.join("\n"),
                }],
                ..Trouble::default()
            }
        }
        Refusal::Errors(view) => {
            let report = workspace.report(*view);
            tell::event("problems", report.json(), |style| report.text(style));
            let errors = report.problems.iter().filter(|problem| problem.is_error());
            let shown: Vec<Problem> = errors
                .take(SHOWN)
                .map(|error| problem(workspace.sources(), error))
                .collect();
            Trouble {
                others: report.errors - shown.len(),
                problems: shown,
                fixable: report.fixable,
                is_stop: false,
            }
        }
    }
}

/// Puts a problem into words for the window.
fn problem(sources: &SourceMap, problem: &Diagnostic) -> Problem {
    let style = Style {
        width: Some(WIDTH),
        ..Style::default()
    };
    let text = mosaic_tools::report::text(sources, problem, style);
    // The first line is the message and the second the place, which are shown by themselves.
    let lines: Vec<&str> = text.lines().skip(2).collect();
    let has_place = problem.span != Span::default();
    Problem {
        text: sentence(&problem.message),
        place: match has_place {
            true => sources.locate(problem.span),
            false => String::new(),
        },
        code: match has_place {
            true => lines.join("\n"),
            false => problem.notes.join("\n"),
        },
    }
}

/// With a capital letter at the start, unless it begins with something from the program.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Waits until files are different, and gives whether the program is. Meanwhile it does what somebody orders.
fn has_changed(workspace: &mut Workspace, watcher: &mut Watcher, orders: &Receiver<Order>) -> bool {
    let order = Cell::new(None);
    let changed = watcher.wait(None, &|| {
        order.set(orders.try_recv().ok());
        order.get().is_none()
    });
    if let Some(Order::Fix) = order.get() {
        match fix(workspace, false) {
            Ok(fixes) => {
                for fix in &fixes.applied {
                    tell::note(&format!("{}:{}: {}", fix.file, fix.line, fix.title));
                }
            }
            Err(failure) => tell::failed(&failure),
        }
        // The workspace knows the new texts already.
        return true;
    }
    match workspace.refresh() {
        // Files without code matter by being there.
        Ok(is_other) => is_other || changed.iter().any(|p| workspace.file_at(p).is_none()),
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

/// Tells why a program stopped, and gives it in words for the window.
pub fn stop(sources: &SourceMap, trap: &Trap) -> Trouble {
    let mut found = Diagnostic::error(
        trap.code().name(),
        trap.span().unwrap_or_default(),
        trap.message(),
    );
    if let Some([left, right]) = trap.sides() {
        found = found.note(format!("left is {left}, right is {right}"));
    }
    if let Some(turn) = trap.turn() {
        found = found.note(format!("it happened during {turn}"));
    }
    if found.span == Span::default() {
        tell::failed(&Failure::tool(trap.to_string()));
    } else {
        let json = mosaic_tools::report::json(sources, &found);
        tell::event("stopped", json, |style| {
            mosaic_tools::report::text(sources, &found, style)
        });
    }
    Trouble {
        problems: vec![problem(sources, &found)],
        is_stop: true,
        ..Trouble::default()
    }
}
