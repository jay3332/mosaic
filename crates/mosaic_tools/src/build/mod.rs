//! `mosaic build`: makes something to ship.
//!
//! - [`web`] puts together what a web server gives to browsers.
//! - [`native`] makes a program for this system.
//! - [`parts`] says what takes the space.
//! - [`folder`] keeps what a build has made whole: it is all there, or what was there before.

mod folder;
mod native;
mod parts;
mod web;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Symbol, obj};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{Optimize, Program, first_scene};
pub use parts::Part;

use crate::answer::{Answer, Exit, Failure};
use crate::style::{Style, printable, table};
use crate::workspace::Workspace;
use crate::{View, files, report};

/// What programs can be built for on this computer, by the names that `targets` in an `app` has.
pub const TARGETS: &[&str] = &[
    "web",
    #[cfg(target_os = "macos")]
    "macos",
    #[cfg(windows)]
    "windows",
    #[cfg(target_os = "linux")]
    "linux",
    "terminal",
];

/// What a build may favor.
pub const LEVELS: &[&str] = &["balanced", "speed", "size", "memory"];

/// What somebody wants.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// One of [`TARGETS`]. Without it, all that the app names and that can be built.
    pub target: Option<String>,
    /// One of [`LEVELS`]. Without it, what the app says.
    pub optimize: Option<String>,
    /// The folder for the result. Without it, `dist` in the package, with a folder for each target.
    pub out: Option<PathBuf>,
    /// For looking for mistakes: readable, with a map to the source.
    pub develop: bool,
    /// Say what takes the space.
    pub explain: bool,
    /// The path of a page on its server, such as `/shop/`. Without it, `/`.
    pub base: Option<String>,
}

/// What is in the folder of a target, or what is wrong with the program.
type Said = Result<Content, Vec<Diagnostic>>;

/// What is in the folder of a target, and what there is to say about it.
#[derive(Default)]
struct Content {
    files: Vec<(String, u64)>,
    notes: Vec<String>,
    parts: Vec<Part>,
}

/// What came out.
#[derive(Debug)]
pub enum Ended {
    /// There is a result for each target.
    Built(Built),
    /// Something is wrong with the program.
    Wrong(Wrong),
}

/// What was built.
#[derive(Clone, Debug)]
pub struct Built {
    /// The name of the package.
    pub name: String,
    /// The result for each target.
    pub made: Vec<Made>,
    /// Targets of the app that can't be built here.
    pub left_out: Vec<String>,
    /// How long it took.
    pub time: Duration,
}

/// The result for a target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Made {
    /// One of [`TARGETS`].
    pub target: &'static str,
    /// Where it is.
    pub folder: PathBuf,
    /// The files in it, by their paths with `/`, with their sizes in bytes.
    pub files: Vec<(String, u64)>,
    /// What isn't as good as it could be, one sentence each.
    pub notes: Vec<String>,
    /// What takes the space, if somebody asked for it.
    pub parts: Vec<Part>,
}

/// Why nothing was built.
#[derive(Debug)]
pub struct Wrong {
    /// What was looked at: `mail, 5 files`.
    subject: String,
    sources: SourceMap,
    found: Vec<Diagnostic>,
}

