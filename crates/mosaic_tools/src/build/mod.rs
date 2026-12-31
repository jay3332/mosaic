//! `mosaic build`: makes something to ship.
//!
//! - [`web`] puts together what a web server gives to browsers.
//! - [`native`] makes a program for this system.
//! - [`native_fonts`] puts the fonts of a package beside it.
//! - [`device`] writes the C for a board, and plays one.
//! - [`library`] makes one that programs in other languages use.
//! - [`web_library`] makes elements for pages of others.
//! - `quick` makes a program for the command line without a C compiler, if this was built with that feature.
//! - [`parts`] says what takes the space.
//! - [`script`] says why a page has a script, and refuses one that is too large.
//! - [`folder`] keeps what a build has made whole: it is all there, or what was there before.

mod about;
pub mod device;
mod folder;
mod fonts;
mod imports;
mod library;
mod native;
mod native_fonts;
mod parts;
#[cfg(feature = "quick")]
mod quick;
mod script;
mod spare;
mod uses;
mod web;
mod web_library;

pub(crate) use native::{FROM_SOURCE, has_source};
use std::env;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::progress::{self, Progress};
use mosaic_base::{Diagnostic, SourceMap, obj};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{Optimize, Program, first_scene};
pub use parts::Part;
pub use script::{About, Reason, TooLarge, Used};
pub use spare::Spare;

use crate::answer::{Answer, Exit, Failure};
use crate::style::{Style, printable, table};
use crate::workspace::{Workspace, check_all};
use crate::{View, files, report};

/// What programs can be built for on this computer, by the names that `targets` in an `app` has.
pub const TARGETS: &[&str] = &[
    "web",
    #[cfg(target_os = "macos")]
    "macos",
    #[cfg(target_os = "macos")]
    "ios",
    "windows",
    "linux",
    "android",
    "terminal",
    "device",
];

/// Those that need no more tools than the ones for this computer. All others are built when the app or the command names them, because few have
/// what they need.
fn is_usual(target: &str) -> bool {
    target == "web" || target == "terminal" || target == env::consts::OS
}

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
    /// A page can give its state to a changed one, for `mosaic run`.
    pub keeps_state: bool,
    /// Say what takes the space.
    pub explain: bool,
    /// How large the script of a page may be, such as `12.5 kB`, and `0` for none. Without it, what `mosaic.toml` says.
    pub max_script: Option<String>,
    /// The path of a page on its server, such as `/shop/`. Without it, `/`.
    pub base: Option<String>,
    /// Download nothing.
    pub offline: bool,
    /// Make a library of what the package exports, instead of a program.
    pub library: bool,
    /// Make machine code without a C compiler. Only with the feature `quick`, and only for programs for the command line.
    #[cfg(feature = "quick")]
    pub quick: bool,
}

/// What is in the folder of a target, or what is wrong with the program.
type Said = Result<Content, Vec<Diagnostic>>;

/// Why there is no page.
enum NoPage {
    /// Something is wrong with the program.
    Wrong(Vec<Diagnostic>),
    /// Its script is larger than somebody wants.
    TooLarge(Box<TooLarge>),
}

impl From<Vec<Diagnostic>> for NoPage {
    fn from(found: Vec<Diagnostic>) -> Self {
        Self::Wrong(found)
    }
}

/// The files of a page by their paths, or what is wrong with the program.
type PageFiles = Result<Vec<(String, Vec<u8>)>, Vec<Diagnostic>>;

/// What is in the folder of a target, and what there is to say about it.
#[derive(Default)]
struct Content {
    files: Vec<(String, u64)>,
    notes: Vec<String>,
    parts: Vec<Part>,
    script: Option<About>,
    memory: Option<device::Memory>,
}

