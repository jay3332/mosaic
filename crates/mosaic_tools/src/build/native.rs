//! A program for the windows of the system that this runs on, for a terminal, or for phones.

use std::path::{Path, PathBuf};
use std::{env, fs};

use mosaic_base::progress::{self, What};
use mosaic_base::{ASKS, Ask, Diagnostic, Symbol};
use mosaic_bundle::Kind;
use mosaic_c::driver::{self, Compiler, Link, Links};
use mosaic_c::target::{Arch, System};
use mosaic_c::whole::{self, Card, Front, Library, Whole};
use mosaic_c::{NO_CONTEXT, Options as How, Renderer, Target};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncBody, Optimize};
use mosaic_rt::notices::Notice;

use super::about::about;
use super::folder::Folder;
use super::native_fonts::{How as Fonts, native_files};
use super::{Content, Options, Said, level, parts, scene_in};
use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::fonts::{Fonts as OfPackage, Shown};
use crate::workspace::Workspace;

/// The license texts of everything in a program, in a file beside it.
pub const NOTICES: &str = "licenses.txt";

/// Builds a program that was checked and has an `app`.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    target: &str,
    place: &Path,
) -> Result<Said, Failure> {
    let Some(app) = checked.program.app.as_ref() else {
        return Err(Failure::tool("the program has no `app`"));
    };
    // Neither has fonts of its own.
    let in_terminal = target == "terminal" || app.is_command;
    let only = MonoOptions {
        target: Some(Symbol::new(target)),
        ..MonoOptions::app()
    };
    let what = if in_terminal {
        "programs in a terminal"
    } else {
        "native programs"
    };
    if let Some(found) = scene_in(&checked.program, &only, what) {
        return Ok(Err(vec![found]));
    }
    let used = match target {
        "ios" | "macos" | "android" if !in_terminal => Used::of(checked, target, false),
        _ => Used::default(),
    };
    let unsaid = mosaic_check::reasons(workspace.project(), &checked.program, target, &used.asks);
    if !unsaid.is_empty() {
        return Ok(Err(unsaid));
    }
    let cache = Loader::default().cache.join("build");
    let optimize = options.optimize.as_deref().map_or(app.optimize, level);
    let shown = if in_terminal || options.develop {
        None
    } else {
        shown_letters(workspace, checked, target, optimize)
    };
    let how = Fonts {
        in_terminal,
        develop: options.develop,
        letters: shown.as_ref().and_then(Shown::only),
    };
    let step = progress::begin(What::Assets);
    let mut taken = native_files(workspace, checked, how, &cache)?;
    drop(step);
    if let Some(why) = shown.and_then(|shown| shown.others)
        && !taken.families.is_empty()
    {
        let note = format!("The fonts have all of their letters, because {why}.");
        taken.notes.push(note);
    }
    let files = &taken.all;
    let kinds: &[Kind] = match target {
        // Somebody writes its name, so it is a program and not a package that opens a window.
        _ if app.is_command => &[],
        // Whoever looks for mistakes gives nothing away.
        "macos" if options.develop => &[Kind::MacApp],
        "macos" => &[Kind::MacApp, Kind::Dmg],
        // Only the program itself fits into an `.exe`.
        "windows" if files.is_empty() => &[Kind::Exe],
        "windows" => &[Kind::Msi],
        "ios" => &[Kind::IosProject],
        "android" if options.develop => &[Kind::Apk],
        "android" => &[Kind::Apk, Kind::Aab],
        _ => &[],
    };
    let mut about = about(workspace, checked, app)?;
    let goals = goals(target, options.develop);
    if target == "android" && used.network {
        about
            .permissions
            .push((mosaic_bundle::Permission::Internet, String::new()));
    }
    // Before the work, so that nobody waits for a mistake in the description.
    if !kinds.is_empty() {
        about.files.clone_from(files);
    }
    if let Some(error) = about.check(kinds).into_iter().next() {
        return Err(refused(&error));
    }
    let mut folder = Folder::new(place)?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let name = format!("{}{}", about.command, goals[0].program_suffix());
    // Packages take the programs from there.
    let work = (!kinds.is_empty()).then(|| folder.path().join(".program"));
    let front = if app.is_command && app.windows.len() > 1 {
        Front::Asks
    } else if app.is_command {
        Front::Line
    } else if in_terminal {
        Front::Terminal
    } else {
        Front::Window
    };
    // It isn't a part of the result. One processor is enough to see what is large.
    let list = options.explain.then(|| {
        let name = format!("mosaic-{}-{target}.map", std::process::id());
        env::temp_dir().join(name)
    });
    let mut programs = Vec::new();
    let mut card = None;
    let mut has_kernels = false;
    for goal in &goals {
        let place_of_one = match &work {
            Some(work) => work.join(goal.rust_name()),
            None => folder.path().to_owned(),
        };
        fs::create_dir_all(&place_of_one).map_err(|e| unwritable(place, &e))?;
        let program = place_of_one.join(&name);
        let how = if options.develop {
            How::develop(*goal)
        } else {
            How::release(*goal, optimize)
        };
        let how = How {
            renderer: renderer(workspace),
            ..how
        };
        let ready = Ready::of(*goal, front);
        let wanted = list.iter().filter(|_| programs.is_empty());
        let link: Vec<String> = wanted
            .filter_map(|list| wish_for_list(*goal, list))
            .collect();
        let whole = Whole {
            options: &how,
            component: None,
            fronts: &[front],
            library: runtime(ready.as_ref(), &source)?,
            extra: &[],
            link: &link,
            links: &links(workspace, *goal),
            cache: &cache,
            program: &program,
        };
        let built = whole::build(checked.program.clone(), workspace.sources(), &whole);
        match built {
            Ok(built) => {
                card = card.or(built.card);
                has_kernels |= built.kernels;
            }
            Err(error) => {
                _ = list.iter().try_for_each(fs::remove_file);
                return wrong(error).map(Err);
            }
        }
        programs.push(program);
    }
    about.notices = notices(
        goals[0],
        Some(front),
        [card.is_some(), has_kernels],
        &taken.notices,
    );
    let program = &programs[0];
    let mut content = Content {
        notes: taken.notes.clone(),
        ..Content::default()
    };
    if let Some(list) = list {
        // Paths in it don't have to be text.
        let text = fs::read(&list).unwrap_or_default();
        _ = fs::remove_file(&list);
        let text = String::from_utf8_lossy(&text);
        content.parts = parts::of_program(&text, &checked.program, workspace.project());
        if content.parts.is_empty() {
            let note = "The linker here doesn't say what takes the space.";
            content.notes.push(note.to_owned());
        }
        content.notes.extend(card.map(|card| why(card, workspace)));
        content.parts = parts::with_files(content.parts, &taken);
    }
    if let Some(work) = work {
        let programs = programs
            .iter()
            .map(|program| mosaic_bundle::Program::read(program));
        let programs: Vec<_> = programs
            .collect::<Result<_, _>>()
            .map_err(|e| refused(&e))?;
        let how = mosaic_bundle::Options::default();
        for kind in kinds {
            let made = pack(&about, &programs, *kind, &how, folder.path());
            made.map_err(|e| refused(&e))?
                .into_iter()
                .for_each(|made| put(made, &mut folder, &mut content));
        }
        fs::remove_dir_all(work).map_err(|e| unwritable(place, &e))?;
    } else {
        let size = fs::metadata(program).map_err(|e| unwritable(place, &e))?;
        folder.has(&name, size.len());
        take_along(files, &mut folder)?;
        folder.write(NOTICES, about.notices.as_bytes())?;
    }
    if target == "linux" && !options.develop && !app.is_command {
        for_linux(
            workspace,
            about,
            taken.all,
            program,
            options,
            &mut folder,
            &mut content,
        )?;
    }
    content.files = folder.finish()?;
    Ok(Ok(content))
}

