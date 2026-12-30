//! The program that is shown: checked, and without what the component doesn't reach.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use mosaic_base::diagnostic::closest;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, FileId, SourceMap, Symbol};
use mosaic_check::{Asset, Checked, Seen};
use mosaic_interp::tools::{Given, Setup};
use mosaic_interp::{BeforeAct, Look};
use mosaic_ir::expr::Const;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, Sizes, opt};
use mosaic_ir::view::CellKind;
use mosaic_ir::{App, ExprKind, Program, ThemeId};
use mosaic_scene::Size;
use mosaic_syntax::ast::ItemKind;

use super::{Extent, Refusal, Subject, Surroundings, tested};
use crate::answer::{Failure, there_are};
use crate::report::View;
use crate::test;
use crate::workspace::Workspace;

/// A program that was checked. A [`Workspace`] keeps it until something changes.
#[derive(Debug)]
pub(crate) struct Script {
    key: Key,
    checked: Checked,
}

/// What a check was for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Key {
    /// Files that count as if they weren't there.
    left_out: BTreeSet<FileId>,
    /// Components and implementations that are shown, whether the program uses them or not.
    library: BTreeSet<String>,
    /// All other files are only looked at as far as this one uses them.
    shown: Option<FileId>,
}

impl Script {
    /// The program of a workspace, from the last time if it was needed for the same.
    fn of(workspace: &Workspace, key: &Key) -> Arc<Self> {
        let known = workspace.scripts();
        let fits = |script: &&Arc<Self>| {
            script.key.left_out == key.left_out
                && script.key.shown == key.shown
                && script.key.library.is_superset(&key.library)
        };
        if let Some(script) = known.borrow().iter().find(fits) {
            return script.clone();
        }
        let mut project = workspace.project().clone();
        for file in &key.left_out {
            project.remove_file(*file);
        }
        let library: Vec<&str> = key.library.iter().map(String::as_str).collect();
        let step = progress::begin(What::Checking);
        let checked = match key.shown {
            Some(shown) => mosaic_check::check_shown(&project, &library, shown),
            None => mosaic_check::check_for(&project, &library),
        };
        drop(step);
        let script = Arc::new(Self {
            key: key.clone(),
            checked,
        });
        known.borrow_mut().push(script.clone());
        script
    }

    /// What is wrong with the whole program, if this is about all of it.
    pub fn of_everything(&self) -> Option<&[Diagnostic]> {
        (self.key == Key::default()).then_some(&self.checked.diagnostics)
    }

    /// The files besides the modules that it was made of.
    pub(crate) fn seen(&self) -> &[Seen] {
        &self.checked.seen
    }

    fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        let all = self.checked.diagnostics.iter();
        all.filter(|d| d.is_error())
    }
}

/// A [`BeforeAct`] that can stand in a [`Play`].
#[derive(Clone)]
pub(crate) struct Watcher(pub BeforeAct);

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Watcher")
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
    /// Whether it was made with [`Play::quickly`].
    is_quick: bool,
    /// Whether the steps of its code are counted, for [`mosaic_interp::Runtime::take_spent`].
    pub counts: bool,
    /// Whether every turn is noted from the start.
    pub traces: bool,
    /// Drawings with `pixel` that take more steps than this aren't painted: [`mosaic_interp::Options::pixel_limit`].
    pub(crate) pixel_limit: Option<u64>,
    /// Sees what a test has on the screen: [`mosaic_interp::Options::before_act`].
    pub(crate) before_act: Option<Watcher>,
    /// Whether it is known that the test passes, so that it only has to run once.
    pub(crate) passes: bool,
    /// The texts that places in the program are in.
    pub sources: Rc<SourceMap>,
    /// Files that have errors, or import one that has. The program runs without them, because the subject doesn't need them.
    pub left_out: Vec<String>,
    /// The files that it names with `asset`. [`mosaic_check::Project::place_of_asset`] says where each of them is.
    pub assets: Vec<Asset>,
    /// Where the assets are, by name.
    pub(super) places: Rc<HashMap<String, PathBuf>>,
    /// The folders of the modules, if this is a test.
    pub(super) folders: Rc<HashMap<FileId, PathBuf>>,
    /// Services that are used and have no implementation of their own, each with those that there are.
    open_services: Vec<(String, Vec<String>)>,
}

impl Play {
    /// Checks a program, unless that was done since its last change, and takes what is needed of it.
    ///
    /// # Errors
    /// When what is needed has mistakes, or there is no such subject.
    pub fn new(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        let (play, _) = Self::of(workspace, std::slice::from_ref(subject), around, false)?;
        Ok(play)
    }

