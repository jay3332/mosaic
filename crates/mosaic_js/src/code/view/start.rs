//! How a program starts: what the page listens to, themes and services that are there from the start, and the page itself, by section 1 of the runtime's
//! README.

use mosaic_base::{Span, Symbol};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{CellKind, CompId, Component, Expr, ExprKind, FuncBody, FuncId, Program, TyId};

use super::events::Listener;
use super::plan::{Wanted, outermost};
use crate::Entry;
use crate::code::locale::own_language;
use crate::code::{Gen, Want};
use crate::js::tree::Prop;
use crate::js::{self, Stmt};
use crate::runtime::Part as Of;

/// The first page of a program.
#[derive(Clone, Debug)]
pub struct Page {
    /// The HTML.
    pub html: String,
    /// The style sheet.
    pub css: String,
}

impl<'p> Gen<'p> {
    /// What the plan has to know about the rest of the program.
    pub(super) fn wanted(&mut self) -> Wanted {
        let mut asks = Asks {
            program: self.program,
            has_text: false,
            claims: false,
            mirrors: false,
            sets_dark: false,
        };
        walk::walk_program(&mut asks, self.program);
        // The page runs in the direction of its language.
        let mut languages = self.program.languages.iter();
        asks.mirrors |= languages.any(|language| is_right_to_left(language.as_str()));
        if asks.mirrors && self.program.languages.len() > 1 {
            self.uses(Of::DIRECTION);
        }
        let mut elements = Vec::new();
        if asks.has_text {
            elements.push("p");
        }
        Wanted {
            themes: self.view_facts().given.clone(),
            sets_dark: asks.sets_dark,
            can_claim: asks.claims,
            can_mirror: asks.mirrors,
            has_text: asks.has_text,
            elements,
        }
    }

    /// Generates a program that starts at its `app`.
    pub fn app(&mut self) {
        let Some(comp) = outermost(self.program, &Entry::App).first().copied() else {
            self.missing("a program without an app");
            return;
        };
        let maker = self.component_maker(comp);
        self.finish();
        let top = self.of_runtime("top");
        let mut start = Vec::new();
        let home = self.options.base_path.trim_end_matches('/').to_owned();
        if !home.is_empty() && (self.runtime.parts.has(Of::LINK) || self.has_places()) {
            let path = self.of_runtime("site").member("_path");
            start.push(Stmt::expr(js::Expr::assign(path, js::Expr::str(&home))));
        }
        // Services of the app are there for all of its windows.
        let program = self.program;
        let provides = program.app.iter().flat_map(|app| &app.provides);
        let mut makes = Vec::new();
        for (id, value) in provides {
            let outer = self.body.owner.replace(top.clone());
            let (stmts, make) = self.apart(|g| g.provided_service(value));
            self.body.owner = outer;
            start.extend(stmts);
            makes.push(Prop::Named(self.service_name(*id), make));
        }
        if !makes.is_empty() {
            self.uses(Of::SCOPE);
            let args = vec![top, js::Expr::Object(makes)];
            start.push(Stmt::expr(self.call("serve", args, Span::default())));
        }
        start.extend(self.start_themes());
        self.finish();
        start.extend(self.listeners());
        let make = self.first_window(comp, maker);
        let body = js::Expr::global("document").member("body");
        start.push(Stmt::expr(self.call(
            "run",
            vec![make, body],
            Span::default(),
        )));
        self.script.start.extend(start);
        self.finish();
    }

    /// What makes the component of a window from the owner of everything: its maker, unless it has properties.
    fn first_window(&mut self, comp: CompId, maker: js::Var) -> js::Expr {
        let program = self.program;
        let of = &program.comps[comp];
        if of.props.is_empty() {
            return maker.into();
        }
        let window = (program.app.iter())
            .flat_map(|app| &app.windows)
            .find(|window| window.comp == comp);
        let args: Vec<_> = window
            .map_or(&[][..], |window| &window.args)
            .iter()
            .collect();
        let mut body = Vec::new();
        let mut given = std::collections::HashMap::new();
        for (name, value) in args {
            let (stmts, value) = self.outside(|g| g.apart(|g| g.value(value, Want::Keep)));
            body.extend(stmts);
            given.insert(*name, value);
        }
        let up = self.var("up");
        let mut values = vec![up.into()];
        values.extend(self.props_outside(of, &mut body, |prop| given.remove(&of.cells[prop].name)));
        while matches!(values.last(), Some(js::Expr::Null | js::Expr::Undefined)) {
            values.pop();
        }
        let made = js::Expr::call(maker.into(), values, of.span);
        body.push(Stmt::new(js::tree::StmtKind::Return(Some(made))));
        js::Func::arrow(vec![up], body).into()
    }

