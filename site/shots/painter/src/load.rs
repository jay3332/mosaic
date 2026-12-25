//! Programs with the real library: a file, or a package with all of its files and those that it needs, lowered by the real checker.
//!
//! What a picture needs beyond the program is written as Mosaic too and lowered with it: another view in place of those of the window, fakes
//! for the outside world, which are provided over those of the app, and an ear for links that lead to another place in the app.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use mosaic_base::{Diagnostic, FileId};
use mosaic_check::Project;
use mosaic_check::package::Loader;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::{App, CompId, FuncBody, Program, Provided, ServiceId, ThemeId, View, Window};
use mosaic_syntax::ast::{self, ArgKind, ItemKind};

use crate::source::{self, Edit};
use crate::{Result, wrong};

/// What the `router` reads to learn where a link leads that was clicked: the "file" is there as soon as there is one.
pub const LINK: &str = "shots://link";

/// What is added to the `router` of the library, because nobody follows links yet that lead to a place in the app. Some views do it themselves
/// as well, and then there is nothing left to do.
const FOLLOW: &str = "
  mount {
    while true {
      if let .ok(to) = await shot_link(\"shots://link\"), to != path { push(to) }
    }
  }
}

async intrinsic func shot_link(path: string) -> Result<string, FileError>
";

/// What to load, and what to show of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    /// A file, or a folder with a `mosaic.toml`.
    pub path: PathBuf,
    /// A folder with the library, in place of the one that this program was built with.
    pub library: Option<PathBuf>,
    /// Views in place of those of the window.
    pub view: Option<String>,
    /// The name of a window, if not the first one.
    pub window: Option<String>,
    /// The name of a theme in place of those of the app.
    pub theme: Option<String>,
    /// The address at which the app starts.
    pub at: Option<String>,
    /// A file with services that take the place of those of the app.
    pub fakes: Option<PathBuf>,
    /// Print warnings, everything that is written here, and the lowered program.
    pub verbose: bool,
}

/// A program that is ready to run.
pub struct Loaded {
    pub program: Program,
    /// The size that the app gives to its window.
    pub size: (Option<f32>, Option<f32>),
    /// The app is for terminals and nothing else.
    pub is_for_terminals: bool,
}

/// Every `.mos` file below a folder, with its path from there.
fn files_in(folder: &Path, before: &str, out: &mut Vec<(String, String)>) -> Result<()> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    for entry in std::fs::read_dir(folder)
        .map_err(|e| failed(folder, e))?
        .flatten()
    {
        let (path, name) = (
            entry.path(),
            entry.file_name().to_string_lossy().into_owned(),
        );
        if path.is_dir() {
            files_in(&path, &format!("{before}{name}/"), out)?;
        } else if name.ends_with(".mos") {
            out.push((
                format!("{before}{name}"),
                std::fs::read_to_string(&path).map_err(|e| failed(&path, e))?,
            ));
        }
    }
    Ok(())
}

/// Puts a library from the disk in the place of the one that was there when this program was built.
fn take_library(project: &mut Project, folder: &Path) -> Result<()> {
    let mut found = Vec::new();
    files_in(folder, "std/", &mut found)?;
    let known: Vec<_> = project
        .files()
        .filter(|file| project.is_std(*file))
        .collect();
    for file in known {
        let path = &project.sources().file(file).path;
        match found.iter().position(|(other, _)| other == path) {
            Some(at) => project.set_file(file, found.swap_remove(at).1),
            None => project.remove_file(file),
        }
    }
    match found.first() {
        Some((path, _)) => wrong(format!(
            "{path} is new in the library, so this program has to be built again"
        )),
        None => Ok(()),
    }
}

/// Changes the text of a file.
fn change(project: &mut Project, file: FileId, by: impl FnOnce(&str) -> String) {
    let text = by(&project.sources().file(file).text);
    project.set_file(file, text);
}