    /// The same for somebody who writes the program and wants to see it after every letter: of other files, only what the subject uses is
    /// checked. That is faster in large programs, and less is known about what is wrong in the rest of it.
    ///
    /// # Errors
    /// When what is needed has mistakes, or there is no such subject.
    pub fn quickly(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        let (play, _) = Self::of(workspace, std::slice::from_ref(subject), around, true)?;
        Ok(play)
    }

    /// One program for all of some subjects, which shows the first, and the path of the component that each of them shows. An app has to be the
    /// only one.
    fn of(
        workspace: &Workspace,
        subjects: &[Subject],
        around: &Surroundings,
        is_quick: bool,
    ) -> Result<(Self, Vec<Option<String>>), Refusal> {
        let mut files = Vec::with_capacity(subjects.len());
        for subject in subjects {
            files.push(file_of(workspace, subject)?);
        }
        let [subject, ..] = subjects else {
            return Err(Failure::usage("nothing is shown").into());
        };
        let shown = files[0];
        if let Some(theme) = &around.theme {
            let all = super::themes(workspace);
            if !all.iter().any(|(name, _)| name == theme) {
                let all: Vec<_> = all.iter().map(|(name, _)| format!("`{name}`")).collect();
                let failure = Failure::usage(format!("there is no theme `{theme}`"));
                return Err(failure.hint(there_are(all.len(), &all.join(", "))).into());
            }
        }
        // The library is looked at by what is shown of it.
        let is_own = !workspace.project().is_std(shown);
        let mut key = Key {
            shown: (is_quick && is_own).then_some(shown),
            ..Key::default()
        };
        let mut folders = HashMap::new();
        if subjects.iter().any(is_test) {
            tested::fits(around)?;
            key.library.extend(test::GIVEN.map(str::to_owned));
            let files: Vec<FileId> = workspace.files().collect();
            folders = test::folders(workspace, &files);
        }
        key.library
            .extend(around.services.iter().map(|(_, by)| by.clone()));
        if is_quick {
            // If some of them are needed, it is known only after this, and then nothing has to be checked again.
            let stand_ins = super::stand_ins(workspace).into_iter();
            let by = stand_ins.filter_map(|(pair, _)| Some(pair.split_once('=')?.1.to_owned()));
            key.library.extend(by);
        }
        for (subject, file) in subjects.iter().zip(&files) {
            if let Subject::Component { name, .. } = subject
                && workspace.project().is_std(*file)
            {
                key.library.insert(name.clone());
            }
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
        // A mistake in a file with data is only told for the first module that reads it, so there can be others.
        while script.errors().next().is_some() {
            // The file of a module, also for what is wrong in a file with data that it reads.
            let wrong = script.errors().map(|d| d.place_in_code().file);
            let wrong = with_importers(workspace, wrong.collect());
            if files.iter().any(|file| wrong.contains(file)) || wrong.is_subset(&key.left_out) {
                return Err(errors());
            }
            key.left_out.extend(wrong);
            script = Script::of(workspace, &key);
        }
        let path = |file: &FileId| workspace.sources().file(*file).path.clone();
        let left_out = key.left_out.iter().map(path).collect();
        let all: Vec<_> = subjects.iter().zip(files).collect();
        let program = take(&script.checked.program, &all, around)?;
        let shows = |(subject, file): &(&Subject, FileId)| {
            component_of(&script.checked.program, subject, *file)
        };
        let components: Vec<Option<String>> = all.iter().map(shows).collect();
        let open_services = open_services(&script.checked.program, &program);
        let mut play = Self {
            program: Rc::new(program),
            setup: Setup {
                component: components[0].clone(),
                ..Setup::default()
            },
            subject: subject.clone(),
            around: around.clone(),
            is_quick,
            counts: false,
            traces: false,
            pixel_limit: None,
            before_act: None,
            passes: false,
            sources: Rc::new(workspace.sources().clone()),
            left_out,
            places: Rc::new(
                script
                    .checked
                    .assets
                    .iter()
                    .filter_map(|asset| {
                        let place = workspace.project().place_of_asset(asset)?;
                        Some((asset.name.clone(), place))
                    })
                    .collect(),
            ),
            folders: Rc::new(folders),
            assets: script.checked.assets.clone(),
            open_services,
        };
        play.surround();
        Ok((play, components))
    }

    /// The same program with something else around it.
    pub fn with(&self, workspace: &Workspace, around: &Surroundings) -> Result<Self, Refusal> {
        let is_same = |a: &Surroundings, b: &Surroundings| {
            (&a.theme, &a.services, a.terminal) == (&b.theme, &b.services, b.terminal)
        };
        if !is_same(&self.around, around) {
            let subject = std::slice::from_ref(&self.subject);
            let (play, _) = Self::of(workspace, subject, around, self.is_quick)?;
            return Ok(play);
        }
        Ok(self.among(around))
    }

    /// The same without another theme or other services.
    fn among(&self, around: &Surroundings) -> Self {
        let mut play = self.clone();
        play.around = around.clone();
        play.surround();
        play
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
                rtl: around.rtl,
                can_hover: !around.touch,
                text_size: 0,
                high_contrast: false,
            },
            // The app has it: see `use_theme`.
            theme: None,
            tokens: Vec::new(),
            services,
            still: true,
        };
    }

    /// Services that nothing provides, each with the components that implement it.
    pub fn open_services(&self) -> &[(String, Vec<String>)] {
        &self.open_services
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

    /// Whether a [`Stage`](super::Stage) shows it in the cells of a terminal: if somebody wants that, or it is only made for one. A test
    /// runs as with `mosaic test`, which knows only windows, and so does the playground in a browser.
    pub fn is_in_cells(&self) -> bool {
        if cfg!(target_family = "wasm") {
            return false;
        }
        let is_test = matches!(self.subject, Subject::Test { .. });
        !is_test && (self.around.terminal || is_only_in_cells(&self.program))
    }

    /// The size of the window: what was asked for, that of the window of the app, or that of a phone for a component.
    pub fn size(&self) -> Extent {
        if let Some(size) = self.around.size {
            return size;
        }
        if self.setup.component.is_some() {
            return match self.is_in_cells() {
                true => Extent {
                    height: None,
                    ..Extent::TERMINAL
                },
                false => Extent::PHONE,
            };
        }
        if self.is_in_cells() {
            return Extent::TERMINAL;
        }
        self.size_of_window(0)
    }

    /// The size that a window of the app has on a desk.
    pub(super) fn size_of_window(&self, number: usize) -> Extent {
        let mut windows = self.program.app.iter().flat_map(|app| &app.windows);
        let window = windows.nth(number);
        let side = |name: &str| {
            let (_, value) = window?.args.iter().find(|(arg, _)| *arg == name)?;
            match value.kind {
                ExprKind::Const(Const::Float(side)) => Some(side as f32),
                _ => None,
            }
        };
        Extent {
            width: side("width").unwrap_or(Extent::DESK.width),
            height: side("height").or(Extent::DESK.height),
        }
    }
}

