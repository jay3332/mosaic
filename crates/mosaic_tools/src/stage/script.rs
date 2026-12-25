//! The program that is shown: checked, and without what the component doesn't reach.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FileId, SourceMap, Symbol};
use mosaic_check::Checked;
use mosaic_interp::Look;
use mosaic_interp::tools::{Given, Setup};
use mosaic_ir::expr::Const;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::view::CellKind;
use mosaic_ir::{App, Expr, ExprKind, FuncBody, Program};
use mosaic_scene::Size;
use mosaic_syntax::ast::ItemKind;

use super::for_now::Added;
use super::{Extent, Refusal, Subject, Surroundings};
use crate::answer::Failure;
use crate::report::View;
use crate::workspace::Workspace;

/// A program that was checked. A [`Workspace`] keeps it until something changes.
#[derive(Debug)]
pub(crate) struct Script {
    key: Key,
    checked: Checked,
    added: Added,
}

/// What a check was for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Key {
    /// Files that count as if they weren't there.
    left_out: BTreeSet<FileId>,
    /// Components and implementations of the library that are shown, whether the program uses them or not.
    library: BTreeSet<String>,
    /// The theme in place of that of the app.
    theme: Option<String>,
}

impl Script {
    /// The program of a workspace, from the last time if it was needed for the same.
    fn of(workspace: &Workspace, key: &Key) -> Arc<Self> {
        let known = workspace.scripts();
        let fits = |script: &&Arc<Self>| {
            script.key.left_out == key.left_out
                && script.key.library.is_superset(&key.library)
                && (key.theme.is_none() || script.key.theme == key.theme)
        };
        if let Some(script) = known.borrow().iter().find(fits) {
            return script.clone();
        }
        let mut project = workspace.project().clone();
        for file in &key.left_out {
            project.remove_file(*file);
        }
        project.parse_all();
        let added = Added::to(&mut project, key.theme.as_deref());
        let library = key.library.iter().chain(&added.library);
        let library: Vec<&str> = library.map(String::as_str).collect();
        let mut checked = mosaic_check::check_for(&project, &library);
        added.complete(&mut checked);
        let script = Arc::new(Self {
            key: key.clone(),
            checked,
            added,
        });
        known.borrow_mut().push(script.clone());
        script
    }

    fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        let all = self.checked.diagnostics.iter();
        all.filter(|d| d.is_error() && !self.added.has(d))
    }
}

/// A program with everything that is around it, ready to run: on a [`Stage`](super::Stage), or with a platform and windows of its
/// own, as in `mosaic run`.
///
/// ```no_run
/// use mosaic_tools::stage::{self, Play, Surroundings};
///
/// # fn main() -> Result<(), mosaic_tools::stage::Refusal> {
/// let (workspace, subject) = stage::open(None)?;
/// let play = Play::new(&workspace, &subject, &Surroundings::default())?;
/// let runtime = mosaic_interp::Runtime::new(play.program.clone(), Box::new(mosaic_interp::platform::Memory::default()), Default::default());
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Play {
    /// The program, with only what the subject reaches.
    pub program: Rc<Program>,
    /// How [`mosaic_interp::tools::Session`] starts it.
    pub setup: Setup,
    /// What is shown.
    pub subject: Subject,
    /// What is around it.
    pub around: Surroundings,
    /// The texts that places in the program are in.
    pub sources: Rc<SourceMap>,
    /// Files that have errors, or import one that has. The program runs without them, because the subject doesn't need them.
    pub left_out: Vec<String>,
    /// Services that have no implementation of their own, each with those that there are.
    open_services: Vec<(String, Vec<String>)>,
}

impl Play {
    /// Checks a program, unless that was done since its last change, and takes what is needed of it.
    pub fn new(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        let shown = subject.file(workspace);
        let Some(shown) = shown else {
            return Err(Failure::usage(match subject {
                Subject::App(_) => format!("{} has no `app`", workspace.name()),
                Subject::Component { file, name } => format!(
                    "`{name}` is gone: {} has no file `{file}`",
                    workspace.name()
                ),
            })
            .into());
        };
        if let Some(theme) = &around.theme {
            let all = super::themes(workspace);
            if !all.iter().any(|(name, _)| name == theme) {
                let all: Vec<_> = all.iter().map(|(name, _)| format!("`{name}`")).collect();
                let failure = Failure::usage(format!("there is no theme `{theme}`"));
                return Err(failure.hint(format!("There is {}.", all.join(", "))).into());
            }
        }
        let mut key = Key {
            theme: around.theme.clone(),
            ..Key::default()
        };
        key.library
            .extend(around.services.iter().map(|(_, by)| by.clone()));
        if let Subject::Component { name, .. } = subject
            && workspace.project().is_std(shown)
        {
            key.library.insert(name.clone());
        }
        let mut script = Script::of(workspace, &key);
        let errors = || {
            Refusal::Errors(View {
                first: Some(shown),
                ..View::default()
            })
        };
        if workspace
            .loaded()
            .diagnostics
            .iter()
            .any(Diagnostic::is_error)
        {
            return Err(errors());
        }
        if script.errors().next().is_some() {
            key.left_out =
                with_importers(workspace, script.errors().map(|d| d.span.file).collect());
            if key.left_out.contains(&shown) {
                return Err(errors());
            }
            script = Script::of(workspace, &key);
            if script.errors().next().is_some() {
                return Err(errors());
            }
        }
        let path = |file: &FileId| workspace.sources().file(*file).path.clone();
        let left_out = key.left_out.iter().map(path).collect();
        let (program, component) = take(&script.checked.program, subject, shown, around)?;
        let mut play = Self {
            program: Rc::new(program),
            setup: Setup {
                component,
                ..Setup::default()
            },
            subject: subject.clone(),
            around: around.clone(),
            sources: Rc::new(workspace.sources().clone()),
            left_out,
            open_services: open_services(&script.checked.program),
        };
        play.surround();
        Ok(play)
    }

