//! Every component of the standard library and of the examples, compiled by the checker and shown: none may stop the program or have what
//! [`mosaic_scene::Scene::problems`] finds. `SHOW=Name` prints the trees of the components with that name, and `PICTURES=folder` writes
//! their pictures.

mod commands;
mod looks;
mod theme;

use std::path::Path;
use std::rc::Rc;

use mosaic_check::{Project, load};
use mosaic_interp::Options;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Session, Setup};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{CompKind, Program};
use mosaic_scene::{Problem, ProblemKind, Size};

/// What is known to be wrong in the sources: the component, and how the message begins.
const KNOWN: [(&str, &str); 21] = [
    // Alone it is as wide as the window, and then four by three is more than the height of it.
    ("CameraView", "Image image \"Label\" reaches 160px"),
    // The rows of a table and the entries of a side panel touch the edge of what scrolls them.
    ("App", "Scroll with \"Name\" cuts off the focus ring"),
    ("App", "Scroll with \"Overview\" cuts off the focus ring"),
    // The same `App` in its window.
    (
        "Dashboard.Main",
        "Scroll with \"Name\" cuts off the focus ring",
    ),
    (
        "Dashboard.Main",
        "Scroll with \"Overview\" cuts off the focus ring",
    ),
    // The buttons are in a row with `clip`.
    (
        "NumberField",
        "Row stepper \"Label\" cuts off the focus ring",
    ),
    // The yellow of `color.warning` on a light surface.
    ("App", "The outline of Box radio \"Ink 5\" has a contrast"),
    ("Rating", "Icon has a contrast"),
    // Drawing by hand needs something to point with.
    ("App", "Box image \"Drawing with 0 lines\" listens to"),
    // The tools of the drawing example need more than 390px.
    ("App", "Box button \"Redo\" reaches"),
    // Lines drawn by hand are what their way is, which only a pointer has.
    (
        "App",
        "Box image \"Drawing with 0 lines\" listens to `pointer_down`",
    ),
    // It has a hairline below it, in place of an outline.
    ("CommandPalette", "The outline of TextInput"),
    // Only one day of a calendar is reached with Tab. This one alone isn't it.
    ("DateCell", "Box button \"Label\" listens to `click`"),
    // The arrow keys do the same in the field around it.
    ("StepButton", "Box button listens to `click`"),
    // The arrow keys lead from the field to its chips.
    ("PickedChip", "Row button \"Remove The first draft"),
    // Only a finger pushes a row aside. The menu in it does the same.
    ("SwipeRow", "Box listens to `pointer_down`"),
    // The rows of a table touch the edge of what scrolls them here, too.
    ("ManyBills", "Scroll with \"Few\" cuts off the focus ring"),
    // Drawing by hand needs something to point with.
    ("App", "Box image \"Drawing with 0 lines\" listens to"),
    // The addresses are made up.
    ("Link", "\"Href\" in Text link"),
    ("NavItem", "\"Href\" in Row link"),
    ("Breadcrumbs", "\"Quarterly report\" in Text link"),
];

fn compile(project: &Project) -> Rc<Program> {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        panic!(
            "{}",
            mosaic_base::render::text(project.sources(), found, false)
        );
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::default()
    };
    Rc::new(opt(program, &options))
}

fn options() -> Options {
    Options {
        step_limit: Some(100_000_000),
        ..Options::default()
    }
}

/// Services that stand in for those that a component needs, by the names of the examples' own.
fn services(program: &Program) -> Vec<(String, String)> {
    [("payments", "Bank"), ("http", "FakeHttp")]
        .into_iter()
        .filter(|(_, wanted)| program.comps.iter().any(|c| c.name.as_str() == *wanted))
        .map(|(service, by)| (service.to_owned(), by.to_owned()))
        .collect()
}