/// Whether a program is only made for terminals, or for the command line, which shows its views in one.
pub fn is_only_in_cells(program: &Program) -> bool {
    program.app.as_ref().is_some_and(|app| {
        let mut targets = app.targets.iter();
        let is_for_terminals = targets.all(|target| target.as_str() == "terminal");
        app.is_command || !app.targets.is_empty() && is_for_terminals
    })
}

/// One program for several subjects, of which every thread can make a [`Play`] for itself.
pub(crate) struct Ready {
    program: Program,
    subjects: Vec<(Subject, Option<String>)>,
    sources: SourceMap,
    left_out: Vec<String>,
    open_services: Vec<(String, Vec<String>)>,
    assets: Vec<Asset>,
    places: HashMap<String, PathBuf>,
    folders: HashMap<FileId, PathBuf>,
}

impl Ready {
    /// Makes it. An app has to be the only subject.
    ///
    /// # Errors
    /// As for [`Play::new`] with one of them.
    pub fn new(workspace: &Workspace, subjects: Vec<Subject>) -> Result<Self, Refusal> {
        let (play, components) = Play::of(workspace, &subjects, &Surroundings::default(), false)?;
        Ok(Self {
            subjects: subjects.into_iter().zip(components).collect(),
            program: Rc::unwrap_or_clone(play.program),
            sources: Rc::unwrap_or_clone(play.sources),
            left_out: play.left_out,
            open_services: play.open_services,
            assets: play.assets,
            places: Rc::unwrap_or_clone(play.places),
            folders: Rc::unwrap_or_clone(play.folders),
        })
    }

    /// What it was made for.
    pub fn subjects(&self) -> impl ExactSizeIterator<Item = &Subject> {
        self.subjects.iter().map(|(subject, _)| subject)
    }