    /// The same program with something else around it. Only another theme or service can mean that it is checked again.
    pub fn with(&self, workspace: &Workspace, around: &Surroundings) -> Result<Self, Refusal> {
        if self.around.theme != around.theme || self.around.services != around.services {
            return Self::new(workspace, &self.subject, around);
        }
        let mut play = self.clone();
        play.around = around.clone();
        play.surround();
        Ok(play)
    }

    /// Puts what is around the program into the form that a session needs.
    fn surround(&mut self) {
        let (around, program) = (&self.around, &self.program);
        let size = self.size();
        let mut services = around.services.clone();
        if self.setup.component.is_some() {
            // A component of an app gets what the app provides.
            for (service, by) in program.app.iter().flat_map(|app| &app.provides) {
                let service = program.services[*service].name;
                if by.props.is_empty()
                    && !services.iter().any(|(known, _)| service == known.as_str())
                {
                    services.push((service.to_string(), program.comps[by.comp].name.to_string()));
                }
            }
        }
        self.setup = Setup {
            component: self.setup.component.take(),
            props: around
                .props
                .iter()
                .map(|(name, value)| (name.clone(), Given::Json(value.clone())))
                .collect(),
            samples: true,
            size: Size::new(size.width, size.height.unwrap_or(super::HIGH)),
            scale: around.scale,
            look: Look {
                dark: around.dark,
                reduced_motion: around.reduced_motion,
                rtl: around.is_rtl(),
            },
            // The app has it: see `use_theme`.
            theme: None,
            tokens: Vec::new(),
            services,
            still: true,
        };
    }

    /// What to do if a message says that a service is missing.
    pub(super) fn missing(&self, message: &str) -> Option<String> {
        let mut services = self.open_services.iter();
        let (service, all) =
            services.find(|(service, _)| message.contains(&format!("`{service}`")))?;
        Some(match &all[..] {
            [] => format!(
                "nothing implements it yet, which takes a `service Fake for {service} {{ … }}`"
            ),
            all => {
                let all: Vec<_> = all.iter().map(|by| format!("`{service}={by}`")).collect();
                format!("say what takes its place: with {}", all.join(" or "))
            }
        })
    }

    /// The size of the window: what was asked for, that of the window of the app, or that of a phone for a component.
    pub fn size(&self) -> Extent {
        if let Some(size) = self.around.size {
            return size;
        }
        if self.setup.component.is_some() {
            return Extent::PHONE;
        }
        let window = self.program.app.iter().flat_map(|app| &app.windows).next();
        let side = |name: &str| {
            let (_, value) = window?.args.iter().find(|(arg, _)| *arg == name)?;
            constant(&self.program, value).map(|side| side as f32)
        };
        Extent {
            width: side("width").unwrap_or(Extent::DESK.width),
            height: side("height").or(Extent::DESK.height),
        }
    }
}

/// A number that is written as it is, or that a function gives which does nothing else.
fn constant(program: &Program, value: &Expr) -> Option<f64> {
    match &value.kind {
        ExprKind::Const(Const::Float(number)) => Some(*number),
        ExprKind::Call(func, _, args) if args.is_empty() => match &program.funcs[*func].body {
            FuncBody::Expr(value) => constant(program, value),
            _ => None,
        },
        _ => None,
    }
}