/// Lets the `router` follow links, and lets the app start somewhere else.
fn complete_library(project: &mut Project, at: Option<&str>) -> Result<()> {
    let library: Vec<_> = project
        .files()
        .filter(|file| project.is_std(*file))
        .collect();
    let find = |project: &Project, name: &str| {
        let is_it = |file: &&FileId| project.sources().file(**file).path.ends_with(name);
        library
            .iter()
            .find(is_it)
            .copied()
            .ok_or_else(|| format!("the library has no {name}"))
    };
    let services = find(project, "core/services.mos")?;
    let items = &project.parsed(services).module.items;
    let router = items
        .iter()
        .find(|item| matches!(&item.kind, ItemKind::Service(of) if of.name.name == "router"));
    let end = router
        .ok_or("the library has no service `router`")?
        .span
        .end as usize;
    // In the place of its last bracket
    change(project, services, |text| {
        format!(
            "{}{}{}",
            &text[..end - 1],
            FOLLOW.trim_start_matches('\n'),
            &text[end..]
        )
    });
    if let Some(at) = at {
        let usual = "state history: List<string> = [\"/\"]";
        if !project.sources().file(services).text.contains(usual) {
            return wrong(
                "the service `router` of the library has changed, so `--at` doesn't know where to put the address",
            );
        }
        let at = at
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$");
        change(project, services, |text| {
            text.replace(usual, &format!("state history: List<string> = [\"{at}\"]"))
        });
    }
    Ok(())
}

/// Messages as people read them.
fn shown<'d>(project: &Project, all: impl IntoIterator<Item = &'d Diagnostic>) -> String {
    let texts = all
        .into_iter()
        .map(|d| mosaic_base::render::text(project.sources(), d, false));
    texts.collect::<Vec<_>>().join("\n")
}

/// The `app` of a file.
fn app_in(project: &Project, file: FileId) -> Option<(ast::App, mosaic_base::Span)> {
    project
        .parsed(file)
        .module
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::App(app) => Some((app.clone(), item.span)),
            _ => None,
        })
}

/// The first of the names `usual`, `usual_2`, … that is free. Generated files stand next to those of the program.
fn free_name(project: &Project, usual: &str) -> String {
    let is_free = |name: &String| {
        project
            .files()
            .all(|file| !project.sources().file(file).path.ends_with(name.as_str()))
    };
    let mut names =
        std::iter::once(format!("{usual}.mos")).chain((2..).map(|n| format!("{usual}_{n}.mos")));
    names.find(is_free).expect("there are enough numbers")
}

/// A component that provides services around an empty box.
fn provider(name: &str, provides: &[(String, String)]) -> String {
    let mut text = format!("component {name} {{\n");
    for (service, value) in provides {
        writeln!(text, "provide {service} = {value} {{").unwrap();
    }
    writeln!(text, "Box(){}\n}}", " }".repeat(provides.len())).unwrap();
    text
}

/// Services from a file that take the place of others: those that an `app` in it provides, or else each one that it exports.
/// Gives the path that the file has among those of the program.
fn fakes_in(
    project: &mut Project,
    package: mosaic_check::PackageId,
    path: &Path,
) -> Result<String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = free_name(project, "shot_fakes");
    let file = project.add_file(package, &name, text.as_str());
    let place = project.sources().file(file).path.clone();
    if !project.parsed(file).is_ok() {
        let all = shown(project, &project.parsed(file).diagnostics);
        return wrong(all.replace(&place, &path.display().to_string()));
    }
    let slice = |span| project.sources().slice(span).to_owned();
    let mut provides = Vec::new();
    let mut without_app = text.clone();
    if let Some((app, span)) = app_in(project, file) {
        for (service, value) in &app.provides {
            provides.push((slice(path_span(service)), slice(value.span)));
        }
        // A program has only one `app`.
        without_app = source::edited(&text, vec![Edit::replace(span, String::new())]);
    } else {
        for item in &project.parsed(file).module.items {
            if let ItemKind::Service(service) = &item.kind
                && let (true, Some(of)) = (item.exported, &service.implements)
            {
                provides.push((slice(path_span(of)), format!("{}()", service.name.name)));
            }
        }
    }
    if provides.is_empty() {
        return wrong(format!(
            "{} exports no service that implements another one, and has no `app` that provides one",
            path.display()
        ));
    }
    project.set_file(
        file,
        format!("{without_app}\n{}", provider("ShotFakes", &provides)),
    );
    Ok(place)
}

fn path_span(path: &ast::Path) -> mosaic_base::Span {
    let (first, last) = (path.parts[0].span, path.parts[path.parts.len() - 1].span);
    mosaic_base::Span::new(first.file, first.start, last.end)
}