/// What `mosaic.toml` wants the program to be painted with.
fn renderer(workspace: &Workspace) -> Renderer {
    match workspace.package().renderer.as_deref() {
        Some("gpu") => Renderer::Gpu,
        Some("software") => Renderer::Software,
        _ => Renderer::Auto,
    }
}

/// Why the program has the renderer for graphics cards, and how it gets rid of it.
fn why(card: Card, workspace: &Workspace) -> String {
    let what = "The program has the renderer for graphics cards";
    let without = "`renderer = \"software\"` in `mosaic.toml` leaves it out.";
    match card {
        Card::Asked => {
            format!("{what}, because `mosaic.toml` has `renderer = \"gpu\"`.")
        }
        Card::Shows(shown, span) => {
            let place = workspace.sources().locate(span);
            format!(
                "{what}, because of `{}` in {place}. {without}",
                shown.name()
            )
        }
    }
}

/// The systems and processors that a program is built for. A phone that is simulated has the processor of this computer, and is the only one that
/// matters while looking for mistakes.
pub fn goals(target: &str, develop: bool) -> Vec<Target> {
    let own = Target::host().arch;
    let ios = |simulator, arch| Target {
        system: System::Ios { simulator },
        arch,
    };
    let android = |arch| Target {
        system: System::Android,
        arch,
    };
    match target {
        "ios" if develop => vec![ios(true, own)],
        "ios" => vec![ios(false, Arch::Arm64), ios(true, own)],
        "android" if develop => vec![android(own)],
        "android" => vec![android(Arch::Arm64), android(Arch::X64)],
        // The processor that nearly all of these computers have, when this one is another.
        "windows" if !cfg!(windows) => vec![Target {
            system: System::Windows { gnu: true },
            arch: Arch::X64,
        }],
        "linux" if !cfg!(target_os = "linux") => vec![Target {
            system: System::Linux { musl: false },
            arch: Arch::X64,
        }],
        _ => vec![Target::host()],
    }
}

