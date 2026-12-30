//! The windows of an app that aren't there at the start: `.settings` where an `AppWindow` is expected, and what shows them where a
//! program has only one window.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{BlockId, Code, CompId, CompUse, Const, Expr, ExprKind, Ty, TyId, TypeTable, View};
use mosaic_package::snake_case;
use mosaic_syntax::ast::{self, ArgKind, Ident, ItemKind};

use crate::checker::Checker;
use crate::comps::Sort;
use crate::decl::ModuleId;
use crate::text::{list_of_names, similar};

/// The component of the library that shows a window inside of the first one, and its module.
const COVER: (&str, &str) = ("ui.overlays", "WindowCover");

/// The name of a window as a value: `.note_list` for `window NoteList`.
pub(super) fn value_name(window: Symbol) -> String {
    snake_case(window.as_str())
}

impl<'a> Checker<'a> {
    /// The `app` of the package that is built, with its module. The first one, if a mistake has made several.
    fn app_of_root(&self) -> Option<(ModuleId, &'a ast::App)> {
        let root = self.project.root();
        let mut others = self.others.iter();
        others.find_map(|other| match &other.item.kind {
            ItemKind::App(app)
                if root.is_none_or(|root| self.modules[other.module].package == root) =>
            {
                Some((other.module, app))
            }
            _ => None,
        })
    }

    /// Whether a type is `AppWindow`.
    pub fn is_app_window(&self, ty: TyId) -> bool {
        let window = self.lang.structs.get(&Symbol::new("AppWindow"));
        matches!(self.kind(ty), Ty::Struct(id, _) if Some(id) == window)
    }