/// What came out.
#[derive(Debug)]
pub enum Ended {
    /// There is a result for each target.
    Built(Built),
    /// Something is wrong with the program.
    Wrong(Wrong),
    /// The script of the page is larger than somebody wants.
    TooLarge(Box<TooLarge>),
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
    /// Dependencies with foreign code that the program doesn't allow. No other warning is told here.
    pub warnings: Vec<String>,
    /// How long it took.
    pub time: Duration,
    /// How long each step of that took, for each target.
    pub steps: Vec<progress::Part>,
}

/// The result for a target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Made {
    /// One of [`TARGETS`], or `lib`.
    pub target: &'static str,
    /// Where it is.
    pub folder: PathBuf,
    /// The files in it, by their paths with `/`, with their sizes in bytes.
    pub files: Vec<(String, u64)>,
    /// What isn't as good as it could be, one sentence each.
    pub notes: Vec<String>,
    /// What takes the space, if somebody asked for it.
    pub parts: Vec<Part>,
    /// The same for the script of a page: why there is one, and what the runtime does in it.
    pub script: Option<About>,
    /// How much memory a device needs for it, if that could be measured.
    pub memory: Option<device::Memory>,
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
    // Whoever shows the steps has one already.
    let progress = progress::here().unwrap_or_else(Progress::new);
    let _following = progress.follow();
    let ended = build_here(path, options)?;
    Ok(match ended {
        Ended::Built(built) => Ended::Built(Built {
            steps: progress.parts(),
            ..built
        }),
        other => other,
    })
}

fn build_here(path: &Path, options: &Options) -> Result<Ended, Failure> {
    let begun = Instant::now();
    if let Some(base) = &options.base {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "/-._~%".contains(c);
        if !base.starts_with('/') || base.starts_with("//") || !base.chars().all(is_plain) {
            let message = format!("`--base` can't be `{}`", printable(base));
            return Err(Failure::usage(message)
                .hint("It is the path of the page on its server, such as `/shop/`."));
        }
    }
    let loader = Loader {
        offline: options.offline,
        ..Loader::default()
    };
    let workspace = &Workspace::open_with(path, loader)?;
    if options.library {
        return as_library(workspace, options, begun);
    }
    let checked = match checked(workspace) {
        Ok(checked) => checked,
        Err(found) => return Ok(wrong(workspace, found)),
    };
    let named = names(&checked);
    // Programs for the command line of other systems are only built for somebody who names them.
    let own = is_for_every_command_line(&checked).then_some(env::consts::OS);
    let wanted = options.target.as_deref().or(own);
    if let Some(wanted) = wanted
        && checked
            .program
            .app
            .as_ref()
            .is_some_and(|app| app.is_command)
        && !COMMAND_LINES.contains(&wanted)
    {
        let message = format!("a program with `run` has no command line on `{wanted}`");
        return Err(Failure::usage(message).hint(format!("It runs on {}.", list(&COMMAND_LINES))));
    }
    let (targets, left_out) = targets(&named, wanted, native::has_tools)?;
    if options.max_script.is_some() {
        if options.develop {
            return Err(Failure::usage(
                "`--max-script` is for what people get, and `--develop` for looking for mistakes",
            ));
        }
        if !targets.contains(&"web") {
            return Err(Failure::usage(
                "`--max-script` is for the web, and nothing is built for it here",
            ));
        }
    }
    // Before the work, which takes long for some of them.
    for target in &targets {
        let found = mosaic_check::missing_calls(&checked.program, target);
        if !found.is_empty() {
            return Ok(wrong(workspace, found));
        }
    }
    let mut made = Vec::new();
    progress::plan(&targets);
    for target in &targets {
        let _part = progress::part(target);
        let place = match &options.out {
            Some(out) if options.target.is_some() => out.clone(),
            Some(out) => out.join(target),
            None => usual_folder(workspace).join(target),
        };
        let said = match *target {
            "web" => match web::build(workspace, &checked, options, &place)? {
                Err(NoPage::TooLarge(what)) => return Ok(Ended::TooLarge(what)),
                Err(NoPage::Wrong(found)) => Err(found),
                Ok(content) => Ok(content),
            },
            "device" => device::build(workspace, &checked, options, &place)?,
            _ => native::build(workspace, &checked, options, target, &place)?,
        };
        match said {
            Ok(content) => made.push(Made {
                target,
                folder: place,
                files: content.files,
                notes: content.notes,
                parts: content.parts,
                script: content.script,
                memory: content.memory,
            }),
            Err(found) => return Ok(wrong(workspace, found)),
        }
    }
    Ok(Ended::Built(Built {
        name: workspace.name(),
        made,
        left_out,
        warnings: warnings(workspace),
        time: begun.elapsed(),
        steps: Vec::new(),
    }))
}

