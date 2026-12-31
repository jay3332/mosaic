//! What `mosaic check` says about the real library and all examples, compiled by the checker.
//!
//! `MOSAIC_PROVE_SHOW=1` prints every message, `MOSAIC_PROVE_ONLY=Slider` looks at components with this in their name, and
//! `MOSAIC_PROVE_IN=checkout` at programs with this in their path. `MOSAIC_PROVE_STD=std` takes the library from that folder instead of the one
//! that is built into the checker, to try changes of it.

#![allow(missing_docs)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mosaic_base::{Diagnostic, render};
use mosaic_check::{Project, load};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{CompId, Program};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::Prover;

/// Of 100 components of the library, for how many the prover at least says whether everything fits. It was 66 on 28 December. On the 29th there were
/// 58 more, many of them hard, and it was 61: 211 of 344. The goal is 85.
const ANSWERED: usize = 60;

struct Example {
    name: String,
    project: Project,
    program: Program,
}

/// Something to look at: a component of a program, or its kernels.
struct Job<'e> {
    example: &'e Example,
    comp: Option<CompId>,
    name: String,
}

/// What was said about it.
struct Said {
    name: String,
    time: Duration,
    found: Vec<Diagnostic>,
}

impl Said {
    fn has(&self, code: &str) -> bool {
        self.found.iter().any(|found| found.code == code)
    }
}

fn wanted(variable: &str, name: &str) -> bool {
    std::env::var(variable).is_ok_and(|only| name.contains(&only))
        || std::env::var_os(variable).is_none()
}

/// Every `.mos` file in a folder that is a program by itself, and every package.
fn programs(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder can be read") {
        let path = entry.expect("the entry can be read").path();
        if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
            found.push(path);
        } else if path.is_dir() {
            programs(&path, found);
        }
    }
}

