//! Constants in an app or exploration: settings, sizes of windows, arguments of routes, and lists of values to try.

use mosaic_base::{Ask, Diagnostic, FixStatus, Symbol};
use mosaic_ir::opt::evaluate::Outcome;
use mosaic_ir::{Code, Const, Expr, ExprKind, Fidelity, Optimize, Reason};

use crate::assets::{Wanted, Written, shipped};
use crate::checker::Checker;
use crate::effects::Effect;

/// Something that must be constant.
#[derive(Clone)]
pub(super) struct Constant {
    pub effects: Vec<Effect>,
    /// What it is, for messages: `a setting`.
    pub what: &'static str,
    /// The code of the diagnostic if it isn't.
    pub code: &'static str,
    pub goal: Goal,
}

/// Where the value of a [`Constant`] goes.
#[derive(Clone)]
pub(super) enum Goal {
    Nowhere,
    Setting(Symbol, Code),
    /// The window by its number, and the argument.
    Window(usize, Symbol, Code),
}

impl Checker<'_> {
    /// Evaluates what must be constant, and puts it into the app.
    pub fn finish_apps(&mut self) {
        let constants = std::mem::take(&mut self.apps.constants);
        let mut todo = Vec::with_capacity(constants.len());
        for constant in constants {
            let reported = self.diagnostics.len();
            self.constant_effects(&constant.effects, constant.what);
            for diagnostic in &mut self.diagnostics[reported..] {
                diagnostic.code = constant.code;
            }
            let is_right = self.diagnostics.len() == reported;
            if is_right && !matches!(constant.goal, Goal::Nowhere) {
                todo.push((constant.goal, constant.code));
            }
        }
        if todo.is_empty() {
            return;
        }
        let mut found = Vec::with_capacity(todo.len());
        let mut evaluator = self.evaluator();
        for (goal, code) in todo {
            let (Goal::Setting(_, value) | Goal::Window(_, _, value)) = &goal else {
                continue;
            };
            let (outcome, result) = evaluator.code(value);
            found.push((goal, code, outcome, result));
        }
        drop(evaluator);
        self.close_files();
        // A mistake elsewhere can be the reason why something has no value.
        let is_wrong = self.diagnostics.iter().any(Diagnostic::is_error);
        for (goal, code, outcome, result) in found {
            let (Goal::Setting(name, value) | Goal::Window(_, name, value)) = &goal else {
                continue;
            };
            let (name, span) = (*name, value.expr.span);
            match (outcome, result) {
                (Outcome::Stops(places, why), _) => {
                    self.report(self.stops(name, span, &places, &why));
                }
                (Outcome::Done, Some(result)) => match goal {
                    Goal::Setting(name, written) => {
                        self.set(name, &result, &written.expr);
                        self.tell_reason(name, written);
                    }
                    Goal::Window(at, name, _) => self.window_argument(at, name, result),
                    Goal::Nowhere => {}
                },
                _ if is_wrong => {}
                _ => self.report(
                    Diagnostic::error(
                        code,
                        span,
                        format!("the value of `{name}` can't be worked out while compiling"),
                    )
                    .note("write the value itself, or a `const`"),
                ),
            }
        }
        self.sizes_of_windows();
    }

    /// The library shows a reason itself where the system doesn't. It has a context for it with the name of the setting.
    fn tell_reason(&mut self, name: Symbol, written: Code) {
        if Ask::of_setting(name.as_str()).is_none() {
            return;
        }
        let mut contexts = self.contexts.iter_enumerated();
        let told = contexts.find(|(id, place)| {
            self.program.contexts[*id].name == name && self.modules[place.module].is_std
        });
        let told = told.map(|(id, _)| id);
        if let (Some(id), Some(app)) = (told, &mut self.program.app) {
            app.contexts.push((id, written));
        }
    }

    /// Puts the value of a setting into the app. `written` is what stands there.
    fn set(&mut self, name: Symbol, value: &Expr, written: &Expr) {
        let span = written.span;
        match name.as_str() {
            "schemes" => return self.set_schemes(value, written),
            "file_types" => return self.set_file_types(value, written),
            _ => {}
        }
        let case = match &value.kind {
            ExprKind::Variant(number, _) => *number,
            _ => 0,
        };
        let text = match &value.kind {
            ExprKind::Const(Const::Str(text)) => text.to_string(),
            _ => String::new(),
        };
        if let Some(ask) = Ask::of_setting(name.as_str()) {
            if text.trim().is_empty() {
                self.report(super::reasons::empty(ask, span));
            } else if let Some(app) = &mut self.program.app {
                app.reasons.push(Reason {
                    ask,
                    text,
                    others: Vec::new(),
                });
            }
            return;
        }
        let wrong = match name.as_str() {
            "id" => wrong_id(&text),
            "icon" => {
                let root = self.project.root();
                let package = root.unwrap_or(crate::project::STD_PACKAGE);
                let place = Written {
                    project: self.project,
                    package,
                    path: &text,
                    literal: span,
                    wanted: Wanted::Icon,
                    seen_from: None,
                };
                self.seen.extend(place.see());
                if let Some(mut wrong) = place.problem() {
                    wrong.code = "app.setting";
                    self.report(wrong);
                    return;
                }
                // Pages and packages of apps take it from there, whether a view shows it or not.
                shipped(self.project, package, &text, &mut self.assets);
                None
            }
            _ => None,
        };
        if let Some(why) = wrong {
            let mut diagnostic = Diagnostic::error("app.setting", span, why).note(
                "it is the name of the app for devices and stores, such as `com.example.notes`",
            );
            if let Some(better) = possible_id(&text) {
                let title = format!("use `{better}`");
                diagnostic = diagnostic.fix(FixStatus::Likely, title, span, format!("{better:?}"));
            }
            self.report(diagnostic);
        }
        let Some(app) = &mut self.program.app else {
            return;
        };
        match name.as_str() {
            "id" => app.id = text,
            "title" => app.title = text,
            "version" => app.version = text,
            "icon" => app.icon = Some(text),
            "once" => {
                app.once = match &value.kind {
                    ExprKind::Const(Const::Bool(once)) => Some(*once),
                    _ => None,
                };
            }
            "fidelity" => {
                app.fidelity =
                    [Fidelity::Native, Fidelity::Balanced, Fidelity::Exact][case.min(2) as usize];
            }
            "optimize" => {
                app.optimize = [
                    Optimize::Balanced,
                    Optimize::Speed,
                    Optimize::Size,
                    Optimize::Memory,
                ][case.min(3) as usize];
            }
            _ => {}
        }
    }
}

/// The `id` that was most likely meant by a wrong one.
fn possible_id(id: &str) -> Option<String> {
    let part = |part: &str| -> String {
        let signs = part.trim().chars().map(|c| match c {
            '_' | ' ' => '-',
            c => c,
        });
        signs
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect()
    };
    let parts: Vec<String> = id.split('.').map(part).filter(|p| !p.is_empty()).collect();
    let better = parts.join(".");
    wrong_id(&better).is_none().then_some(better)
}

/// What is wrong with an `id`: parts of letters, digits and `-`, joined by dots.
fn wrong_id(id: &str) -> Option<String> {
    if id.is_empty() {
        return Some("the `id` is empty".to_owned());
    }
    if id.split('.').any(str::is_empty) {
        return Some(format!("{id:?} has an empty part next to a dot"));
    }
    let is_right = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    let wrong = id.chars().find(|c| !is_right(*c))?;
    Some(format!(
        "an `id` has letters, digits and `-`, joined by dots, and no {wrong:?}"
    ))
}