/// Whether a problem comes from showing something alone, with values that are made up: it has no content or no name, its links are words, and
/// it touches the edge of the window.
fn is_from_showing_alone(problem: &Problem) -> bool {
    use ProblemKind::{Empty, Link, NoName};
    matches!(problem.kind, Empty | NoName | Link)
        || problem.message.starts_with("the window cuts off")
}

/// Shows every component that is declared in files for which `is_wanted` holds, and lists what is wrong.
fn show(project: &Project, is_wanted: &dyn Fn(&str) -> bool) -> (usize, Vec<String>) {
    let program = compile(project);
    let (mut count, mut wrong) = (0, Vec::new());
    for comp in &program.comps {
        let path = &project.sources().file(comp.span.file).path;
        if !matches!(comp.kind, CompKind::View) || !is_wanted(path) {
            continue;
        }
        count += 1;
        for (width, dark, rtl) in [
            (390.0, false, false),
            (1280.0, true, false),
            (390.0, false, true),
        ] {
            let mut setup = Setup {
                component: Some(comp.path.to_string()),
                size: Size::new(width, 800.0),
                tokens: theme::tokens(&program, dark),
                services: services(&program),
                ..Setup::default()
            };
            (setup.look.dark, setup.look.rtl) = (dark, Some(rtl));
            let name = format!("{path} {} {width} dark {dark} rtl {rtl}", comp.name);
            let platform = Box::new(Memory::default());
            let mut session = match Session::start(program.clone(), platform, setup, options()) {
                Ok(session) => session,
                // What takes things of any kind needs functions, which can't be made up. The tests of the library show it.
                Err(why) if comp.name.as_str().contains('<') && why.0.contains("needs a value") => {
                    break;
                }
                // These get functions. `ColorField` and `Table` show them.
                Err(why)
                    if ["ColorTrack", "ManyRows", "many_rows"].contains(&comp.name.as_str())
                        && why.0.contains("needs a value") =>
                {
                    break;
                }
                // The parts of a `Markdown` get a look with functions, or the view that they show.
                Err(why)
                    if path.starts_with("std/ui/markdown") && why.0.contains("needs a value") =>
                {
                    break;
                }
                // A program for the command line, which shows nothing: it needs its `main`.
                Err(why)
                    if path == "std/core/cli.mos" && why.0.contains("needs a value for `run`") =>
                {
                    break;
                }
                Err(why) => {
                    wrong.push(format!("{name}: {why}"));
                    break;
                }
            };
            if std::env::var("SHOW").is_ok_and(|wanted| comp.name.as_str() == wanted) {
                println!("{name}\n{}", session.tree());
            }
            if let Ok(folder) = std::env::var("PICTURES") {
                let file = format!("{}-{width}-{dark}-{rtl}.png", comp.path);
                std::fs::write(Path::new(&folder).join(file), session.png()).unwrap();
            }
            if let Some(trap) = session.stopped() {
                let at = trap.span().map(|span| project.sources().locate(span));
                wrong.push(format!(
                    "{name} stops at {}: {trap}",
                    at.unwrap_or_default()
                ));
                continue;
            }
            for problem in session.problems(false) {
                let is_known = |(known, what): &(&str, &str)| {
                    comp.name.as_str() == *known && problem.message.starts_with(what)
                };
                if !is_from_showing_alone(&problem) && !KNOWN.iter().any(is_known) {
                    wrong.push(format!(
                        "{name}: {} {}",
                        problem.kind.name(),
                        problem.message
                    ));
                }
            }
        }
    }
    (count, wrong)
}

#[test]
fn library() {
    let (count, wrong) = show(&Project::new(), &|path| path.starts_with("std/"));
    assert!(count > 50, "{count}");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn examples() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "mos"))
        .collect();
    files.sort();
    let (mut count, mut wrong) = (0, Vec::new());
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        // Its pictures and sounds lie beside it.
        let shown = show(&load(&file).project, &|path| {
            path.ends_with(&format!("examples/{name}"))
        });
        count += shown.0;
        wrong.extend(shown.1);
    }
    assert!(count > 10, "{count}");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