fn compile(name: String, mut project: Project) -> Example {
    if let Some(folder) = std::env::var_os("MOSAIC_PROVE_STD") {
        let files: Vec<_> = project
            .files()
            .filter(|file| project.is_std(*file))
            .collect();
        for file in files {
            let path = project.sources().file(file).path.clone();
            let path = Path::new(&folder).join(path.trim_start_matches("std/"));
            let text = std::fs::read_to_string(path).expect("a file of the library");
            project.set_file(file, text);
        }
    }
    let checked = mosaic_check::check(&project);
    let wrong = checked.diagnostics.iter().find(|found| found.is_error());
    if let Some(found) = wrong {
        panic!("{}", render::text(project.sources(), found, false));
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    Example {
        name,
        project,
        program,
    }
}

/// No component may take longer than this, on a computer that is several times slower than usual.
const LONGEST: Duration = Duration::from_secs(20);

/// Components of the examples with a `spec` that isn't decided, and why.
const OPEN: [&str; 3] = [
    // Whether one can play from every state: a game has too many.
    "apps/stack/src/main.mos Main",
    // The contrast of colors that are data.
    "ports/syncups/src/meeting_card.mos MeetingCard",
    "ports/syncups/src/sync_ups_list.mos SyncUpCard",
];

/// Components of the library with a view that sticks out on purpose, and why.
const STICKS_OUT: &[&str] = &[
    // The line under the tabs begins a bit further left, so that the words begin where the content does.
    "Tabs",
    // The next photo waits beside the stage, which cuts it off.
    "PhotoViewer",
    // A test of `PhotoViewer`.
    "Walk",
    // In a `Card`, rows reach out by its padding, so that their words begin where its other content does.
    "RowGroup",
    // The picture of a button at the start or the end of a `Bar` is where the content begins or ends, and the room around it is outside.
    "SidebarLayout",
    "DetailPanel",
    // It has a `DetailPanel`.
    "DetailLayout",
    // Its number is never longer than "99+", which only its user knows.
    "BottomItem",
    // The ring of what is in it needs room outside of what scrolls.
    "Carousel",
    // Tests of `Carousel`.
    "Doors",
    "Rooms",
    // Tests of `SwipeRow`: the row goes to the side and shows what is behind it. The line above the first one of a `RowGroup` is cut off.
    "OneMail",
    "ThreeActions",
    // A test of `ListRow` in a `RowGroup`, with that line.
    "Debt",
    // A test of `PullToRefresh`, whose rows reach out by the padding of a `Card`, as `ListRow` does.
    "Inbox",
    // The background under the pointer is wider than the line, as in `DisclosureLine`.
    "Disclosure",
    // The line between the panes can be taken a bit beside it too, also where it is at the edge.
    "SplitPane",
    // It is a `SplitPane`.
    "TwoParts",
    // A quiet one reaches out by its padding, so that its words begin where the content does.
    "Select",
    // In a `Card`, it reaches out by the padding of that, as `RowGroup` does.
    "ListRow",
    "RowList",
    "Table",
    // In a `RowGroup`, it is a `ListRow`.
    "Switch",
    // A test of `Table`.
    "Steps",
    // The `Popover` around it leaves it 336px. By itself, it gets 320px, and with text of twice the size it needs 322px.
    "TimeCells",
    // A test of `Rating`. With text of twice the size, the stars and the number of people have no room beside each other in 320px.
    "RatingInRow",
    // `Steps` shows them beside each other only if all titles have room.
    "NumberedStep",
    // By itself, it can be lower than its title. A `Dialog` and a `Sheet` are in a window, which is at least 256px high.
    "Panel",
    // It has the `Steps` of a form, which begin a bit further left for the same reason.
    "Booking",
    // The icon beside what is wrong is 1px lower, which looks right beside letters. In a theme whose lines are no higher than it, that is outside.
    "Segments",
];

/// Components of the library with a mistake that isn't put right yet. Nothing here is on purpose: what is put right leaves the list.
const MISTAKES: [&str; 1] = [
    // With letters that are larger than the room, the marks of a list are wider than it.
    "Items",
];

/// The library by itself, and all examples. Generic components of the library are only in programs that use them.
fn examples() -> Vec<Example> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = Vec::new();
    programs(&folder, &mut paths);
    paths.sort();
    let mut all = Vec::new();
    if wanted("MOSAIC_PROVE_IN", "std") {
        all.push(compile("std".into(), Project::new()));
    }
    for path in paths {
        let name = path.strip_prefix(&folder).expect("it is inside");
        let name = name.to_string_lossy().into_owned();
        if wanted("MOSAIC_PROVE_IN", &name) {
            all.push(compile(name, load(&path).project));
        }
    }
    all
}

/// The components of the library, each once, or those of the examples and their kernels.
fn jobs(examples: &[Example], of_library: bool) -> Vec<Job<'_>> {
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for example in examples {
        let sources = example.project.sources();
        for (id, comp) in example.program.comps.iter_enumerated() {
            let path = &sources.file(comp.span.file).path;
            if path.starts_with("std/") != of_library {
                continue;
            }
            let name = match of_library {
                true => format!("{path} {}", comp.name),
                false => format!("{}: {path} {}", example.name, comp.name),
            };
            if wanted("MOSAIC_PROVE_ONLY", &name) && seen.insert(name.clone()) {
                jobs.push(Job {
                    example,
                    comp: Some(id),
                    name,
                });
            }
        }
        if !of_library && std::env::var_os("MOSAIC_PROVE_ONLY").is_none() {
            jobs.push(Job {
                example,
                comp: None,
                name: format!("{}: kernels", example.name),
            });
        }
    }
    jobs
}

/// How long this thread has been running, which other programs matter less for than for the time.
fn at_work() -> Duration {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    let known = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let nanos = known.and_then(|text| text.split(' ').next()?.parse().ok());
    nanos.map_or_else(|| START.elapsed(), Duration::from_nanos)
}