/// Whether there is a compiler for the programs of a target.
pub fn has_tools(target: &str) -> bool {
    let mut goals = goals(target, false).into_iter();
    goals.all(|goal| Compiler::find(goal).is_ok())
}

/// What a program with fonts of its own shows, on the systems of a target. What is wrong with it is found when it is built.
fn shown_letters(
    workspace: &Workspace,
    checked: &Checked,
    target: &str,
    optimize: Optimize,
) -> Option<Shown> {
    // Nothing else needs to know it, and it takes as long as a part of the build.
    if OfPackage::of(workspace).all.is_empty() {
        return None;
    }
    let only = MonoOptions {
        target: Some(Symbol::new(target)),
        ..MonoOptions::app()
    };
    let _step = progress::begin(What::Optimizing);
    let program = mono_with(checked.program.clone(), &only).ok()?;
    Some(Shown::of(&opt(program, &OptOptions::release(optimize))))
}

/// What a program uses that systems want to know, without what is left out of it for one of them.
#[derive(Default)]
pub struct Used {
    /// It sends requests.
    pub network: bool,
    /// What people are asked for.
    pub asks: Vec<&'static Ask>,
}

impl Used {
    pub fn of(checked: &Checked, target: &str, is_library: bool) -> Self {
        let only = MonoOptions {
            target: Some(Symbol::new(target)),
            exported: is_library,
            ..MonoOptions::app()
        };
        let Ok(program) = mono_with(checked.program.clone(), &only) else {
            return Self::default();
        };
        let uses = |fits: &dyn Fn(&str) -> bool| {
            let mut bodies = program.funcs.iter().map(|func| &func.body);
            bodies.any(|body| matches!(body, FuncBody::Intrinsic(name) if fits(name.as_str())))
        };
        Self {
            network: uses(&|name| name.starts_with("http.")),
            asks: ASKS
                .iter()
                // Nobody tells a program in another one where the device is.
                .filter(|ask| !(is_library && ask.service == "location"))
                .filter(|ask| uses(&|name| ask.has(name)))
                .collect(),
        }
    }
}