/// Builds the program of the package that a path belongs to.
///
/// # Errors
/// When the tool can't do its work: a target that the app doesn't have, a folder that can't be written. What is wrong with the program is part of
/// the [answer](Ended).
pub fn build(path: &Path, options: &Options) -> Result<Ended, Failure> {
    let begun = Instant::now();
    if let Some(base) = &options.base {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "/-._~%".contains(c);
        if !base.starts_with('/') || base.starts_with("//") || !base.chars().all(is_plain) {
            let message = format!("`--base` can't be `{}`", printable(base));
            return Err(Failure::usage(message)
                .hint("It is the path of the page on its server, such as `/shop/`."));
        }
    }
    let workspace = &Workspace::open(path)?;
    let project = workspace.project();
    let mut checked = mosaic_check::check(project);
    let wrong = |found| {
        Ok(Ended::Wrong(Wrong {
            subject: workspace.subject(),
            sources: workspace.sources().clone(),
            found,
        }))
    };
    let of_package = workspace.loaded().diagnostics.iter();
    let errors = of_package
        .chain(&checked.diagnostics)
        .filter(|d| d.is_error());
    let errors: Vec<Diagnostic> = errors.cloned().collect();
    if !errors.is_empty() {
        return wrong(errors);
    }
    let has_app = checked.program.app.is_some();
    if let Err(found) = mosaic_check::start(project, &mut checked) {
        return wrong(vec![*found]);
    }
    if let Some(app) = checked.program.app.as_mut().filter(|_| !has_app) {
        // Otherwise it would have the name of the component, which is `App` for most.
        app.title = workspace.name();
    }
    let named = checked
        .program
        .app
        .as_ref()
        .map_or(&[][..], |app| &app.targets);
    let named: Vec<&str> = named.iter().map(|name| name.as_str()).collect();
    let (targets, left_out) = targets(&named, options.target.as_deref())?;
    let mut made = Vec::new();
    for target in &targets {
        let place = match &options.out {
            Some(out) if options.target.is_some() => out.clone(),
            Some(out) => out.join(target),
            None => usual_folder(workspace).join(target),
        };
        if let Some(found) = scene_in(&checked.program, target) {
            return wrong(vec![found]);
        }
        let said = match *target {
            "web" => web::build(workspace, &checked, options, &place)?,
            _ => native::build(workspace, &checked, options, target, &place)?,
        };
        match said {
            Ok(content) => made.push(Made {
                target,
                folder: place,
                files: content.files,
                notes: content.notes,
                parts: content.parts,
            }),
            Err(found) => return wrong(found),
        }
    }
    Ok(Ended::Built(Built {
        name: workspace.name(),
        made,
        left_out,
        time: begun.elapsed(),
    }))
}

/// What is wrong with a program that shows things in space, if this target would do so.
fn scene_in(program: &Program, target: &str) -> Option<Diagnostic> {
    // Most programs have none anywhere, which is seen at once.
    first_scene(program)?;
    let only = MonoOptions {
        target: Some(Symbol::new(target)),
        ..MonoOptions::app()
    };
    // What is wrong with the rest is said when it is built.
    let program = mono_with(program.clone(), &only).ok()?;
    let what = match target {
        "web" => "programs for the web",
        "terminal" => "programs in a terminal",
        _ => "native programs",
    };
    no_scene(&program, what)
}

/// That these programs can't paint what this one shows in space, if it does.
pub fn no_scene(program: &Program, what: &str) -> Option<Diagnostic> {
    let at = first_scene(program)?;
    let message = format!("{what} can't show things in space yet");
    let found = Diagnostic::error("program.unsupported", at, message);
    Some(
        found.note(
            "`mosaic run` shows them in a window, and `mosaic render` makes pictures of them",
        ),
    )
}

/// What is built, and what the app names and can't be built. An app that names nothing is for everything.
fn targets(
    named: &[&str],
    wanted: Option<&str>,
) -> Result<(Vec<&'static str>, Vec<String>), Failure> {
    let has = |target: &str| named.is_empty() || named.contains(&target);
    let can = TARGETS.iter().copied();
    if let Some(wanted) = wanted {
        let found = can.clone().find(|target| *target == wanted);
        let found = found.ok_or_else(|| {
            Failure::usage(format!("programs can't be built for `{wanted}` here"))
        })?;
        if !has(found) {
            return Err(
                Failure::usage(format!("the app isn't made for `{found}`")).hint(format!(
                    "Its `targets` are {}. Add `{found}` if it should run there.",
                    list(named)
                )),
            );
        }
        return Ok((vec![found], Vec::new()));
    }
    let found: Vec<&'static str> = can.filter(|target| has(target)).collect();
    if found.is_empty() {
        return Err(
            Failure::usage(format!("programs can't be built for {} here", list(named)))
                .hint(format!("What works is {}.", list(TARGETS))),
        );
    }
    let rest = named.iter().filter(|name| !found.contains(name));
    let rest = rest.map(|name| (*name).to_owned()).collect();
    Ok((found, rest))
}