    /// `startThemes(Day, Night)`, if code reads values of the theme.
    pub(in crate::code) fn start_themes(&mut self) -> Option<Stmt> {
        if !self.runtime.parts.has(Of::THEME) {
            return None;
        }
        let usual = super::facts::usual_themes(self.program);
        let light = usual.first()?.0;
        let dark = usual.last()?.0;
        let args = vec![self.theme(light), self.theme(dark)];
        Some(Stmt::expr(self.call("startThemes", args, Span::default())))
    }

    /// What the page listens to.
    pub(in crate::code) fn listeners(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        let found: Vec<Listener> = self.views.listeners.iter().copied().collect();
        for listener in &found {
            for (event, function) in listener.table() {
                let function = self.of_runtime(function);
                let args = vec![js::Expr::str(event), function];
                out.push(Stmt::expr(self.call("on", args, Span::default())));
            }
        }
        let document = || js::Expr::global("document");
        if found.contains(&Listener::Click) && !found.contains(&Listener::Key) {
            let args = vec![js::Expr::str("keydown"), self.of_runtime("onRepeat")];
            out.push(Stmt::expr(self.call("on", args, Span::default())));
        }
        if found.contains(&Listener::Outside) {
            for (event, function) in [("pointerdown", "onPointed"), ("click", "onClickOutside")] {
                let function = self.of_runtime(function);
                let args = vec![js::Expr::str(event), function, js::Expr::Bool(true)];
                let listen = js::Expr::method(document(), "addEventListener", args);
                out.push(Stmt::expr(listen));
            }
        }
        if found.contains(&Listener::Layers) {
            let args = vec![js::Expr::str("resize"), self.of_runtime("placeLayers")];
            let listen = js::Expr::global("addEventListener");
            out.push(Stmt::expr(js::Expr::call(listen, args, Span::default())));
        }
        out
    }

    /// The page, when everything has been generated.
    pub fn page(&mut self) -> Page {
        let plan = self.plan();
        let app = self.program.app.as_ref();
        let title = app.map_or("", |app| match &*app.title {
            "" => app.name.as_str(),
            title => title,
        });
        let base = &*self.options.base_path;
        let language = own_language(self.program);
        let direction = match is_right_to_left(language) {
            true => " dir=rtl",
            false => "",
        };
        let mut html = format!(
            "<!doctype html><html lang={language}{direction}><meta charset=utf-8><meta name=viewport content=\"width=device-width\">",
        );
        // Pages for places are deeper than the files.
        if self.has_places() {
            html.push_str("<base");
            super::html::attribute(&mut html, "href", base);
            html.push('>');
        }
        html.push_str("<title>");
        html.push_str(&super::html::escaped(title, false));
        html.push_str("</title>");
        if let Some(icon) = app.and_then(|app| app.icon.as_ref()) {
            html.push_str("<link rel=icon");
            super::html::attribute(&mut html, "href", &crate::output::asset_address(icon));
            html.push('>');
        }
        html.push_str("<link rel=stylesheet href=app.css><script type=module");
        html.push_str(match self.options.entry {
            // Whoever runs the tests chooses one: `program.runTest(program.tests[0][1], program.tests[0][2])`.
            Entry::Tests => ">import * as program from './app.js'; globalThis.program = program",
            _ => " src=app.js>",
        });
        html.push_str("</script>\n<body class=");
        html.push_str(crate::css::WINDOW_CLASS);
        html.push('>');
        Page {
            html,
            css: plan.sheet.clone(),
        }
    }
}

/// Whether the lines of a language begin on the right.
fn is_right_to_left(language: &str) -> bool {
    mosaic_locale::Locale::new("", language).is_right_to_left()
}

/// Looks for what changes the style sheet of the whole program.
struct Asks<'p> {
    program: &'p Program,
    has_text: bool,
    claims: bool,
    mirrors: bool,
    sets_dark: bool,
}

impl Visitor for Asks<'_> {
    fn expr(&mut self, e: &Expr) {
        self.has_text |= matches!(
            e.kind,
            ExprKind::Convert(mosaic_ir::Conversion::TextView, _)
        );
        walk::walk_expr(self, e);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if let FuncBody::Intrinsic(name) = &self.program.funcs[*id].body {
            self.claims |= mosaic_ir::intrinsics::normalized(name.as_str()) == "claim";
        }
    }
    fn component(&mut self, comp: &Component) {
        let mut cells = comp.cells.iter();
        self.mirrors |= cells
            .any(|cell| matches!(&cell.kind, CellKind::Environment(name) if name == "direction"));
        walk::walk_component(self, comp);
    }
    /// What a test sets.
    fn context_id(&mut self, id: &mosaic_ir::ContextId) {
        let name = self.program.contexts[*id].name;
        self.mirrors |= name == Symbol::new("direction");
        self.sets_dark |= name == Symbol::new("dark");
    }
}
