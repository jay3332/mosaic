//! Why a program wants what the system asks people about: `location_reason = "To show the weather where you are."`

use mosaic_base::{Ask, Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::Program;
use mosaic_syntax::ast::{self, ItemKind};

use super::reach::{Reach, What};
use crate::project::Project;

/// What is wrong with a program that is built for a system which asks people about these services, where the `app` doesn't say why it wants them.
/// Before this, [`start`](super::start) has given the program an `app` if it had none.
///
/// ```
/// let text = "component Home { Text(\"Hi\") }\napp Weather {\n  window Main { Home() }\n}\n";
/// let project = mosaic_check::Project::single("weather.mos", text);
/// let checked = mosaic_check::check(&project);
/// let location = mosaic_base::Ask::of_service("location").expect("it is one of them");
/// let found = mosaic_check::reasons(&project, &checked.program, "ios", &[location]);
/// assert_eq!(found[0].message, "`Weather` uses `location`, and doesn't say why");
/// ```
pub fn reasons(
    project: &Project,
    program: &Program,
    target: &str,
    used: &[&'static Ask],
) -> Vec<Diagnostic> {
    let Some(app) = &program.app else {
        return Vec::new();
    };
    let has = |ask: &Ask| app.reasons.iter().any(|reason| reason.ask == ask);
    let mut missing = used.iter().copied().filter(|ask| !has(ask)).peekable();
    if missing.peek().is_none() {
        return Vec::new();
    }
    let reached = Reach::of(program, Symbol::new(target));
    let written = written(project, app.span);
    let found = missing.map(|ask| {
        let message = format!("`{}` uses `{}`, and doesn't say why", app.name, ask.service);
        let mut found = Diagnostic::error("app.reason", app.span, message);
        let at = reached
            .iter()
            .find(|one| matches!(one.what, What::Asks(what) if what == ask));
        if let Some(at) = at.filter(|at| at.at != app.span) {
            found = found.label(at.at, "used here");
        }
        found = found.note(match target {
            "ios" => "iOS shows the reason when it asks the person",
            "macos" => "macOS shows the reason when it asks the person",
            _ => "Android asks the person, and the app shows the reason before it asks again",
        });
        let line = format!("{} = \"\"", ask.setting);
        let how = format!(
            "add `{line}`, and say in it what the person gets from it, such as {:?}",
            ask.example
        );
        match written {
            Some(ast) => found.fix(
                FixStatus::Likely,
                how,
                after_settings(project, ast),
                format!("\n  {line}"),
            ),
            None => found.note(format!(
                "write an `app` that says it: `app Main {{ {} = {:?}; window Main {{ {}() }} }}`",
                ask.setting, ask.example, app.name
            )),
        }
    });
    found.collect()
}

/// For a reason that says nothing.
pub(super) fn empty(ask: &Ask, span: Span) -> Diagnostic {
    let message = format!("the reason for `{}` is empty", ask.service);
    Diagnostic::error("app.reason", span, message).note(format!(
        "people read it when the system asks them, so say what they get from it, such as {:?}",
        ask.example
    ))
}

/// The `app` with its name at a place.
fn written(project: &Project, name: Span) -> Option<&ast::App> {
    let mut items = project.parsed(name.file).module.items.iter();
    items.find_map(|item| match &item.kind {
        ItemKind::App(ast) if ast.name.span == name => Some(ast),
        _ => None,
    })
}

/// Where another setting can be written: after the others, or else at the beginning.
fn after_settings(project: &Project, ast: &ast::App) -> Span {
    let end = match ast.settings.last() {
        Some((_, value)) => value.span.end,
        None => {
            let text = &project.sources().file(ast.name.span.file).text;
            let rest = &text[ast.name.span.end as usize..];
            ast.name.span.end + rest.find('{').map_or(0, |at| at as u32 + 1)
        }
    };
    Span::new(ast.name.span.file, end, end)
}