/// The library of a package, for this system or for phones.
fn as_library(workspace: &Workspace, options: &Options, begun: Instant) -> Result<Ended, Failure> {
    match options.target.as_deref() {
        Some("web") => {}
        Some("device") => {
            return Err(
                Failure::usage("a device has no libraries, only programs").hint(
                    "Without `--lib`, `--target device` writes all of the C for the project of a board.",
                ),
            );
        }
        Some("terminal") => {
            return Err(Failure::usage("a library can't be made for a terminal")
                .hint("Without `--target`, `--lib` makes one for this system."));
        }
        Some(other) if ![env::consts::OS, "android", "ios"].contains(&other) => {
            let message = format!(
                "a library can only be made for the system that this runs on and for phones, and not for `{other}`"
            );
            return Err(
                Failure::usage(message).hint("Run the same command there, without `--target`.")
            );
        }
        _ => {}
    }
    if options.explain {
        return Err(Failure::usage(
            "`--explain-size` doesn't work with `--lib` yet",
        ));
    }
    if options.max_script.is_some() {
        return Err(Failure::usage(
            "`--max-script` is for pages, and `--lib` makes none",
        ));
    }
    let checked = match library::check(workspace) {
        Ok(checked) => checked,
        Err(found) => return Ok(wrong(workspace, found)),
    };
    let system = options.target.as_deref().unwrap_or(env::consts::OS);
    // They are for different programs, so one build leaves the others.
    let target = match system {
        "android" => "lib-android",
        "ios" => "lib-ios",
        "web" => "lib-web",
        _ => "lib",
    };
    let usual = || usual_folder(workspace).join(target);
    let _part = progress::part(target);
    let place = options.out.clone().unwrap_or_else(usual);
    let said = if system == "web" {
        web_library::build(workspace, &checked, options, &place)?
    } else {
        library::build(workspace, &checked, options, system, &place)?
    };
    match said {
        Ok(content) => Ok(Ended::Built(Built {
            name: workspace.name(),
            made: vec![Made {
                target,
                folder: place,
                files: content.files,
                notes: content.notes,
                parts: content.parts,
                script: None,
                memory: None,
            }],
            left_out: Vec::new(),
            warnings: warnings(workspace),
            time: begun.elapsed(),
            steps: Vec::new(),
        })),
        Err(found) => Ok(wrong(workspace, found)),
    }
}

/// What is wrong with a program that shows things in space, if what these options leave of it does so.
fn scene_in(program: &Program, only: &MonoOptions, what: &str) -> Option<Diagnostic> {
    // Most programs have none anywhere, which is seen at once.
    first_scene(program)?;
    // What is wrong with the rest is said when it is built.
    let program = mono_with(program.clone(), only).ok()?;
    no_scene(&program, what)
}

/// That these programs can't paint what this one shows in space, if it does.
pub fn no_scene(program: &Program, what: &str) -> Option<Diagnostic> {
    let at = first_scene(program)?;
    let message = format!("{what} can't show things in space yet");
    let found = Diagnostic::error("program.unsupported", at, message);
    Some(found.note("programs with windows can, and `mosaic render` makes pictures of them"))
}

