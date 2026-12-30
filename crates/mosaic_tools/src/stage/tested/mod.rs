//! What a test has on the screen at its end, or where it fails, for `mosaic tree --test` and `mosaic render --test`.
//!
//! A test that renders something is also a sample of it: somebody has written down how to get there. So there is no other way to write
//! samples. The test runs as `mosaic test` runs it, with the same limits, and passes or fails here as it does there. Only then its windows
//! are given another size or other colors, if somebody asks for them.

use std::path::Path;

use mosaic_base::source::is_code;
use mosaic_base::{FileId, SourceMap};
use mosaic_interp::platform::Platform;
use mosaic_interp::tools::Session;
use mosaic_interp::{Options, Trap};
use mosaic_live::{Moment, Problem, Spot};
use mosaic_paint::Pixmap;
use mosaic_scene::{Called, NodeId, Place, Str};
use mosaic_syntax::ast::ItemKind;

use super::offstage::Offstage;
use super::subject::{is_name, items};
use super::{Play, Subject, Surroundings};
use crate::answer::Failure;
use crate::workspace::Workspace;
use crate::{report, test};

#[cfg(test)]
mod tests;

/// Opens the program that is meant, and finds a test in it.
///
/// | Written | Meant |
/// | --- | --- |
/// | nothing | A test of the package around the current folder |
/// | `src/cards.mos`, `examples/mail` | A test in this file, folder or package |
/// | `InviteRow` | What is inside of this component in a test of the package |
/// | `src/cards.mos:InviteRow` | The same for a component of this file. Tests in there come first |
///
/// The name of the test can be a part of it, if only one has it.
pub fn open_test(what: Option<&str>, test: &str) -> Result<(Workspace, Subject), Failure> {
    let is_place = |text: &str| is_code(text) || Path::new(text).exists();
    let (place, component) = match what {
        None => (None, None),
        Some(what) if is_place(what) && !is_name(what) => (Some(what), None),
        Some(what) => match what.rsplit_once(':') {
            Some((place, name)) if is_place(place) => (Some(place), Some(name)),
            _ => (None, Some(what)),
        },
    };
    let place = place.map(Path::new);
    let workspace = Workspace::open(place.unwrap_or(".".as_ref()))?;
    let subject = Subject::of_test(&workspace, place, component, test)?;
    Ok((workspace, subject))
}

impl Subject {
    /// The end of a test in a program that is open. `place` is a file or folder of it, and `component` has the name of what is to be seen of
    /// the test. See [`open_test`].
    pub fn of_test(
        workspace: &Workspace,
        place: Option<&Path>,
        component: Option<&str>,
        test: &str,
    ) -> Result<Self, Failure> {
        let mut files = workspace.files_in(place);
        let mut inside = None;
        if let Some(name) = component {
            if name.starts_with('/') {
                let message =
                    format!("`{name}` is an address of the app, and a test has none of its own");
                return Err(Failure::usage(message)
                    .hint("Leave it out, or name a component that the test shows."));
            }
            let file = place.and_then(|place| workspace.file_at(place));
            inside = Some(Self::component_in_test(workspace, file, name)?);
            let is_there = |(_, name): &(FileId, &str)| name.contains(test);
            if !tests(workspace, &files).iter().any(is_there) {
                files = workspace.files().collect();
            }
        }
        let (file, name) = find(workspace, &files, test)?;
        Ok(Self::Test {
            file: workspace.sources().file(file).path.clone(),
            name,
            inside,
        })
    }
}

/// The tests of some files.
fn tests<'a>(workspace: &'a Workspace, files: &[FileId]) -> Vec<(FileId, &'a str)> {
    let items = items(workspace, files.iter().copied());
    let tests = items.filter_map(|(file, item)| match &item.kind {
        ItemKind::Test(test) => Some((file, test.name.value.as_str())),
        _ => None,
    });
    tests.collect()
}

/// The names of the tests of a package, each with its file, for completions.
pub fn test_names(workspace: &Workspace) -> Vec<(String, String)> {
    let files: Vec<FileId> = workspace.files().collect();
    let all = tests(workspace, &files).into_iter();
    all.map(|(file, name)| (name.to_owned(), workspace.sources().file(file).path.clone()))
        .collect()
}

