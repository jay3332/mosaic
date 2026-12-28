//! What runs when a program has no `app`.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{App, CompId, CompKind, Component, Fidelity, Optimize, Program, ThemeId, Window};

use super::app::usual_id;
use crate::checker::Checked;
use crate::project::Project;

/// Gives a program without an `app` one with a window for its only component: the one called `App`, or otherwise the only
/// one that is exported. Whoever runs or builds a program calls this first. A program with an `app` stays as it is.
///
/// ```
/// let project = mosaic_check::Project::single("hello.mos", "export component Hello { Text(\"Hi\") }\n");
/// let mut checked = mosaic_check::check(&project);
/// mosaic_check::start(&project, &mut checked).expect("there is one component");
/// assert_eq!(checked.program.app.expect("it has an app now").windows.len(), 1);
/// ```
///
/// # Errors
/// With `app.missing` when there is no such component, or it can't be shown without values.
pub fn start(project: &Project, checked: &mut Checked) -> Result<(), Box<Diagnostic>> {
    let program = &mut checked.program;
    if program.app.is_some() {
        return Ok(());
    }
    let comp = only_component(project, program)?;
    let shown = &program.comps[comp];
    let theme = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes.find(|(_, t)| t.name == name).map(|(id, _)| id)
    };
    let base = theme("Base").unwrap_or(ThemeId(0));
    let package = &project.packages[project.root().unwrap_or(crate::project::STD_PACKAGE)];
    program.app = Some(App {
        name: shown.name,
        id: usual_id(&package.name),
        title: shown.name.to_string(),
        titles: Vec::new(),
        version: package.version.clone(),
        icon: None,
        targets: Vec::new(),
        theme: base,
        dark_theme: theme("BaseDark").unwrap_or(base),
        terminal_theme: theme("TerminalTheme").unwrap_or(base),
        terminal_dark_theme: theme("TerminalThemeDark").unwrap_or(base),
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: vec![Window {
            name: shown.name,
            comp,
            args: Vec::new(),
            titles: Vec::new(),
        }],
        routes: Vec::new(),
        files: Vec::new(),
        own_answer: None,
        site: None,
        on_stop: None,
        is_command: false,
        provides: Vec::new(),
        contexts: Vec::new(),
        span: shown.span,
    });
    Ok(())
}

fn only_component(project: &Project, program: &Program) -> Result<CompId, Box<Diagnostic>> {
    let root = project.root();
    let is_own = |comp: &Component| {
        let file = &project.files[crate::project::FileIx(comp.span.file.0)];
        Some(file.package) == root && matches!(comp.kind, CompKind::View)
    };
    let own = || {
        let all = program.comps.iter_enumerated();
        all.filter(|(_, comp)| is_own(comp))
    };
    let called: Vec<(CompId, &Component)> = own().filter(|(_, c)| c.name == "App").collect();
    let found = match called[..] {
        [_] => called,
        _ => own().filter(|(_, c)| c.exported).collect(),
    };
    let [(id, comp)] = found[..] else {
        return Err(Box::new(not_one(project, &found)));
    };
    let needed = comp.props.iter().find(|prop| prop.default.is_none());
    if let Some(prop) = needed {
        let cell = &comp.cells[prop.cell];
        let message = format!(
            "`{}` would be shown, and nothing gives its property `{}` a value",
            comp.name, cell.name
        );
        return Err(Box::new(
            Diagnostic::error("app.missing", comp.span, message)
                .label(cell.span, "it has no default")
                .note(how(comp.name)),
        ));
    }
    Ok(id)
}

fn not_one(project: &Project, found: &[(CompId, &Component)]) -> Diagnostic {
    let files = project.files().filter(|file| !project.is_std(*file));
    let start = files
        .min()
        .map_or_else(Span::default, |file| Span::new(file, 0, 0));
    match found {
        [(_, first), (_, second), ..] => Diagnostic::error(
            "app.missing",
            second.span,
            "the package has no `app`, and several components that are exported",
        )
        .label(first.span, "another one is here")
        .note(how(first.name)),
        _ => Diagnostic::error(
            "app.missing",
            start,
            "the package has no `app`, and no component that could be shown instead",
        )
        .note(how(Symbol::new("Home"))),
    }
}

fn how(name: Symbol) -> String {
    format!("an `app` says what is shown: `app Main {{ window Main {{ {name}() }} }}`")
}
