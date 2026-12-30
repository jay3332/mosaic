//! From files to a program that can run, again after each change.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_base::source::is_code_at;
use mosaic_base::{Diagnostic, FileId, SourceMap, Span};
use mosaic_interp::{Code, Trap};
use mosaic_ir::Program;
use mosaic_live::Hello;
use mosaic_package::canonical;
use mosaic_syntax::ast::ItemKind;
use mosaic_tools::build::no_scene;
use mosaic_tools::fix::fix;
use mosaic_tools::report;
use mosaic_tools::run::system::folder_for;
use mosaic_tools::stage::{Play, Refusal, Subject, Surroundings};
use mosaic_tools::watch::{Waker, Watcher};
use mosaic_tools::{Answer, Failure, Report, View, Workspace};

use crate::preview::PATIENCE;
use crate::tell;
use crate::trouble::Trouble;

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
pub const STACK: usize = 128 << 20;

/// How many problems lie over the program. Whoever has more corrects these first.
const SHOWN: usize = 20;

/// What to run, and what somebody has said about what is around it.
pub struct Source {
    pub workspace: Workspace,
    /// What somebody has named, as `stage::open` takes it.
    pub what: Option<String>,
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
    /// Services that nothing provides, each with what to do about it.
    pub missing: Vec<(String, String)>,
    /// For the places of stops.
    pub sources: SourceMap,
    /// Where the files are that `asset` names.
    pub assets: HashMap<String, PathBuf>,
    /// Where the program is opened, if not where it starts: `/message/1`.
    pub address: Option<String>,
    /// The folder with what the program keeps.
    pub data: PathBuf,
}

/// What has come of the files.
pub enum News {
    /// A program that runs.
    Program(Box<Loaded>),
    /// Mistakes, because of which there is none. They were told.
    Trouble(Trouble),
    /// What shows trouble in the window: `problems.mos`. It comes once.
    Problems(Box<Loaded>),
    /// Somebody has [asked](Order::Look) for it: what comes of the files as they were then has come before this.
    Looked,
}

/// What somebody wants done with the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Make all fixes that are certain.
    Fix,
    /// Look now whether they have changed, and say so with [`News::Looked`].
    Look,
}

/// The way to the thread that knows the files.
#[derive(Clone)]
pub struct Orders {
    orders: Sender<Order>,
    /// That thread sleeps while no file changes. This is there once it has files to wait for.
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Orders {
    /// Gives whether somebody will do it. The thread has ended if nobody watches.
    pub fn give(&self, order: Order) -> bool {
        let is_taken = self.orders.send(order).is_ok();
        let waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(waker) = &*waker {
            waker.wake();
        }
        is_taken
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
    let waker = Arc::new(Mutex::new(None));
    let wakes = waker.clone();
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
            what,
            mut subject,
            around,
        } = source;
        let mut watcher = Watcher::for_workspace(&workspace);
        *wakes.lock().unwrap_or_else(PoisonError::into_inner) = Some(watcher.waker());
        let mut is_first = true;
        let mut is_asked = false;
        loop {
            let play = subject
                .after_change(&workspace, what.as_deref())
                .map_err(Refusal::from)
                .and_then(|now| {
                    subject = now;
                    Play::new(&workspace, &subject, &around)
                });
            let news = match play.map(|play| (unshown(&workspace, &play), play)) {
                Ok((None, play)) => {
                    let assets = places_of_assets(&workspace, &play);
                    News::Program(Box::new(loaded(&workspace, play, assets)))
                }
                Ok((Some(trouble), _)) => News::Trouble(trouble),
                Err(refusal) => News::Trouble(trouble(&workspace, &refusal)),
            };
            // Pictures and fonts matter as much as the code that names them, also those that are missing.
            watcher.follow(&workspace);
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
            loop {
                if std::mem::take(&mut is_asked) && !send(News::Looked) {
                    return;
                }
                let is_other =
                    has_changed(&mut workspace, &mut watcher, &orders_here, &mut is_asked);
                if is_other {
                    break;
                }
            }
        }
    };
    let thread = thread::Builder::new().stack_size(STACK).spawn(work);
    thread.expect("the system gives a thread");
    (receiver, Orders { orders, waker }, bell)
}

/// The files of the program that shows what is wrong.
fn sheet() -> Workspace {
    let mut workspace = Workspace::in_memory("problems");
    workspace.set_modules(&[("problems.mos", include_str!("problems.mos"))]);
    workspace
}

/// The program that shows what is wrong. It is as right as the rest of this, but a mistake in it must not prevent somebody from working.
fn problems(terminal: bool) -> Option<Loaded> {
    let workspace = sheet();
    let subject = Subject::find(&workspace, "Problems").ok()?;
    let around = Surroundings {
        terminal,
        ..Surroundings::default()
    };
    let play = Play::new(&workspace, &subject, &around).ok()?;
    Some(loaded(&workspace, play, HashMap::new()))
}

/// Tells why there is no program, and gives what the window shows of it.
fn trouble(workspace: &Workspace, refusal: &Refusal) -> Trouble {
    match refusal {
        Refusal::Failure(failure) => {
            tell::failed(failure);
            Trouble::failure(failure)
        }
        Refusal::Errors(view) => reported(&workspace.report(*view)),
    }
}