/// Copies what a subject needs out of a program. Also gives the path of its component.
fn take(
    program: &Program,
    subject: &Subject,
    file: FileId,
    around: &Surroundings,
) -> Result<(Program, Option<String>), Failure> {
    let mut program = program.clone();
    use_theme(&mut program, around);
    let mut options = MonoOptions::app();
    let mut component = None;
    match subject {
        Subject::App(None) => {}
        Subject::App(Some(address)) => go_to(&mut program, address),
        Subject::Component { name, .. } => {
            let mut comps = program.comps.iter();
            let Some(comp) = comps.find(|c| c.span.file == file && c.name == name.as_str()) else {
                return Err(Failure::usage(format!("`{name}` is gone")));
            };
            options.roots.push(comp.path);
            component = Some(comp.path.to_string());
            if let Some(app) = &mut program.app {
                // Its theme and services count for the component too.
                app.windows.clear();
                app.routes.clear();
            }
        }
    }
    for (service, by) in &around.services {
        let services = || program.services.iter().map(|s| s.name.as_str());
        if !services().any(|name| name == service) {
            let failure = Failure::usage(format!("there is no service `{service}`"));
            return Err(match closest(service, services()) {
                Some(near) => failure.hint(format!("There is `{near}`.")),
                None => failure,
            });
        }
        let implements = |c: &&mosaic_ir::Component| {
            let of = c
                .implements
                .as_ref()
                .map(|i| program.services[i.service].name);
            of.is_some_and(|of| of == service.as_str())
        };
        let mut all: Vec<_> = program.comps.iter().filter(implements).collect();
        let Some(found) = all.iter().find(|c| c.name == by.as_str()) else {
            // What it does by itself has the name of the service.
            all.retain(|c| c.name != service.as_str());
            let names: Vec<_> = all.iter().map(|c| format!("`{}`", c.name)).collect();
            let hint = match names.is_empty() {
                true => format!("Write one with `service {by} for {service} {{ … }}`."),
                false => format!("There is {}.", names.join(", ")),
            };
            return Err(Failure::usage(format!(
                "nothing called `{by}` implements the service `{service}`"
            ))
            .hint(hint));
        };
        options.roots.push(found.path);
    }
    let program =
        mono_with(program, &options).map_err(|error| Failure::tool(error.message.clone()))?;
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::default()
    };
    Ok((opt(program, &options), component))
}

/// Makes the theme that somebody wants that of the app. A program without an app gets one for it: only with an app, its theme also
/// counts in its dark form when values are written into the program.
fn use_theme(program: &mut Program, around: &Surroundings) {
    let name = around.theme.as_deref().unwrap_or("Base");
    let mut themes = program.themes.iter_enumerated();
    let Some((theme, _)) = themes.find(|(_, theme)| theme.name == name) else {
        return;
    };
    if program.app.is_some() && around.theme.is_none() {
        return;
    }
    let app = program.app.take().unwrap_or_else(|| App {
        name: Symbol::new(""),
        id: String::new(),
        title: String::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme,
        dark_theme: theme,
        terminal_theme: theme,
        fidelity: Default::default(),
        optimize: Default::default(),
        provides: Vec::new(),
        windows: Vec::new(),
        routes: Vec::new(),
        span: Default::default(),
    });
    program.app = Some(App {
        theme,
        dark_theme: theme,
        ..app
    });
}

/// Lets the program begin at an address: that is what the history of `router` starts with.
fn go_to(program: &mut Program, address: &str) {
    let router = program
        .services
        .iter()
        .find(|service| service.name == "router");
    let Some(comp) = router.and_then(|service| service.default) else {
        return;
    };
    let cells = &mut program.comps[comp].cells;
    let history = cells.iter_mut().find(|cell| cell.name == "history");
    if let Some(CellKind::State(code)) = history.map(|cell| &mut cell.kind)
        && let ExprKind::List(places) = &mut code.expr.kind
        && let Some(place) = places.last_mut()
    {
        place.kind = ExprKind::Const(Const::Str(Symbol::new(address)));
    }
}

fn open_services(program: &Program) -> Vec<(String, Vec<String>)> {
    let open = program
        .services
        .iter_enumerated()
        .filter(|(_, service)| service.default.is_none());
    let named = open.map(|(id, service)| {
        let all = program.comps.iter();
        let all = all.filter(|c| c.implements.as_ref().is_some_and(|i| i.service == id));
        (
            service.name.to_string(),
            all.map(|c| c.name.to_string()).collect(),
        )
    });
    named.collect()
}

/// Files, and all that import one of them, directly or not.
fn with_importers(workspace: &Workspace, mut files: BTreeSet<FileId>) -> BTreeSet<FileId> {
    let project = workspace.project();
    let mut open: Vec<FileId> = files.iter().copied().collect();
    while let Some(file) = open.pop() {
        for other in project.files().filter(|other| !project.is_std(*other)) {
            if files.contains(&other) {
                continue;
            }
            let Some(path) = project.import_path(file, other) else {
                continue;
            };
            let items = &project.parsed(other).module.items;
            let is_path = |item: &mosaic_syntax::ast::Item| match &item.kind {
                ItemKind::Import(import) => import
                    .path
                    .iter()
                    .map(|part| part.name.as_str())
                    .eq(path.split('.')),
                _ => false,
            };
            if items.iter().any(is_path) {
                files.insert(other);
                open.push(other);
            }
        }
    }
    files
}