    /// For this thread, with the first subject. It copies the program, so once is enough: [`show`](Self::show) gives the others.
    pub fn play(&self) -> Play {
        let (subject, component) = self.subjects[0].clone();
        let mut play = Play {
            program: Rc::new(self.program.clone()),
            setup: Setup {
                component,
                ..Setup::default()
            },
            subject,
            around: Surroundings::default(),
            is_quick: false,
            counts: false,
            traces: false,
            pixel_limit: None,
            before_act: None,
            passes: false,
            sources: Rc::new(self.sources.clone()),
            left_out: self.left_out.clone(),
            assets: self.assets.clone(),
            places: Rc::new(self.places.clone()),
            folders: Rc::new(self.folders.clone()),
            open_services: self.open_services.clone(),
        };
        play.surround();
        play
    }

    /// Another subject and other surroundings, for a copy that [`play`](Self::play) has given. Theme and services stay.
    pub fn show(&self, play: &Play, at: usize, around: &Surroundings) -> Play {
        let mut play = play.clone();
        let (subject, component) = &self.subjects[at];
        play.subject = subject.clone();
        play.setup.component.clone_from(component);
        play.among(around)
    }
}

const fn is_test(subject: &Subject) -> bool {
    matches!(subject, Subject::Test { .. })
}

/// The file of a subject, or that it is gone.
fn file_of(workspace: &Workspace, subject: &Subject) -> Result<FileId, Refusal> {
    if let Some(file) = subject.file(workspace) {
        return Ok(file);
    }
    if workspace.diagnostics().any(Diagnostic::is_error) {
        return Err(Refusal::Errors(View::default()));
    }
    Err(Failure::usage(match subject {
        Subject::App(_) => format!("{} has no `app`", workspace.name()),
        Subject::Component { file, name } | Subject::Test { file, name, .. } => format!(
            "`{name}` is gone: {} has no file `{file}`",
            workspace.name()
        ),
    })
    .into())
}

/// The path of the component that is shown.
fn component_of(program: &Program, subject: &Subject, file: FileId) -> Option<String> {
    let Subject::Component { name, .. } = subject else {
        return None;
    };
    let mut comps = program.comps.iter();
    let comp = comps.find(|c| c.span.file == file && c.name == name.as_str())?;
    Some(comp.path.to_string())
}

/// Copies what some subjects need out of a program.
fn take(
    program: &Program,
    subjects: &[(&Subject, FileId)],
    around: &Surroundings,
) -> Result<Program, Failure> {
    let mut program = program.clone();
    use_theme(&mut program, around);
    let mut options = MonoOptions {
        // So that nothing is there that only other places can show.
        target: around.terminal.then(|| Symbol::new("terminal")),
        tests: subjects.iter().any(|(subject, _)| is_test(subject)),
        // The state of the program before may lack what is new.
        defaults: true,
        advice: true,
        ..MonoOptions::app()
    };
    let mut routes = Vec::new();
    let mut tests = HashSet::new();
    for (subject, file) in subjects {
        match subject {
            Subject::App(None) => {}
            Subject::App(Some(address)) => go_to(&mut program, address),
            Subject::Component { name, .. } => {
                let mut comps = program.comps.iter();
                let is_it =
                    |c: &&mosaic_ir::Component| c.span.file == *file && c.name == name.as_str();
                let Some(comp) = comps.find(is_it) else {
                    return Err(Failure::usage(format!("`{name}` is gone")));
                };
                options.roots.push(comp.path);
            }
            Subject::Test { name, .. } => {
                let mut all = program.tests.iter();
                if !all.any(|test| test.span.file == *file && test.name == name.as_str()) {
                    return Err(Failure::usage(format!("the test `{name}` is gone")));
                }
                tests.insert((*file, name.as_str()));
            }
        }
    }
    if options.tests {
        program
            .tests
            .retain(|test| tests.contains(&(test.span.file, &*test.name)));
    }
    let shows_app = |(subject, _): &(&Subject, FileId)| matches!(subject, Subject::App(_));
    if !subjects.iter().any(shows_app)
        && let Some(app) = &mut program.app
    {
        // Its theme and services count for the others too.
        app.windows.clear();
        routes = std::mem::take(&mut app.routes);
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
                false => there_are(names.len(), &names.join(", ")),
            };
            return Err(Failure::usage(format!(
                "nothing called `{by}` implements the service `{service}`"
            ))
            .hint(hint));
        };
        options.roots.push(found.path);
    }
    let _step = progress::begin(What::Optimizing);
    let whole = (!routes.is_empty()).then(|| program.clone());
    let mono = |program| {
        let program = mono_with(program, &options);
        program.map_err(|error| Failure::tool(error.message.clone()))
    };
    let mut program = mono(program)?;
    if let Some(mut whole) = whole
        && program.comps.iter().any(|comp| comp.name == "Router")
    {
        // Something in it shows the current route, which needs all of them.
        whole
            .app
            .iter_mut()
            .for_each(|app| app.routes = std::mem::take(&mut routes));
        program = mono(whole)?;
    }
    let options = OptOptions {
        keep_unused: true,
        sizes: Sizes::Running,
        ..OptOptions::default()
    };
    Ok(opt(program, &options))
}