/// Tells mistakes, and gives what the window shows of them.
fn reported(report: &Report<'_>) -> Trouble {
    tell::event("problems", report.json(), |style| report.text(style));
    let errors = report.problems.iter().filter(|problem| problem.is_error());
    let problems: Vec<Diagnostic> = errors.take(SHOWN).map(|error| (*error).clone()).collect();
    Trouble {
        others: report.errors - problems.len(),
        problems,
        sources: report.sources.clone(),
        fixable: report.fixable,
        is_stop: false,
    }
}

/// Tells what this program has that a terminal can't show, if it runs in one.
fn unshown(workspace: &Workspace, play: &Play) -> Option<Trouble> {
    if !play.around.terminal {
        return None;
    }
    let found = no_scene(&play.program, "programs in a terminal")?;
    let (sources, name) = (workspace.sources(), workspace.name());
    let report = Report::new(sources, name, [&found], &|_| false, View::default());
    Some(reported(&report))
}

/// Waits until files are different, and gives whether the program is. Meanwhile it does what somebody orders. `is_asked` says whether
/// somebody wanted to know it.
pub fn has_changed(
    workspace: &mut Workspace,
    watcher: &mut Watcher,
    orders: &Receiver<Order>,
    is_asked: &mut bool,
) -> bool {
    let order = Cell::new(None);
    let mut changed = watcher.wait(None, &|| {
        order.set(orders.try_recv().ok());
        order.get().is_none()
    });
    if let Some(Order::Look) = order.get() {
        *is_asked = true;
        changed = watcher.wait(Some(Duration::ZERO), &|| true);
    }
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
        Ok(false) if changed.iter().any(|p| !is_code_at(p)) => {
            workspace.forget();
            true
        }
        Ok(is_other) => is_other,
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
    let missing = play.open_services().iter();
    let missing = missing.map(|(service, all)| (service.clone(), provided(service, all)));
    let missing = missing.collect();
    let address = match play.subject {
        Subject::App(address) => address,
        Subject::Component { .. } | Subject::Test { .. } => None,
    };
    let id = play.program.app.as_ref().map(|app| app.id.clone());
    let id = id
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| workspace.name());
    Loaded {
        missing,
        program: own(play.program),
        component: play.setup.component,
        services: play.setup.services,
        sources: own(play.sources),
        assets,
        address,
        data: folder_for(&of_this_folder(&id, &workspace.package().folder)),
    }
}

/// What to do about a service that nothing provides.
fn provided(service: &str, all: &[String]) -> String {
    match all {
        [] => format!(
            "Write a `service Fake for {service} {{ … }}`, and run it with `--with {service}=Fake`."
        ),
        [one] => format!(
            "Run it with `--with {service}={one}`, or write `provide {service} = {one}()` into the `app`."
        ),
        all => {
            let all: Vec<_> = all
                .iter()
                .map(|by| format!("`--with {service}={by}`"))
                .collect();
            format!(
                "Run it with {}, or write one into the `app` with `provide`.",
                all.join(" or ")
            )
        }
    }
}

/// A name for what a program keeps, with a part that its folder decides. The same program may be in two folders, such as two states of its repository, and
/// two files with the same name are two programs. None of them should find what another one has stored.
fn of_this_folder(name: &str, folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
    // FNV: it is the same with each version of the command.
    let hash = folder
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{name}-{:08x}", hash as u32)
}