fn look(job: &Job<'_>, options: Options) -> Said {
    let start = at_work();
    let sources = job.example.project.sources();
    let program = &job.example.program;
    let prover = Prover::new(program);
    let checker = Checker::new(&prover, sources, options);
    let found = match job.comp {
        Some(comp) => checker.component(comp),
        None => {
            let kernels = program.kernels.iter_enumerated();
            let own = kernels.filter(|(_, kernel)| {
                let file = program.funcs[kernel.reference].span.file;
                !sources.file(file).path.starts_with("std/")
            });
            own.flat_map(|(id, _)| checker.kernel(id)).collect()
        }
    };
    let time = at_work() - start;
    let messages: Vec<_> = found
        .iter()
        .map(|found| format!("{}: {}", found.code, found.message))
        .collect();
    let mut shown = format!("{}: {time:?} {}\n", job.name, messages.join("; "));
    if std::env::var_os("MOSAIC_PROVE_SHOW").is_some() {
        for found in &found {
            shown += &render::text(sources, found, false);
        }
    }
    print!("{shown}");
    Said {
        name: job.name.clone(),
        time,
        found,
    }
}

/// Looks at everything with all processors, and shows what took longest.
fn look_at_all(jobs: &[Job<'_>], options: Options) -> Vec<Said> {
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let work = || {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let said = look(job, options);
                    all.lock().expect("no thread stopped").push(said);
                }
            };
            // A component can be many calls deep.
            let thread = std::thread::Builder::new().stack_size(64 << 20);
            thread.spawn_scoped(scope, work).expect("a thread");
        }
    });
    let mut all = all.into_inner().expect("no thread stopped");
    all.sort_by_key(|said| std::cmp::Reverse(said.time));
    let slow = all.iter().take_while(|said| said.time > LONGEST);
    let slow: Vec<_> = slow.map(|said| (&said.name, said.time)).collect();
    assert!(slow.is_empty(), "these take too long: {slow:#?}");
    println!("The slowest ones:");
    for said in all.iter().take(8) {
        println!("  {}: {:?}", said.name, said.time);
    }
    all
}

/// Those about which something is said with this code.
fn with<'s>(all: &'s [Said], code: &str) -> Vec<&'s str> {
    let some = all.iter().filter(|said| said.has(code));
    let mut names: Vec<_> = some.map(|said| said.name.as_str()).collect();
    names.sort();
    names
}

#[test]
fn everything_in_the_library_fits() {
    let examples = examples();
    let options = Options {
        strict: true,
        fixes: false,
        ..Options::default()
    };
    let all = look_at_all(&jobs(&examples, true), options);
    let unknown = with(&all, "spec.unknown");
    println!(
        "{} of {} aren't known:\n{unknown:#?}",
        unknown.len(),
        all.len()
    );
    let refuted = with(&all, "spec.refuted");
    // `std/ui/navigation.mos Tabs<Source>` is `Tabs`.
    let short = |name: &'_ str| {
        let name = name.split_once(' ').map_or(name, |(_, name)| name);
        name.split('<').next().unwrap_or(name).to_owned()
    };
    let wrong: Vec<_> = (refuted.iter())
        .filter(|name| !STICKS_OUT.contains(&short(name).as_str()))
        .filter(|name| !MISTAKES.contains(&short(name).as_str()))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let exceptions = STICKS_OUT.iter().chain(&MISTAKES);
    let not_seen = exceptions.filter(|name| !refuted.iter().any(|r| short(r) == **name));
    // What isn't known may still stick out.
    let (open, fits): (Vec<&&str>, Vec<&&str>) =
        not_seen.partition(|name| unknown.iter().any(|u| short(u) == **name));
    println!("Exceptions for which there is no example any more: {open:?}");
    assert!(
        fits.is_empty(),
        "{fits:?} fit now, so they need no exception"
    );
    let known = all.len() - unknown.len();
    assert!(known * 100 >= all.len() * ANSWERED, "only {known}");
}

#[test]
fn examples_do_what_they_say() {
    let examples = examples();
    let all = look_at_all(&jobs(&examples, false), Options::default());
    let refuted = with(&all, "spec.refuted");
    let unknown = with(&all, "spec.unknown");
    println!("{} looked at", all.len());
    assert!(refuted.is_empty(), "{refuted:#?}");
    let is_open = |name: &&str| OPEN.iter().any(|open| name.ends_with(open));
    let new: Vec<_> = unknown.into_iter().filter(|name| !is_open(name)).collect();
    assert!(new.is_empty(), "{new:#?}");
}