/// Lowers a program.
pub fn load(wanted: &Wanted) -> Result<Loaded> {
    // Never the network, and nothing is written.
    let loader = Loader {
        offline: true,
        save_lock: false,
        ..Loader::default()
    };
    let loaded = loader.load(&wanted.path);
    let mut project = loaded.project.clone();
    let wrong_packages: Vec<_> = loaded.diagnostics.iter().filter(|d| d.is_error()).collect();
    let Some(package) = loaded
        .packages
        .first()
        .filter(|_| wrong_packages.is_empty())
    else {
        return wrong(shown(&project, wrong_packages));
    };
    let package = package.id;
    if let Some(folder) = &wanted.library {
        take_library(&mut project, folder)?;
    }
    let own: Vec<_> = project
        .files()
        .filter(|file| loaded.place(*file).is_some() && !project.is_std(*file))
        .collect();
    for &file in &own {
        if !project.parsed(file).is_ok() {
            return wrong(shown(&project, &project.parsed(file).diagnostics));
        }
    }
    complete_library(&mut project, wanted.at.as_deref())?;

    // The app, and the file whose names are known in what is shown
    let given = loaded.file_at(&wanted.path);
    let mut apps = own
        .iter()
        .filter_map(|&file| Some((file, app_in(&project, file)?.0)));
    let app = given
        .and_then(|file| Some((file, app_in(&project, file)?.0)))
        .or_else(|| apps.next());
    let home = given.or(app.as_ref().map(|(file, _)| *file));
    let Some(home) = home.or_else(|| {
        own.iter()
            .copied()
            .find(|file| project.sources().file(*file).path.ends_with("main.mos"))
    }) else {
        return wrong("the package has no `app`: name one of its files, or a view with --view");
    };
    let slice = |span| project.sources().slice(span).to_owned();
    // The window, and what stands in its place
    let mut added: HashMap<FileId, String> = HashMap::new();
    let mut size = (None, None);
    let targets = app.as_ref().map_or(&[][..], |(_, app)| &app.targets);
    let is_for_terminals =
        !targets.is_empty() && targets.iter().all(|target| target.name == "terminal");
    if let Some((_, app)) = &app {
        let window = match &wanted.window {
            Some(name) => app
                .windows
                .iter()
                .find(|window| window.name.name.as_str() == name),
            None => app.windows.first(),
        };
        if let (Some(name), None) = (&wanted.window, window) {
            return wrong(format!("the app has no window {name}"));
        }
        for arg in window.map_or(&[][..], |window| &window.args) {
            let ArgKind::Value {
                name: Some(name),
                value,
                ..
            } = &arg.kind
            else {
                continue;
            };
            let px = slice(value.span)
                .strip_suffix("px")
                .and_then(|number| number.parse().ok());
            match name.name.as_str() {
                "width" => size.0 = px,
                "height" => size.1 = px,
                _ => {}
            }
        }
    }
    if let Some(view) = &wanted.view {
        added.insert(home, format!("\ncomponent ShotWindow {{\n{view}\n}}\n"));
    }
    let fakes = match &wanted.fakes {
        Some(path) => Some((fakes_in(&mut project, package, path)?, path)),
        None => None,
    };
    let lines: HashMap<FileId, usize> = own
        .iter()
        .map(|file| (*file, project.sources().file(*file).text.lines().count()))
        .collect();
    for (file, text) in added {
        if wanted.verbose {
            eprintln!("// {}\n{text}", project.sources().file(file).path);
        }
        change(&mut project, file, |old| format!("{old}{text}"));
    }

    // The checker
    let checked = mosaic_check::check(&project);
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .collect();
    if !errors.is_empty() {
        let mut all = shown(&project, errors);
        if let Some((place, path)) = &fakes {
            all = all.replace(place, &path.display().to_string());
        }
        return wrong(format!("the checker doesn't accept this:\n{all}"));
    }
    if wanted.verbose {
        let is_own = |d: &&Diagnostic| {
            let line = project
                .sources()
                .file(d.span.file)
                .line_col(d.span.start)
                .line as usize;
            lines.get(&d.span.file).is_some_and(|count| line <= *count)
        };
        eprintln!(
            "{}",
            shown(&project, checked.diagnostics.iter().filter(is_own))
        );
    }
    let mut program = checked.program;

    for func in program.funcs.iter_mut() {
        if func.name.as_str() == "shot_link" {
            func.body = FuncBody::Intrinsic("files.read".into());
        }
    }
    let component = |program: &Program, name: &str| {
        let found = program
            .comps
            .iter_enumerated()
            .find(|(_, comp)| comp.name.as_str() == name && !project.is_std(comp.span.file));
        found.map(|(id, _)| id)
    };
    let theme = |program: &Program, name: &str| -> Result<ThemeId> {
        let mut all = program.themes.iter_enumerated();
        let found = all.find(|(_, theme)| theme.name.as_str() == name);
        found
            .map(|(id, _)| id)
            .ok_or_else(|| format!("there is no theme {name}"))
    };
    let main = |comp| Window {
        name: "Main".into(),
        comp,
        args: Vec::new(),
        titles: Vec::new(),
    };
    let mut app = match program.app.take() {
        Some(app) => app,
        None => {
            let mut exported = program
                .comps
                .iter_enumerated()
                .filter(|(_, comp)| comp.exported && comp.span.file == home);
            let root = component(&program, "ShotWindow")
                .or_else(|| component(&program, "App"))
                .or_else(|| exported.next_back().map(|(id, _)| id));
            let Some(root) = root else {
                return wrong(
                    "there is no `app`, no component `App` and nothing exported: say what to show with --view",
                );
            };
            let usual = theme(&program, "Base")?;
            let of_terminals = theme(&program, "TerminalTheme")?;
            App {
                name: "Shot".into(),
                id: "org.example.shot".into(),
                title: String::new(),
                titles: Vec::new(),
                version: "1".into(),
                icon: None,
                targets: Vec::new(),
                theme: usual,
                dark_theme: usual,
                terminal_theme: of_terminals,
                terminal_dark_theme: of_terminals,
                fidelity: Default::default(),
                optimize: Default::default(),
                windows: vec![main(root)],
                routes: Vec::new(),
                provides: Vec::new(),
                span: Default::default(),
            }
        }
    };
    if let Some(name) = &wanted.theme {
        let wanted = theme(&program, name)?;
        (app.theme, app.dark_theme) = (wanted, wanted);
        (app.terminal_theme, app.terminal_dark_theme) = (wanted, wanted);
    }
    if wanted.view.is_some() {
        let root = component(&program, "ShotWindow").expect("it was just written");
        app.windows = vec![main(root)];
    } else if let Some(name) = &wanted.window {
        app.windows
            .retain(|window| window.name.as_str() == name.as_str());
    }
    if wanted.fakes.is_some() {
        let comp = component(&program, "ShotFakes").expect("it was just written");
        let mut fakes = provided_in(&program, comp);
        let is_fake = |service: &ServiceId| fakes.iter().any(|(known, _)| known == service);
        app.provides.retain(|(service, _)| !is_fake(service));
        fakes.append(&mut app.provides);
        app.provides = fakes;
    }
    // An app without windows shows its current route.
    let root = app.windows.first().map(|window| window.comp);
    program.app = Some(app);
    let needed = root.and_then(|root| {
        let mut props = program.comps[root].props.iter();
        Some((root, props.find(|prop| prop.default.is_none())?))
    });
    if let Some((root, prop)) = needed {
        let (comp, name) = (
            &program.comps[root].name,
            &program.comps[root].cells[prop.cell].name,
        );
        return wrong(format!(
            "{comp} needs `{name}`: say what to show with --view '{comp}({name}: …)'"
        ));
    }
    // What was changed here can have other effects than before.
    mosaic_ir::effects::compute(&mut program);
    is_sound(&program, Stage::Checked, "after the checker")?;
    let program = mono_with(program, &MonoOptions::app()).map_err(|e| shown(&project, [&*e]))?;
    is_sound(&program, Stage::Mono, "without generics")?;
    if wanted.verbose {
        eprintln!("{}", mosaic_ir::print::program(&program));
    }
    Ok(Loaded {
        program,
        size,
        is_for_terminals,
    })
}

/// The services that a component provides, the outermost first.
fn provided_in(program: &Program, comp: CompId) -> Vec<(ServiceId, Provided)> {
    let mut all = Vec::new();
    for block in &program.comps[comp].blocks {
        for view in &block.views {
            if let View::ProvideService { service, value, .. } = view {
                all.push((*service, value.clone()));
            }
        }
    }
    all
}

fn is_sound(program: &Program, stage: Stage, when: &str) -> Result<()> {
    let problems = validate(program, stage);
    match problems.is_empty() {
        true => Ok(()),
        false => wrong(format!(
            "the program has mistakes {when}:\n{}",
            problems.join("\n")
        )),
    }
}