/// What somebody has to hear who only builds and never checks.
fn warnings(workspace: &Workspace) -> Vec<String> {
    let found = workspace.loaded().diagnostics.iter();
    let found = found.filter(|d| d.code == "package.foreign");
    found.map(|d| d.message.clone()).collect()
}

/// The mistakes in a package.
fn errors(workspace: &Workspace, checked: &Checked) -> Vec<Diagnostic> {
    let of_package = workspace.loaded().diagnostics.iter();
    let all = of_package.chain(&checked.diagnostics);
    all.filter(|d| d.is_error()).cloned().collect()
}

/// Checks a program, and gives one without an `app` what it needs. Otherwise says what is wrong with it.
fn checked(workspace: &Workspace) -> Result<Checked, Vec<Diagnostic>> {
    let project = workspace.project();
    let mut checked = check_all(project);
    let errors = errors(workspace, &checked);
    if !errors.is_empty() {
        return Err(errors);
    }
    let has_app = checked.program.app.is_some();
    mosaic_check::start(project, &mut checked).map_err(|found| vec![*found])?;
    if let Some(app) = checked.program.app.as_mut().filter(|_| !has_app) {
        // Otherwise it would have the name of the component, which is `App` for most.
        app.title = workspace.name();
    }
    Ok(checked)
}

fn wrong(workspace: &Workspace, found: Vec<Diagnostic>) -> Ended {
    Ended::Wrong(Wrong {
        subject: workspace.subject(),
        sources: workspace.sources().clone(),
        found,
    })
}

/// The files of a page for `mosaic run` and `mosaic diff`, or what is wrong with the program. Its script can be of any size.
pub(crate) fn page(workspace: &Workspace, options: &Options) -> Result<PageFiles, Failure> {
    let checked = match checked(workspace) {
        Ok(checked) => checked,
        Err(found) => return Ok(Err(found)),
    };
    targets(&names(&checked), Some("web"), native::has_tools)?;
    Ok(match web::page(workspace, &checked, options, None)? {
        Ok(page) => Ok(page.files),
        Err(NoPage::Wrong(found)) => Err(found),
        Err(NoPage::TooLarge(_)) => unreachable!("it can be of any size"),
    })
}

/// Where programs with `run` can be started.
const COMMAND_LINES: [&str; 3] = ["linux", "macos", "windows"];

/// Whether the app has `run`, and doesn't say where.
fn is_for_every_command_line(checked: &Checked) -> bool {
    let app = checked.program.app.as_ref();
    app.is_some_and(|app| app.is_command && app.targets.is_empty())
}

/// The targets that the app names, or that can run it at all.
fn names(checked: &Checked) -> Vec<&str> {
    if is_for_every_command_line(checked) {
        return COMMAND_LINES.to_vec();
    }
    let app = checked.program.app.as_ref();
    let named = app.map_or(&[][..], |app| &app.targets);
    named.iter().map(|name| name.as_str()).collect()
}