/// Packages for Linux, beside the program itself, which whoever makes one for a distribution wants to have.
fn for_linux(
    workspace: &Workspace,
    mut about: mosaic_bundle::App,
    files: Vec<mosaic_bundle::File>,
    program: &Path,
    options: &Options,
    folder: &mut Folder,
    content: &mut Content,
) -> Result<(), Failure> {
    let how = mosaic_bundle::Options {
        offline: options.offline,
        ..mosaic_bundle::Options::default()
    };
    let programs = [mosaic_bundle::Program::read(program).map_err(|e| refused(&e))?];
    about.files = files;
    let package = workspace.package();
    if let Some((name, mail)) = &package.publish.maintainer {
        let mut about = about.clone();
        (about.publisher, about.email) = (name.clone(), mail.clone());
        let made = pack(&about, &programs, Kind::Deb, &how, folder.path());
        made.map_err(|e| refused(&e))?
            .into_iter()
            .for_each(|made| put(made, folder, content));
    } else if package.manifest.is_some() {
        content.notes.push(
            "There is no `.deb`, because Debian has to know who takes care of it: `[publish]` with \
             `maintainer = \"Ada Example <ada@example.com>\"` in `mosaic.toml` says so."
                .to_owned(),
        );
    }
    match pack(&about, &programs, Kind::AppImage, &how, folder.path()) {
        Ok(made) => made.into_iter().for_each(|made| put(made, folder, content)),
        Err(mosaic_bundle::Error::Missing { tool, install }) if options.offline => {
            content.notes.push(format!("There is no AppImage, because {tool} isn't here. {install}, or build once without `--offline`."));
        }
        Err(error) => return Err(refused(&error)),
    }
    Ok(())
}

/// Makes a package, and says which one while that goes on.
fn pack(
    about: &mosaic_bundle::App,
    programs: &[mosaic_bundle::Program],
    kind: Kind,
    how: &mosaic_bundle::Options,
    out: &Path,
) -> Result<Vec<mosaic_bundle::Package>, mosaic_bundle::Error> {
    let step = progress::begin(What::Packing);
    step.now(kind.name());
    let made = mosaic_bundle::bundle(about, programs, kind, how, out)?;
    step.done();
    Ok(made)
}

/// A package is a part of the result, with what there is to say about it.
pub fn put(package: mosaic_bundle::Package, folder: &mut Folder, content: &mut Content) {
    let name = package
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    folder.has(&name, package.size);
    if let Some((major, minor)) = package.glibc {
        content.notes.push(format!(
            "`{name}` needs a system with glibc {major}.{minor} or a later one."
        ));
    }
    content.notes.extend(package.warnings);
}

/// Asks the linker for a list of what it puts into the program. Microsoft's has one without the crates.
fn wish_for_list(host: Target, list: &Path) -> Option<String> {
    let option = match host.system {
        System::MacOs | System::Ios { .. } => "-map",
        System::Windows { gnu: false } => return None,
        _ => "-Map",
    };
    Some(format!("-Wl,{option},{}", list.display()))
}

/// What every program is linked with: the finished one, or its source.
pub fn runtime<'a>(ready: Option<&'a Ready>, source: &'a Path) -> Result<Library<'a>, Failure> {
    let script = source.join("crates/mosaic_rt/tools/build.py");
    match ready {
        Some(ready) => Ok(Library::Ready(&ready.plain, ready.card.as_deref())),
        None if script.is_file() => Ok(Library::Source(source)),
        None => Err(Failure::tool(
            "what native programs of this kind are linked with isn't installed",
        )
        .hint(format!(
            "An installed `mosaic` has it for programs of its own system. For other systems, phones and `--lib`, Rust builds it from the source: \
             `{FROM_SOURCE}`."
        ))),
    }
}

/// Puts the files that a program uses beside it.
pub fn take_along(files: &[mosaic_bundle::File], folder: &mut Folder) -> Result<(), Failure> {
    for file in files {
        let bytes = fs::read(&file.path).map_err(|error| {
            let place = shown(&file.path);
            Failure::tool(format!("`{place}` can't be read: {}", describe(&error)))
        })?;
        folder.write(&format!("assets/{}", file.name), &bytes)?;
    }
    Ok(())
}

/// Installs a command that can build for every system.
pub const FROM_SOURCE: &str = "cargo install --git https://github.com/jay3332/mosaic mosaic_cli";