/// The test with a name, or the only one that has this in its name.
fn find(workspace: &Workspace, files: &[FileId], test: &str) -> Result<(FileId, String), Failure> {
    let path = |file: FileId| &workspace.sources().file(file).path;
    let of = match files {
        [file] => format!("`{}`", path(*file)),
        _ => workspace.name(),
    };
    let all = tests(workspace, files);
    let mut found: Vec<_> = all.iter().filter(|(_, name)| *name == test).collect();
    if let [(_, _), _, ..] = found[..] {
        let places = found.iter().map(|(file, _)| format!("`{}`", path(*file)));
        let mut places: Vec<_> = places.collect();
        places.dedup();
        if places.len() == 1 {
            // Two in one file are a mistake, and the stage tells it.
            return Ok((found[0].0, test.to_owned()));
        }
        let failure = Failure::usage(format!("several tests of {of} are called `{test}`"));
        return Err(failure.hint(format!("Name the file too: {}.", places.join(", "))));
    }
    if found.is_empty() {
        found = all.iter().filter(|(_, name)| name.contains(test)).collect();
    }
    if let [(file, name)] = found[..] {
        return Ok((*file, (*name).to_owned()));
    }
    if !found.is_empty() {
        let failure = Failure::usage(format!("several tests of {of} have `{test}` in their name"));
        return Err(failure.hint(format!("Name one: {}.", test::listed(&names(&found)))));
    }
    if let Some(broken) = files.iter().find(|file| workspace.has_errors_in([**file])) {
        // What is wrong says more than that nothing was found, and the stage tells it.
        return Ok((*broken, test.to_owned()));
    }
    if all.is_empty() {
        let failure = Failure::usage(format!("{of} has no tests"));
        return Err(failure.hint("One is `test \"a long name\" { render App() }`."));
    }
    Err(test::no_such_test(
        &of,
        &names(&all.iter().collect::<Vec<_>>()),
        test,
    ))
}

fn names<'a>(tests: &[&(FileId, &'a str)]) -> Vec<&'a str> {
    tests.iter().map(|(_, name)| *name).collect()
}

/// Says no to what would be another test: the test itself says what its components get.
pub(super) fn fits(around: &Surroundings) -> Result<(), Failure> {
    let usual = Surroundings::default();
    let (name, hint) = if !around.props.is_empty() {
        ("props", "It gives them in `render`.")
    } else if !around.services.is_empty() {
        (
            "with",
            "It says so itself: `render App() with { http: FakeHttp() }`.",
        )
    } else if around.language != usual.language {
        (
            "locale",
            "It has the first language of the program on every computer.",
        )
    } else if around.time != usual.time {
        (
            "time",
            "It has a clock of its own: `with { clock: TestClock(at: …) }`.",
        )
    } else if around.terminal {
        ("terminal", "It runs as with `mosaic test`, in a window.")
    } else {
        return Ok(());
    };
    let failure = Failure::usage(format!("`{name}` can't be given to a test"));
    Err(failure.hint(hint))
}

/// Runs a test of a program, with the limits of `mosaic test`.
pub(super) fn run(play: &Play, options: Options) -> Result<Session, Failure> {
    // Without optimizations, as in our own tests, so many take a minute.
    let steps = if cfg!(test) { 2_000_000 } else { test::STEPS };
    let options = Options {
        step_limit: Some(steps),
        ..options
    };
    let platform = || {
        let mut outside = Offstage::for_test(play.folders.clone());
        outside.assets = play.places.clone();
        Box::new(outside) as Box<dyn Platform>
    };
    let Subject::Test { file, name, .. } = &play.subject else {
        return Err(Failure::usage("this is no test"));
    };
    let mut tests = play.program.tests.iter();
    let is_it = |test: &mosaic_ir::Test| {
        test.name == name.as_str() && play.sources.file(test.span.file).path == *file
    };
    let Some(test) = tests.position(is_it) else {
        return Err(Failure::usage(format!("the test `{name}` is gone")));
    };
    let run = match play.passes {
        true => Session::after_passing_test,
        false => Session::after_test,
    };
    let session = run(
        play.program.clone(),
        test,
        &platform,
        play.setup.clone(),
        options,
    );
    session.map_err(|wrong| Failure::usage(wrong.to_string()))
}