/// What is built, and what the app names and can't be built. An app that names nothing is for everything. `has_tools` says whether this computer
/// has what programs for another system need.
fn targets(
    named: &[&str],
    wanted: Option<&str>,
    has_tools: impl Fn(&str) -> bool,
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
    let is_built = |target: &&str| {
        has(target)
            && (is_usual(target)
                || named.contains(target) && (*target == "device" || has_tools(target)))
    };
    let found: Vec<&'static str> = can.filter(is_built).collect();
    if found.is_empty() {
        return Err(
            Failure::usage(format!("programs can't be built for {} here", list(named))).hint(
                match named.iter().find(|name| TARGETS.contains(name)) {
                    Some(name) => format!("`mosaic build --target {name}` says what is missing."),
                    None => format!("What works is {}.", list(TARGETS)),
                },
            ),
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
            Self::TooLarge(what) => what.text(style),
        }
    }

    fn json(&self) -> Json {
        match self {
            Self::Built(built) => built.json(),
            Self::Wrong(wrong) => wrong.report().json(),
            Self::TooLarge(what) => what.json(),
        }
    }

    fn exit(&self) -> Exit {
        match self {
            Self::Built(_) => Exit::Fine,
            Self::Wrong(_) | Self::TooLarge(_) => Exit::Problem,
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
            if let Some(script) = &made.script {
                out.push_str(&script.text(style));
            }
            if let Some(memory) = made.memory {
                out.push_str(&memory.text(style));
            }
            for note in &made.notes {
                let _ = writeln!(out, "  {}", style.wrap(&printable(note), 2, 2));
            }
        }
        if !self.left_out.is_empty() {
            let left = list(&self.left_out);
            let _ = writeln!(out, "Left out {left}, which can't be built here.");
            if let Some(name) = self
                .left_out
                .iter()
                .find(|name| TARGETS.contains(&&***name))
            {
                let _ = writeln!(out, "`mosaic build --target {name}` says what is missing.");
            }
        }
        for warning in &self.warnings {
            let text = format!("{}. `mosaic check` says more.", printable(warning));
            let _ = writeln!(out, "{}", style.wrap(&text, 0, 0));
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
                "script" => made.script.as_ref().map_or(Json::Null, About::json),
                "memory" => made.memory.map_or(Json::Null, device::Memory::json),
                "notes" => made.notes.iter().map(String::as_str).collect::<Vec<_>>(),
            }
        });
        obj! {
            "ok" => true,
            "name" => self.name.as_str(),
            "built" => Json::Arr(made.collect()),
            "left_out" => self.left_out.iter().map(String::as_str).collect::<Vec<_>>(),
            "warnings" => self.warnings.iter().map(String::as_str).collect::<Vec<_>>(),
            "seconds" => self.time.as_secs_f64(),
            "steps" => Json::Arr(self.steps.iter().flat_map(steps).collect()),
        }
    }
}

/// The steps of one target, or those that all of them have in common.
fn steps(part: &progress::Part) -> impl Iterator<Item = Json> {
    part.steps.iter().map(|step| {
        let some = |count: usize| (count > 0).then_some(count);
        let mut answer = obj! {
            "name" => step.what.name(),
            "target" => Some(part.name).filter(|name| !name.is_empty()),
            "seconds" => step.time.as_secs_f64(),
        };
        if let Json::Obj(fields) = &mut answer {
            let counts = [
                (format!("{}s", step.what.unit()), some(step.done)),
                ("lines".to_owned(), some(step.lines)),
                ("from_cache".to_owned(), some(step.kept)),
            ];
            let counts = counts.into_iter();
            fields.extend(counts.filter_map(|(name, count)| Some((name, count?.into()))));
        }
        answer
    })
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
    use super::{is_usual, size, targets};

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
        let (yes, no) = (|_: &str| true, |_: &str| false);
        let (all, rest) = targets(&[], None, yes).expect("an app for everything");
        assert!(all.contains(&"web") && all.contains(&"terminal") && rest.is_empty());
        assert!(all.iter().all(|name| is_usual(name)), "{all:?}");
        let (some, rest) = targets(&["android", "web"], None, no).expect("one of them");
        assert_eq!((some, rest), (vec!["web"], vec!["android".to_owned()]));
        let (both, _) = targets(&["android", "web"], None, yes).expect("both");
        assert_eq!(both, ["web", "android"]);
        let (one, _) = targets(&[], Some("android"), no).expect("somebody wants it");
        assert_eq!(one, ["android"]);
        let none = targets(&["ios", "android"], None, no).expect_err("nothing");
        assert_eq!(
            none.message,
            "programs can't be built for `ios` and `android` here"
        );
        let other = targets(&["terminal"], Some("web"), yes).expect_err("not for the web");
        assert_eq!(other.message, "the app isn't made for `web`");
        let (chip, rest) = targets(&["web", "device"], None, no).expect("both");
        assert_eq!((chip, rest), (vec!["web", "device"], Vec::new()));
    }
}