/// Whether the source is still where this command was built.
pub fn has_source() -> bool {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/mosaic_rt/tools/build.py")
        .is_file()
}

/// Finished libraries, for computers without the source of Mosaic. `tools/libraries.py` makes them.
pub struct Ready {
    plain: PathBuf,
    /// With the renderer for graphics cards.
    card: Option<PathBuf>,
}

impl Ready {
    /// One for everything. Whoever names it knows what is in it.
    pub fn named(library: PathBuf) -> Self {
        Self {
            card: Some(library.clone()),
            plain: library,
        }
    }

    /// Those for a target, if they are installed.
    fn of(target: Target, front: Front) -> Option<Self> {
        if let Some(named) = env::var_os("MOSAIC_LIBRARY").filter(|name| !name.is_empty()) {
            return Some(Self::named(named.into()));
        }
        let program = env::current_exe().ok()?;
        // The second one is for Windows, where a program has a folder of its own.
        let places = ["../lib/mosaic", "lib/mosaic"];
        places.into_iter().find_map(|below| {
            let folder = program.parent()?.join(below).join(target.rust_name());
            let one = |name: &str| Some(folder.join(name)).filter(|library| library.is_file());
            Some(match front {
                Front::Line => Self {
                    plain: one("libmosaic_rt_line.a")?,
                    card: None,
                },
                Front::Asks => Self {
                    plain: one("libmosaic_rt_asks.a")?,
                    card: None,
                },
                Front::Terminal => Self {
                    plain: one("libmosaic_rt_terminal.a")?,
                    card: None,
                },
                _ => Self {
                    plain: one("libmosaic_rt.a")?,
                    card: one("libmosaic_rt_gpu.a"),
                },
            })
        })
    }
}

/// The licenses of everything in a program, with the renderer or kernels for graphics cards if it has them, and with those of the fonts that it brings.
///
/// Without a front, it is a library that only paints pictures.
pub fn notices(
    host: Target,
    front: Option<Front>,
    [has_card, has_kernels]: [bool; 2],
    fonts: &[Notice],
) -> String {
    // As `mosaic_c::whole` makes the library.
    let mut features = match front {
        None => vec!["images", "shaping", "picture-emoji"],
        Some(Front::Line) => vec!["command-line"],
        Some(Front::Asks) => vec!["images", "terminal", "command-line"],
        Some(Front::Terminal) => vec!["images", "terminal"],
        Some(_) => vec![
            "images",
            "shaping",
            "picture-emoji",
            "desktop",
            "accessibility",
            "x11",
            "wayland",
        ],
    };
    if has_card {
        features.push("gpu");
    }
    if has_kernels {
        features.push("kernels");
    }
    // Icons are a part of the usual controls.
    let mut all = mosaic_rt::notices::notices(host.rust_name(), &features, true);
    all.extend_from_slice(fonts);
    mosaic_rt::notices::as_text(&all)
}

/// What the packages say about C libraries.
pub fn links(workspace: &Workspace, host: Target) -> Links {
    let mut links = Links::default();
    for package in &workspace.loaded().packages {
        for link in &package.links {
            let settings = link.for_target(host.system.name());
            links.add(
                &package.folder,
                &Link {
                    library: &link.library,
                    include: &settings.include,
                    folders: &settings.folders,
                    sources: &settings.sources,
                    is_static: settings.is_static,
                },
            );
        }
    }
    links
}