    /// `.settings`, the window of the app with this name. `from` is the module that names it.
    pub fn app_window(&mut self, name: Ident, ty: TyId, from: ModuleId) -> Option<Expr> {
        let app = self.app_of_root();
        let (module, app) = match app {
            Some((module, app)) if self.modules[module].package == self.modules[from].package => {
                (module, app)
            }
            _ => {
                self.report(
                    Diagnostic::error(
                        "window.unknown",
                        name.span,
                        "this package has no `app`, so it has no windows to open",
                    )
                    .note("let whoever uses it say what opens, with an `event` or a `Command`"),
                );
                return None;
            }
        };
        let names: Vec<String> = app
            .windows
            .iter()
            .map(|w| value_name(w.name.name))
            .collect();
        let text = name.name.as_str();
        if let Some(at) = names.iter().position(|n| n == text) {
            self.apps.opened.insert(at);
            let at = Expr::new(
                ExprKind::Const(Const::Int(at as i128)),
                TypeTable::INT,
                name.span,
            );
            return Some(Expr::new(ExprKind::Struct(vec![at]), ty, name.span));
        }
        let mut diagnostic = Diagnostic::error(
            "window.unknown",
            name.span,
            format!("the app `{}` has no window `.{text}`", app.name.name),
        );
        let better = similar(text, names.iter().map(String::as_str));
        if let Some(better) = better {
            let title = format!("use `.{better}`");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, name.span, better);
        } else if !names.is_empty() {
            let names = names.iter().map(|n| format!(".{n}"));
            diagnostic = diagnostic.note(format!("it has {}", list_of_names(names)));
        }
        let is_near = self.modules[module].file == name.span.file;
        self.report(match is_near {
            true => diagnostic,
            false => diagnostic.label(app.name.span, "the app is here"),
        });
        None
    }

    /// The component that shows the other windows of the app where there is only one. It is empty until the windows are checked, and `None`
    /// for an app that has no others.
    pub fn covers(&mut self) -> Option<CompId> {
        if let Some(known) = self.apps.covers {
            return known;
        }
        let made = self.app_of_root().and_then(|(module, app)| {
            let is_command = app.settings.iter().any(|(name, _)| name.name == "run");
            (app.windows.len() > 1 && !is_command).then(|| {
                let name = Ident {
                    name: Symbol::new("covers"),
                    span: app.name.span,
                };
                self.part_of_app(app.name.name, name, module, Sort::Made)
            })
        });
        self.apps.covers = Some(made);
        made
    }

    /// Fills [`Self::covers`], and puts it beside the content of the first window.
    pub(super) fn fill_covers(&mut self, module: ModuleId, app: &'a ast::App, comps: &[CompId]) {
        let Some(covers) = self.covers() else {
            return;
        };
        let cover = self.comps.iter_enumerated().find(|(_, comp)| {
            comp.name == COVER.1
                && self.project.module_path(self.modules[comp.module].file) == COVER.0
        });
        let Some((cover, _)) = cover else {
            return;
        };
        self.uses_comp(cover);
        let mut views = Vec::new();
        for (at, window) in app.windows.iter().enumerate().skip(1) {
            let span = window.name.span;
            let Some(comp) = comps.get(at).copied() else {
                continue;
            };
            let title = self.title_in_cover(module, app, window, covers);
            let content = plain_use(comp, Vec::new(), span);
            let content = Expr::new(ExprKind::MakeView(Box::new(content)), TypeTable::VIEW, span);
            let number = Expr::new(
                ExprKind::Const(Const::Int(at as i128)),
                TypeTable::INT,
                span,
            );
            let mut given = vec![("at", Code::constant(number)), ("title", title)];
            given.push(("children", Code::constant(content)));
            let of = &self.program.comps[cover];
            let props = of.props.iter().filter_map(|prop| {
                let name = of.cells[prop.cell].name;
                let value = given.iter().find(|(n, _)| name == *n)?;
                Some((prop.cell, value.1.clone()))
            });
            views.push(View::Comp(Box::new(plain_use(
                cover,
                props.collect(),
                span,
            ))));
        }
        self.program.comps[covers].blocks[BlockId(0)].views = views;
        let first = comps[0];
        if !self.comps[first].is_broken {
            let beside = View::Comp(Box::new(plain_use(covers, Vec::new(), app.name.span)));
            self.program.comps[first].blocks[BlockId(0)]
                .views
                .push(beside);
        }
    }

    /// The title of a window, or that of the app. Mistakes in it have been reported for the window.
    fn title_in_cover(
        &mut self,
        module: ModuleId,
        app: &'a ast::App,
        window: &'a ast::Window,
        covers: CompId,
    ) -> Code {
        let own = window.args.iter().find_map(|arg| match &arg.kind {
            ArgKind::Value {
                name: Some(name),
                value,
                ..
            } if name.name == "title" => Some(value),
            _ => None,
        });
        let of_app = || {
            let mut settings = app.settings.iter();
            let title = settings.find(|(name, _)| name.name == "title");
            title.map(|(_, value)| value)
        };
        if let Some(value) = own.or_else(of_app) {
            let marks = self.diagnostics.len();
            let title = self.code_in_cover(covers, module, value);
            self.diagnostics.truncate(marks);
            return title;
        }
        let name = Const::Str(app.name.name.as_str().into());
        Code::constant(Expr::new(
            ExprKind::Const(name),
            TypeTable::STR,
            app.name.span,
        ))
    }

    /// Says which windows nobody opens. Everything has been checked by now.
    pub(super) fn unopened_windows(&mut self, app: &'a ast::App) {
        let is_wrong = self.diagnostics.iter().any(Diagnostic::is_error);
        if is_wrong || self.is_for_show() || self.look.files.is_some() {
            return;
        }
        for (at, window) in app.windows.iter().enumerate().skip(1) {
            if self.apps.opened.contains(&at) {
                continue;
            }
            let name = value_name(window.name.name);
            self.report(
                Diagnostic::warning(
                    "window.unopened",
                    window.name.span,
                    format!("nothing opens the window `{}`", window.name.name),
                )
                .note(format!(
                    "only the first window is there at the start; `window.open(.{name})` opens this one, in a command or in the `mount` of a component"
                )),
            );
        }
    }
}

/// A component with values for its properties, and nothing else.
pub(crate) fn plain_use(
    comp: CompId,
    props: Vec<(mosaic_ir::CellId, Code)>,
    span: Span,
) -> CompUse {
    CompUse {
        comp,
        type_args: Vec::new(),
        props,
        handlers: Vec::new(),
        outer: Vec::new(),
        outer_rules: Vec::new(),
        outer_handlers: Vec::new(),
        outer_gestures: Vec::new(),
        span,
    }
}