/// Why a test has failed: what is wrong, and more about it.
pub(super) fn why(trap: &Trap, sources: &SourceMap) -> (String, Option<String>) {
    let mut more = Vec::new();
    if let Some([left, right]) = trap.sides() {
        let (left, right) = test::apart(left, right);
        more.push(format!("left: {left}, right: {right}"));
    }
    let given = test::given(trap, sources).into_iter();
    more.extend(given.map(|(what, value)| format!("{what}: {value}")));
    more.extend(trap.turn().map(|turn| format!("it ran because of {turn}")));
    let hint = (!more.is_empty()).then(|| more.join("; "));
    (format!("the test fails here: {}", test::what(trap)), hint)
}

/// The answer in place of a window that isn't there.
pub(super) fn nothing(play: &Play, trap: Option<&Trap>, sources: &SourceMap) -> Failure {
    let Subject::Test { name, .. } = &play.subject else {
        return Failure::usage("nothing is shown");
    };
    let Some(trap) = trap else {
        let failure = Failure::usage(format!("the test `{name}` has nothing on the screen"));
        return failure.hint("It passes, but shows nothing, because it has no `render`.");
    };
    let is_own = |span| report::is_of_program(sources, span);
    let place = report::stop_place(sources, trap, is_own);
    let place = place.map_or(String::new(), |(span, _)| {
        format!(" at {}", sources.locate(span))
    });
    let message = format!("the test `{name}` fails{place}: {}", test::what(trap));
    let failure = Failure {
        exit: crate::Exit::Problem,
        ..Failure::usage(message)
    };
    let failure = match why(trap, sources).1 {
        Some(more) => failure.hint(more),
        None => failure,
    };
    failure.hint("There is nothing on the screen then.")
}

/// What is shown of a window: a component in it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Section {
    pub view: NodeId,
    /// Where it is in the window, in whole px.
    x: f32,
    y: f32,
    pub width: f32,
    pub height: f32,
}

impl Section {
    /// The first component with this name of this file that can be seen in the window of a session.
    pub fn of(
        session: &mut Session,
        sources: &SourceMap,
        (file, name): &(String, String),
    ) -> Option<Self> {
        let program = session.program().clone();
        let mark = Str::new("\u{1}");
        let is_it = |comp: &mosaic_ir::CompId| {
            let comp = &program.comps[*comp];
            // `Rows<int>` is one of `Rows`.
            let called = comp.name.as_str().split('<').next();
            called == Some(name.as_str()) && sources.file(comp.span.file).path == *file
        };
        let lines = session.lines(&mut |comps| {
            comps.iter().any(is_it).then(|| Called {
                name: mark.clone(),
                closed: false,
            })
        });
        lines.iter().find_map(|line| match line.place {
            Place::At(at, size) if line.name == mark => {
                let (x, y) = (at.x.floor(), at.y.floor());
                Some(Self {
                    view: line.node,
                    x,
                    y,
                    width: (at.x + size.width).ceil() - x,
                    height: (at.y + size.height).ceil() - y,
                })
            }
            _ => None,
        })
    }

    /// How far down the window has to be painted for so much of it.
    pub fn down_to(&self, height: f32) -> f32 {
        (self.y + height).max(0.0)
    }

    /// Makes what was said about the window something about this part of it.
    pub fn narrow(&self, moment: &mut Moment, session: &mut Session) {
        for view in &mut moment.views {
            view.depth += 1;
            if let Spot::At([x, y, ..]) = &mut view.spot {
                *x -= self.x;
                *y -= self.y;
            }
        }
        // The first is what is around everything.
        let around = moment.views.first().cloned();
        if let Some(mut around) = around {
            around.depth = 0;
            moment.views.insert(0, around);
        }
        let scene = session.scene();
        let is_inside = |problem: &Problem| {
            let view = NodeId::from_u64(problem.view);
            std::iter::successors(view, |view| scene.parent(*view)).any(|view| view == self.view)
        };
        moment.problems.retain(is_inside);
    }

    /// Its part of a picture of the window.
    pub fn cut(&self, picture: &Pixmap, scale: f32, height: f32) -> Pixmap {
        let px = |side: f32| (side * scale).round() as i32;
        let (left, top) = (px(self.x), px(self.y));
        let (width, height) = (px(self.width).max(1), px(height.min(self.height)).max(1));
        let rows = (top..top + height).flat_map(|y| (left..left + width).map(move |x| (x, y)));
        // There is nothing outside of the window.
        let pixels = rows.map(|(x, y)| picture.get(x, y));
        let cut = Pixmap::from_pixels(width as u32, height as u32, pixels.collect());
        cut.expect("it has as many pixels as it needs")
    }
}