/// Whether the program is to blame or something on this computer.
pub fn wrong(error: whole::Error) -> Result<Vec<Diagnostic>, Failure> {
    match error {
        whole::Error::Program(found) => Ok(vec![*found]),
        whole::Error::Problems(problems) => {
            let found = problems.into_iter().map(|problem| {
                let message = format!("native programs can't have this yet: {}", problem.text);
                Diagnostic::error("program.unsupported", problem.span, message)
            });
            Ok(found.collect())
        }
        whole::Error::NoRenderer => Err(Failure::tool(error.to_string()).hint(format!(
            "`renderer = \"software\"` in `mosaic.toml` builds it without. With Rust, `{FROM_SOURCE}` has everything."
        ))),
        whole::Error::Build(driver::Error::Library { span, .. }) => {
            let text = error.to_string();
            if let Some(message) = without_context(&text) {
                let found = Diagnostic::error("extern.context", span, message);
                return Ok(vec![found.note("add it with a function of your own in `sources`")]);
            }
            let mut lines = text.lines();
            let first = lines.next().unwrap_or_default().trim_end_matches(':');
            let found = Diagnostic::error("extern.library", span, first);
            Ok(vec![lines.fold(found, |found, line| found.note(line))])
        }
        whole::Error::Build(driver::Error::NoCompiler {
            target,
            tried,
            help,
        }) => {
            let message = format!(
                "there is no C compiler for {target}, which native programs need. Looked for {}",
                tried.join(", ")
            );
            Err(help.into_iter().fold(Failure::tool(message), Failure::hint))
        }
        whole::Error::Build(driver::Error::Link { message }) if message.contains("mos_js_call") => {
            Err(Failure::tool("the program uses JavaScript, which native programs can't run yet")
                .hint("Build it for the web, or let only `web` be among the `targets` of the app."))
        }
        other => {
            let text = other.to_string();
            let mut lines = text.lines();
            let failure = Failure::tool(lines.next().unwrap_or_default().trim_end_matches(':'));
            Err(lines.fold(failure, Failure::hint))
        }
    }
}

/// The sentence in the output of a C compiler that a library has no `void *` for a function of the program. Compilers write other things around it.
fn without_context(text: &str) -> Option<&str> {
    let at = text.find(NO_CONTEXT)?;
    let name = text[..at].trim_end().strip_suffix('`')?.rfind('`')?;
    let end = " is called";
    let rest = text[at..].find(end)?;
    Some(&text[name..at + rest + end.len()])
}

#[test]
fn the_sentence_of_a_library_without_context() {
    let said = "foreign_0.c:3:1: error: static assertion failed: \"`atexit` has no `void *` behind the function, so nobody knows whose `run` is called\"\n    3 | `x`";
    assert_eq!(
        without_context(said),
        Some("`atexit` has no `void *` behind the function, so nobody knows whose `run` is called")
    );
    assert_eq!(without_context("error: `atexit` isn't there"), None);
}

pub fn refused(error: &mosaic_bundle::Error) -> Failure {
    Failure::tool(format!("the package can't be made: {error}"))
}

pub fn unwritable(place: &Path, error: &std::io::Error) -> Failure {
    Failure::tool(format!(
        "`{}` can't be written: {}",
        shown(place),
        describe(error)
    ))
}

#[cfg(test)]
mod tests {
    use mosaic_check::{Project, check, reasons};

    use super::Used;

    const WHERE: &str = r#"import std.location.{location}

export component Here {
  consume location, system
  state note = ""
  Text(note)
  mount {
    if system.platform() != "android" {
      note = if let ok(place) = await location.now() { "Within ${place.accuracy} m" } else { "?" }
    }
  }
}

app Around {
  window Main { Here() }
}
"#;

    #[test]
    fn only_who_asks_needs_a_reason() {
        let unsaid = |text: &str, target| {
            let project = Project::single("main.mos", text);
            let checked = check(&project);
            let wrong: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
            assert!(wrong.is_empty(), "{wrong:?}");
            let asks = Used::of(&checked, target, false).asks;
            let found = reasons(&project, &checked.program, target, &asks);
            found.into_iter().map(|d| d.message).collect::<Vec<_>>()
        };
        let message = ["`Around` uses `location`, and doesn't say why"];
        assert_eq!(unsaid(WHERE, "ios"), message);
        assert_eq!(unsaid(WHERE, "macos"), message);
        // It only asks elsewhere.
        assert!(unsaid(WHERE, "android").is_empty());
        let said = WHERE.replace(
            "app Around {",
            "app Around {\n  location_reason = \"To show how exact it is.\"",
        );
        assert!(unsaid(&said, "ios").is_empty());
    }

    #[test]
    fn a_library_finds_no_place() {
        let checked = check(&Project::single("main.mos", WHERE));
        assert!(Used::of(&checked, "ios", true).asks.is_empty());
    }
}