/// Where the files are that the program names with `asset`.
fn places_of_assets(workspace: &Workspace, play: &Play) -> HashMap<String, PathBuf> {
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

/// Whether the `app` of the package has `run`, so it is a program for the command line.
pub fn is_command(workspace: &Workspace) -> bool {
    workspace.files().any(|file| {
        let items = &workspace.project().parsed(file).module.items;
        items.iter().any(|item| match &item.kind {
            ItemKind::App(app) => app.settings.iter().any(|(name, _)| name.name == "run"),
            _ => false,
        })
    })
}

/// What is shown, for messages: `garden`, `Card of garden`, `/articles/1 of garden`.
pub fn title(workspace: &Workspace, subject: &Subject) -> String {
    let package = workspace.name();
    match subject {
        Subject::App(None) => package,
        // The one that programs without an `app` begin with.
        Subject::Component { name, .. } if name == "App" && !package.is_empty() => package,
        Subject::App(Some(address)) => format!("{address} of {package}"),
        // A file is often called like what is in it.
        Subject::Component { name, .. }
            if package.is_empty() || package.replace('_', "").eq_ignore_ascii_case(name) =>
        {
            name.clone()
        }
        Subject::Component { name, .. } | Subject::Test { name, .. } => {
            format!("{name} of {package}")
        }
    }
}

/// Whether a program stopped because nothing provides a service.
pub fn is_about(message: &str, service: &str) -> bool {
    message.contains(&format!("`{service}`"))
}

/// Who the program is, for tools that look for it.
pub fn hello(workspace: &Workspace, subject: &Subject) -> Hello {
    let folder = workspace.package().folder.as_path();
    let folder = canonical(folder).unwrap_or_else(|_| folder.to_owned());
    // Messages write files as they are seen from where somebody is.
    let inside = |file: FileId| {
        let place = canonical(workspace.place(file)?).ok()?;
        let inside = place.strip_prefix(&folder).ok()?;
        Some(inside.to_string_lossy().replace('\\', "/"))
    };
    let app = workspace.files().find_map(|file| {
        let items = &workspace.project().parsed(file).module.items;
        items.iter().find_map(|item| match &item.kind {
            ItemKind::App(app) => Some((app.name.name.to_string(), file)),
            _ => None,
        })
    });
    let (name, what) = match (subject, app) {
        (Subject::Component { name, file: path }, _) => {
            let sources = workspace.sources();
            let mut files = workspace.files();
            let file = files.find(|file| sources.file(*file).path == *path);
            // One of the library has no place.
            let what = file.and_then(inside).unwrap_or_else(|| path.clone());
            (name.clone(), what)
        }
        (Subject::App(_) | Subject::Test { .. }, Some((name, file))) => {
            // The folder says it all if there is a package.
            let is_package = workspace.package().manifest.is_some();
            let what = inside(file).filter(|_| !is_package);
            (name, what.unwrap_or_default())
        }
        (Subject::App(_) | Subject::Test { .. }, None) => (workspace.name(), String::new()),
    };
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Hello {
        name,
        folder: folder.to_string_lossy().into_owned(),
        what,
        since: since.unwrap_or_default().as_secs(),
        ..Hello::default()
    }
}

/// Tells why a program stopped, and gives what the window shows of it. `missing` are the services that nothing provides. If it
/// `was_ended`, somebody has pressed Ctrl+C while it was busy.
pub fn stop(
    sources: &SourceMap,
    trap: &Trap,
    missing: &[(String, String)],
    was_ended: bool,
) -> Trouble {
    let message = match trap.code() {
        Code::Interrupted if was_ended => "this was still running when it was ended".to_owned(),
        // Nobody but the watchdog interrupts a program here.
        Code::Interrupted => {
            let time = PATIENCE.as_secs();
            format!("this was still running after {time} seconds, so it was stopped")
        }
        _ => trap.message().to_owned(),
    };
    let found = why(sources, trap, message, missing);
    tell_stop("stopped", sources, trap, &found);
    Trouble {
        problems: vec![found],
        sources: sources.clone(),
        is_stop: true,
        ..Trouble::default()
    }
}

/// Tells why code of a program stopped when it was ended for a change. `sources` are those from before the change, with which nothing is shown any
/// more, so this is for the terminal only.
pub fn late_stop(sources: &SourceMap, trap: &Trap, missing: &[(String, String)]) {
    let found = why(sources, trap, trap.message().to_owned(), missing);
    let found = found.note("the changed program goes on without this");
    tell_stop("late_stop", sources, trap, &found);
}

fn why(
    sources: &SourceMap,
    trap: &Trap,
    message: String,
    missing: &[(String, String)],
) -> Diagnostic {
    let place = report::stop_place(sources, trap, |span| report::is_of_program(sources, span));
    let (span, inside) = place.unwrap_or_default();
    let mut found = Diagnostic::error(trap.code().name(), span, message);
    found.notes.extend(inside);
    if let Some([left, right]) = trap.sides() {
        found = found.note(format!("left is {left}, right is {right}"));
    }
    if let Some(turn) = trap.turn() {
        found = found.note(format!("it happened during {turn}"));
    }
    let mut missing = missing.iter();
    let hint = missing.find(|(service, _)| is_about(trap.message(), service));
    match hint {
        Some((_, hint)) => found.note(hint),
        None => found,
    }
}

fn tell_stop(event: &str, sources: &SourceMap, trap: &Trap, found: &Diagnostic) {
    if found.span == Span::default() {
        let failure = Failure::tool(trap.message());
        tell::failed(&found.notes.iter().fold(failure, Failure::hint));
    } else {
        let json = mosaic_tools::report::json(sources, found);
        tell::event(event, json, |style| {
            mosaic_tools::report::text(sources, found, style)
        });
    }
}

#[cfg(test)]
mod tests {
    use mosaic_tools::{Style, View};

    use super::*;

    #[test]
    fn a_program_in_another_folder_keeps_its_own_things() {
        let here = of_this_folder("org.example.notes", Path::new("/work/notes"));
        let there = of_this_folder("org.example.notes", Path::new("/work/notes-2"));
        assert_ne!(here, there);
        assert_eq!(
            here,
            of_this_folder("org.example.notes", Path::new("/work/notes"))
        );
        assert!(here.starts_with("org.example.notes-"), "{here}");
    }

    /// If it had one, `run` would go on without it, and nobody would see what is wrong with a program.
    #[test]
    fn what_shows_mistakes_has_none() {
        let workspace = sheet();
        let report = workspace.report(View::default());
        assert!(report.is_ok(), "{}", report.text(Style::default()));
        assert!(problems(false).is_some() && problems(true).is_some());
    }
}
