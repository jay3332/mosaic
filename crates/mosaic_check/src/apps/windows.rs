//! `window Main(title: "…", width: 960px) { … }`

use mosaic_base::{Diagnostic, Symbol};
use mosaic_ir::{CompId, Const, Expr, ExprKind, TypeTable, Window};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident};

use super::constants::{Constant, Goal};
use super::later::value_name;
use super::{Once, or_similar};
use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::language::Titled;
use crate::members::Env;

/// The arguments of a window.
const ARGUMENTS: [&str; 5] = ["title", "width", "height", "min_width", "min_height"];

/// How large a window is if nothing says so.
const USUAL_SIZE: [(&str, f64); 2] = [("width", 1280.0), ("height", 800.0)];

impl<'a> Checker<'a> {
    pub(super) fn windows(&mut self, module: ModuleId, app: &'a ast::App) -> Vec<Window> {
        let mut once = Once::default();
        let mut found = Vec::with_capacity(app.windows.len());
        for window in &app.windows {
            if let Some(twice) = once.add(window.name.name, window.name.span, "app.window") {
                self.report(twice);
            }
            let unknown = self.arguments_of_window(module, found.len(), &window.args);
            let marks = self.diagnostics.len();
            let comp = self.window_content(app.name.name, window.name, module, &window.body);
            // `window Note(id: string) { Note(id: id) }`: that a window has no parameters has been said.
            let content = self.diagnostics.split_off(marks);
            let about_parameters = |d: &Diagnostic| {
                d.code == "name.unknown" && unknown.iter().any(|name| *name == self.text(d.span))
            };
            let content = content.into_iter().filter(|d| !about_parameters(d));
            let content: Vec<Diagnostic> = content.collect();
            self.diagnostics.extend(content);
            found.push(Window {
                name: window.name.name,
                comp,
                args: Vec::new(),
                titles: Vec::new(),
            });
        }
        let comps: Vec<CompId> = found.iter().map(|window| window.comp).collect();
        self.names_of_windows(app);
        self.fill_covers(module, app, &comps);
        self.unopened_windows(app);
        found
    }

    /// Reports windows that are the same as values.
    fn names_of_windows(&mut self, app: &ast::App) {
        for (at, window) in app.windows.iter().enumerate() {
            let name = value_name(window.name.name);
            let mut before = app.windows[..at].iter();
            // The same name was reported already.
            let same =
                before.find(|w| value_name(w.name.name) == name && w.name.name != window.name.name);
            if let Some(same) = same {
                self.report(
                    Diagnostic::error(
                        "app.window",
                        window.name.span,
                        format!("`window.open(.{name})` could mean this window and another one"),
                    )
                    .label(same.name.span, "the other one is here"),
                );
            }
        }
    }

    /// Checks the arguments of a window, and gives the names of those that it doesn't have.
    fn arguments_of_window(
        &mut self,
        module: ModuleId,
        at: usize,
        args: &'a [ast::Arg],
    ) -> Vec<Symbol> {
        let mut once = Once::default();
        let mut unknown = Vec::new();
        for arg in args {
            let given = match &arg.kind {
                ArgKind::Value {
                    name: Some(name),
                    mode: ArgMode::Plain,
                    value,
                } => Some((*name, value)),
                _ => None,
            };
            let Some((name, value)) = given else {
                self.report(
                    Diagnostic::error(
                        "app.window",
                        arg.span,
                        "a window only takes arguments with a name, such as `width: 960px`",
                    )
                    .note(arguments()),
                );
                continue;
            };
            if !ARGUMENTS.contains(&name.name.as_str()) {
                let diagnostic = Diagnostic::error(
                    "app.window",
                    name.span,
                    format!("a window has no argument `{}`", name.name),
                );
                self.report(or_similar(diagnostic, name, ARGUMENTS).note(arguments()));
                unknown.push(name.name);
                let marks = self.diagnostics.len();
                self.window_value(module, at, name, value, TypeTable::ERROR);
                let value = self.diagnostics.split_off(marks);
                let is_type = |d: &Diagnostic| d.code == "name.not_a_value";
                self.diagnostics
                    .extend(value.into_iter().filter(|d| !is_type(d)));
                continue;
            }
            if let Some(twice) = once.add(name.name, name.span, "app.window") {
                self.report(twice);
                continue;
            }
            let ty = match name.name.as_str() {
                "title" => TypeTable::STR,
                _ => TypeTable::PX,
            };
            self.window_value(module, at, name, value, ty);
        }
        unknown
    }

    fn window_value(
        &mut self,
        module: ModuleId,
        at: usize,
        name: Ident,
        value: &'a ast::Expr,
        ty: mosaic_ir::TyId,
    ) {
        let (code, effects, _) = self.constant_code(value, Some(ty), Env::module(module), None);
        if ty != TypeTable::ERROR && !crate::body::has_errors(&code.expr) {
            if name.name == "title" {
                self.notes.title(&code, Titled::Window(at));
            }
            self.apps.constants.push(Constant {
                effects,
                what: "a window",
                code: "app.window",
                goal: Goal::Window(at, name.name, code),
            });
        }
    }

    /// Gives a window an argument that was evaluated.
    pub(super) fn window_argument(&mut self, at: usize, name: Symbol, value: Expr) {
        let app = self.program.app.as_mut();
        if let Some(window) = app.and_then(|app| app.windows.get_mut(at)) {
            window.args.push((name, value));
        }
    }

    /// Reports windows that could never have their size.
    pub(super) fn sizes_of_windows(&mut self) {
        let mut wrong = Vec::new();
        for window in self.program.app.iter().flat_map(|app| &app.windows) {
            let given = |name: &str| {
                let found = window.args.iter().find(|(n, _)| *n == name);
                found.and_then(|(_, value)| match &value.kind {
                    ExprKind::Const(Const::Float(size)) => Some((*size, value.span)),
                    _ => None,
                })
            };
            for (side, usual) in USUAL_SIZE {
                let least = format!("min_{side}");
                let size = given(side);
                let Some((minimum, span)) = given(&least) else {
                    continue;
                };
                let at_first = size.map_or(usual, |s| s.0);
                if minimum <= at_first {
                    continue;
                }
                let diagnostic = Diagnostic::error(
                    "app.window",
                    span,
                    format!("`{least}` is more than `{side}`, which is {at_first}px"),
                );
                wrong.push(match size {
                    Some((_, size)) => diagnostic.label(size, "the size at first is here"),
                    None => diagnostic,
                });
            }
        }
        wrong.into_iter().for_each(|d| self.report(d));
    }
}

fn arguments() -> String {
    format!(
        "a window has {}",
        crate::text::list_of_names(ARGUMENTS.iter())
    )
}