/// The theme with a name.
fn theme_called(program: &Program, name: &str) -> Option<ThemeId> {
    let mut themes = program.themes.iter_enumerated();
    themes
        .find(|(_, theme)| theme.name == name)
        .map(|(id, _)| id)
}

/// The dark form of a theme that somebody wants to see. The checker makes only those that the program uses.
fn dark_form(program: &mut Program, name: &str) {
    let dark = format!("{name}Dark");
    let mut tokens = program.tokens.iter_enumerated();
    let look = tokens.find(|(_, token)| token.name.as_str() == "look.dark");
    let (Some((look, _)), Some(theme), None) = (
        look,
        theme_called(program, name),
        theme_called(program, &dark),
    ) else {
        return;
    };
    let mut form = program.themes[theme].clone();
    form.name = dark.as_str().into();
    form.values[look].kind = ExprKind::Const(Const::Bool(true));
    program.themes.push(form);
}

/// Makes the theme that somebody wants that of the app. A program without an app gets one for it: only with an app, its theme also
/// counts in its dark form when values are written into the program.
fn use_theme(program: &mut Program, around: &Surroundings) {
    if let Some(name) = &around.theme {
        dark_form(program, name);
    }
    // Light and dark, and the same in a terminal.
    let themes = match (&around.theme, &program.app) {
        (Some(name), _) => {
            let Some(theme) = theme_called(program, name) else {
                return;
            };
            let dark = theme_called(program, &format!("{name}Dark")).unwrap_or(theme);
            [theme, dark, theme, dark]
        }
        (None, Some(_)) => return in_terminal(program, around),
        (None, None) if program.themes.is_empty() => return,
        (None, None) => {
            let usual = program.usual;
            [usual.light, usual.dark, usual.terminal, usual.terminal_dark]
        }
    };
    let [theme, dark_theme, terminal_theme, terminal_dark_theme] = themes;
    let app = program.app.take().unwrap_or_else(|| App {
        name: Symbol::new(""),
        id: String::new(),
        title: String::new(),
        titles: Vec::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme,
        dark_theme,
        terminal_theme,
        terminal_dark_theme,
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: Some(0),
        fidelity: Default::default(),
        optimize: Default::default(),
        provides: Vec::new(),
        contexts: Vec::new(),
        windows: Vec::new(),
        routes: Vec::new(),
        files: Vec::new(),
        own_answer: None,
        site: None,
        schemes: Vec::new(),
        file_types: Vec::new(),
        once: None,
        reasons: Vec::new(),
        on_stop: None,
        is_command: false,
        span: Default::default(),
    });
    program.app = Some(App {
        theme,
        dark_theme,
        terminal_theme,
        terminal_dark_theme,
        ..app
    });
    in_terminal(program, around);
}

/// In a terminal, the themes for terminals are the usual ones.
fn in_terminal(program: &mut Program, around: &Surroundings) {
    if around.terminal
        && let Some(app) = &mut program.app
    {
        (app.theme, app.dark_theme) = (app.terminal_theme, app.terminal_dark_theme);
    }
}

/// Lets the program begin at an address: that is what the history of `router` starts with.
fn go_to(program: &mut Program, address: &str) {
    let router = program.library_service("router");
    let Some(comp) = router.and_then(|(_, service)| service.default) else {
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

/// `shown` is what the subject needs of the program. The library has services that hardly any program uses.
fn open_services(program: &Program, shown: &Program) -> Vec<(String, Vec<String>)> {
    let used = shown.comps.iter().flat_map(|comp| &comp.consumes);
    let used: HashSet<_> = used.map(|id| shown.services[*id].name).collect();
    let open = program
        .services
        .iter_enumerated()
        .filter(|(_, service)| service.default.is_none() && used.contains(&service.name));
    let named = open.map(|(id, service)| {
        let all = program.comps.iter();
        let all = all.filter(|c| c.implements.as_ref().is_some_and(|i| i.service == id));
        let mut all: Vec<_> = all.collect();
        // The first one is taken where nobody chooses, and nothing gives it values: `TestSocket` can be made, and `Socket` needs an address.
        all.sort_by_key(|c| c.props.iter().any(|prop| prop.default.is_none()));
        (
            service.name.to_string(),
            all.iter().map(|c| c.name.to_string()).collect(),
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
            let Some(path) = project.path_from(file, other) else {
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