/// `a`, `b` and `c`
fn list<T: AsRef<str>>(names: &[T]) -> String {
    let names: Vec<String> = names.iter().map(|n| format!("`{}`", n.as_ref())).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// `dist` in the package. A file without a package gets a folder of its own in there, because others may be beside it.
fn usual_folder(workspace: &Workspace) -> PathBuf {
    let package = workspace.package();
    let dist = package.folder.join("dist");
    if package.manifest.is_some() {
        dist
    } else {
        dist.join(workspace.name())
    }
}

/// What a level is called in a program.
fn level(name: &str) -> Optimize {
    match name {
        "speed" => Optimize::Speed,
        "size" => Optimize::Size,
        "memory" => Optimize::Memory,
        _ => Optimize::Balanced,
    }
}

/// `812 B`, `14.2 kB`, `3.1 MB`
fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..999_950 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

impl Answer for Ended {
    fn text(&self, style: Style) -> String {
        match self {
            Self::Built(built) => built.text(style),
            Self::Wrong(wrong) => wrong.report().text(style),
        }
    }

    fn json(&self) -> Json {
        match self {
            Self::Built(built) => built.json(),
            Self::Wrong(wrong) => wrong.report().json(),
        }
    }

    fn exit(&self) -> Exit {
        match self {
            Self::Built(_) => Exit::Fine,
            Self::Wrong(_) => Exit::Problem,
        }
    }
}

impl Built {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for made in &self.made {
            let place = files::shown(&made.folder);
            let _ = writeln!(
                out,
                "{} {}",
                style.good(made.target),
                style.bold(&printable(&place)),
            );
            let rows = made.files.iter();
            let rows = rows.map(|(path, bytes)| (printable(path).into_owned(), size(*bytes)));
            out.push_str(&table(&rows.collect::<Vec<_>>(), style, 2));
            if !made.parts.is_empty() {
                let _ = writeln!(out, "  {}", style.bold("What takes the space"));
                let rows = made.parts.iter().map(|part| {
                    let text = format!("{:>8}  {}", size(part.size), printable(&part.largest()));
                    (part.name.to_owned(), text)
                });
                out.push_str(&table(&rows.collect::<Vec<_>>(), style, 4));
            }
            for note in &made.notes {
                let _ = writeln!(out, "  {}", style.wrap(&printable(note), 2, 2));
            }
        }
        if !self.left_out.is_empty() {
            let left = list(&self.left_out);
            let _ = writeln!(out, "Left out {left}, which can't be built here.");
        }
        let time = format!("{:.2} s", self.time.as_secs_f64());
        let _ = writeln!(out, "{}", style.dim(&time));
        out
    }

    fn json(&self) -> Json {
        let part = |part: &Part| {
            let of = part.of.iter();
            let of =
                of.map(|(name, size)| obj! { "name" => name.as_str(), "size" => *size as f64 });
            obj! { "name" => part.name, "size" => part.size as f64, "of" => Json::Arr(of.collect()) }
        };
        let made = self.made.iter().map(|made| {
            let files = made.files.iter();
            let files = files
                .map(|(path, bytes)| obj! { "path" => path.as_str(), "size" => *bytes as f64 });
            obj! {
                "target" => made.target,
                "folder" => made.folder.to_string_lossy().into_owned(),
                "files" => Json::Arr(files.collect()),
                "parts" => made.parts.iter().map(part).collect::<Vec<_>>(),
                "notes" => made.notes.iter().map(String::as_str).collect::<Vec<_>>(),
            }
        });
        obj! {
            "ok" => true,
            "name" => self.name.as_str(),
            "built" => Json::Arr(made.collect()),
            "left_out" => self.left_out.iter().map(String::as_str).collect::<Vec<_>>(),
            "seconds" => self.time.as_secs_f64(),
        }
    }
}

impl Wrong {
    fn report(&self) -> report::Report<'_> {
        report::Report::new(
            &self.sources,
            self.subject.as_str(),
            &self.found,
            &|_| false,
            View::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{TARGETS, size, targets};

    #[test]
    fn sizes() {
        for (bytes, text) in [
            (0, "0 B"),
            (999, "999 B"),
            (1_000, "1.0 kB"),
            (999_949, "999.9 kB"),
            (999_950, "1.0 MB"),
            (12_340_000, "12.3 MB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn targets_of_apps() {
        let (all, rest) = targets(&[], None).expect("an app for everything");
        assert_eq!((&all[..], rest), (TARGETS, Vec::new()));
        let (some, rest) = targets(&["android", "web"], None).expect("one of them");
        assert_eq!((some, rest), (vec!["web"], vec!["android".to_owned()]));
        let none = targets(&["ios", "android"], None).expect_err("nothing");
        assert_eq!(
            none.message,
            "programs can't be built for `ios` and `android` here"
        );
        let other = targets(&["terminal"], Some("web")).expect_err("not for the web");
        assert_eq!(other.message, "the app isn't made for `web`");
    }
}
