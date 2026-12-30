//! A program for one target: `system.platform()` is a constant, the app has the themes for this target only, and what only runs elsewhere
//! is left out.
//!
//! This happens before anything is copied, so that functions and components that only other targets need aren't part of the
//! program at all.

use mosaic_base::Symbol;

use crate::visit::read::Visitor;
use crate::visit::write::{self, VisitorMut};
use crate::{
    App, BinaryOp, BlockId, CompId, Component, Const, Expr, ExprKind, FuncBody, Pattern, Program,
    ServiceId, TyId, TypeTable, UnaryOp, View,
};

/// Leaves the themes that the app has on the target, puts the name of the target in the place of `system.platform()`, and takes only the
/// branches that it leads to.
///
/// The name stays unknown if the program makes an implementation of `system` of its own, which can say something else. One that only its
/// tests make counts if these are kept.
pub(super) fn settle(program: &mut Program, target: Symbol, with_tests: bool) {
    if let Some(app) = &mut program.app {
        settle_themes(app, target);
        // Browsers make everything larger by themselves, a terminal has one size, and macOS and chips have no such setting.
        app.follows_text_size &=
            !matches!(target.as_str(), "web" | "terminal" | "macos" | "device");
        if target != "web" {
            // Elsewhere nobody asks for them from outside.
            app.files.clear();
        } else if let Some(func) = app.own_answer.filter(|_| !with_tests)
            && let FuncBody::Expr(body) = &mut program.funcs[func].body
        {
            // The server has them. Tests have no server.
            body.kind = ExprKind::None;
        }
    }
    let Some((service, method)) = platform(program) else {
        return;
    };
    if makes_another(program, service, with_tests) {
        return;
    }
    let mut settle = Settle {
        service,
        method,
        target,
        dropped: Vec::new(),
    };
    for func in program.funcs.iter_mut() {
        settle.func(func);
    }
    for comp in program.comps.iter_mut() {
        settle.component(comp);
    }
    for global in program.globals.iter_mut() {
        settle.code(&mut global.value);
    }
    for context in program.contexts.iter_mut() {
        settle.code(&mut context.default);
    }
    for (_, value) in program.app.iter_mut().flat_map(|app| &mut app.contexts) {
        settle.code(value);
    }
}

/// Only a terminal shows the themes for terminals, and it shows none of the others by itself.
fn settle_themes(app: &mut App, target: Symbol) {
    if target == "terminal" {
        (app.theme, app.dark_theme) = (app.terminal_theme, app.terminal_dark_theme);
    } else {
        (app.terminal_theme, app.terminal_dark_theme) = (app.theme, app.dark_theme);
    }
}

/// Whether some code makes an implementation of a service that isn't the usual one.
fn makes_another(program: &Program, service: ServiceId, with_tests: bool) -> bool {
    struct Made<'p> {
        program: &'p Program,
        service: ServiceId,
        found: bool,
    }
    impl Visitor for Made<'_> {
        fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
            let implements = self.program.comps[*id].implements.as_ref();
            self.found |= implements.is_some_and(|of| of.service == self.service)
                && self.program.services[self.service].default != Some(*id);
        }
    }
    let mut made = Made {
        program,
        service,
        found: false,
    };
    let provided = program.app.iter().flat_map(|app| &app.provides);
    provided.for_each(|(_, provided)| made.provided(provided));
    for (id, func) in program.funcs.iter_enumerated() {
        let is_test = || program.tests.iter().any(|test| test.func == id);
        // Only the body: a function of an implementation names the one that it belongs to.
        if let FuncBody::Expr(body) = &func.body
            && (with_tests || !is_test())
        {
            made.expr(body);
        }
    }
    program.comps.iter().for_each(|comp| made.component(comp));
    let globals = program.globals.iter().map(|global| &global.value);
    let of_app = program.app.iter().flat_map(|app| &app.contexts);
    let contexts = program.contexts.iter().map(|context| &context.default);
    let contexts = contexts.chain(of_app.map(|(_, value)| value));
    globals.chain(contexts).for_each(|code| made.code(code));
    if with_tests {
        let services = program.tests.iter().flat_map(|test| &test.services);
        services.for_each(|(_, code)| made.code(code));
    }
    made.found
}

/// The service with `platform()`, and the number of that function.
fn platform(program: &Program) -> Option<(ServiceId, u32)> {
    program.services.iter_enumerated().find_map(|(id, service)| {
        let implements = program.comps[service.default?].implements.as_ref()?;
        let is_platform = |func: &crate::FuncId| {
            matches!(&program.funcs[*func].body, FuncBody::Intrinsic(name) if *name == "system.platform")
        };
        let method = implements.methods.iter().position(is_platform)?;
        Some((id, method as u32))
    })
}

struct Settle {
    service: ServiceId,
    method: u32,
    target: Symbol,
    /// Blocks of the component that are never shown.
    dropped: Vec<BlockId>,
}

impl VisitorMut for Settle {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        self.simplify(e);
    }

    fn component(&mut self, comp: &mut Component) {
        self.dropped.clear();
        write::walk_component(self, comp);
        if self.dropped.is_empty() {
            return;
        }
        let blocks = comp.blocks.indices();
        let never: Vec<BlockId> = blocks
            .filter(|block| {
                let mut around = Some(*block);
                while let Some(id) = around {
                    if self.dropped.contains(&id) {
                        return true;
                    }
                    around = comp.blocks[id].parent;
                }
                false
            })
            .collect();
        for block in never {
            comp.blocks[block].views.clear();
        }
    }

    fn view(&mut self, block: BlockId, view: &mut View) {
        write::walk_view(self, block, view);
        match view {
            View::If {
                cond,
                then,
                or_else,
                ..
            } => match truth(&cond.expr) {
                Some(true) => self.dropped.extend(*or_else),
                Some(false) => self.dropped.push(*then),
                None => {}
            },
            View::Match { value, arms, .. } => {
                let Some(text) = text(&value.expr) else {
                    return;
                };
                let mut is_over = false;
                for arm in arms {
                    let fits = fits(&arm.pattern, text);
                    if is_over || fits == Some(false) {
                        self.dropped.push(arm.body);
                    }
                    is_over |= fits == Some(true) && arm.guard.is_none();
                }
            }
            _ => {}
        }
    }
}

impl Settle {
    fn simplify(&self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let boolean = |value| Expr::new(ExprKind::Const(Const::Bool(value)), TypeTable::BOOL, span);
        let new = match &mut e.kind {
            ExprKind::CallService(service, method, _)
                if *service == self.service && *method == self.method =>
            {
                Expr::new(ExprKind::Const(Const::Str(self.target)), ty, span)
            }
            ExprKind::Unary(UnaryOp::Not, a) => match truth(a) {
                Some(value) => boolean(!value),
                None => return,
            },
            ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => {
                match (text(a), text(b)) {
                    (Some(a), Some(b)) => boolean((a == b) == (*op == BinaryOp::Eq)),
                    _ => return,
                }
            }
            ExprKind::Is(value, pattern) => match text(value).map(|text| fits(pattern, text)) {
                Some(Some(value)) => boolean(value),
                _ => return,
            },
            // What stands on the right is only evaluated if the left side doesn't decide.
            ExprKind::And(a, b) => match (truth(a), truth(b)) {
                (Some(false), _) => boolean(false),
                (Some(true), _) => take(b),
                (_, Some(true)) => take(a),
                _ => return,
            },
            ExprKind::Or(a, b) => match (truth(a), truth(b)) {
                (Some(true), _) => boolean(true),
                (Some(false), _) => take(b),
                (_, Some(false)) => take(a),
                _ => return,
            },
            ExprKind::If(cond, then, or_else) => match (truth(cond), or_else) {
                (Some(true), _) => take(then),
                (Some(false), Some(or_else)) => take(or_else),
                (Some(false), None) => nothing(span),
                (None, _) => return,
            },
            ExprKind::Match(value, arms) => {
                let Some(text) = text(value) else {
                    return;
                };
                arms.retain(|arm| fits(&arm.pattern, text) != Some(false));
                match arms.first_mut() {
                    Some(arm) if arm.guard.is_none() && is_plain(&arm.pattern) => {
                        take(&mut arm.body)
                    }
                    _ => return,
                }
            }
            _ => return,
        };
        *e = new;
    }
}

fn nothing(span: mosaic_base::Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Void), TypeTable::VOID, span)
}

fn take(e: &mut Expr) -> Expr {
    let span = e.span;
    std::mem::replace(e, nothing(span))
}

fn truth(e: &Expr) -> Option<bool> {
    match &e.kind {
        ExprKind::Const(Const::Bool(value)) => Some(*value),
        _ => None,
    }
}

fn text(e: &Expr) -> Option<Symbol> {
    match &e.kind {
        ExprKind::Const(Const::Str(text)) => Some(*text),
        _ => None,
    }
}

/// Whether a text fits a pattern. `None` if the pattern also gives it a name, which something may read.
fn fits(pattern: &Pattern, text: Symbol) -> Option<bool> {
    match pattern {
        Pattern::Any => Some(true),
        Pattern::Const(Const::Str(wanted)) => Some(*wanted == text),
        Pattern::Or(all) => {
            let all: Option<Vec<bool>> = all.iter().map(|one| fits(one, text)).collect();
            Some(all?.contains(&true))
        }
        _ => None,
    }
}

/// Whether a pattern that fits is one without names.
fn is_plain(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Any | Pattern::Const(_) => true,
        Pattern::Or(all) => all.iter().all(is_plain),
        _ => false,
    }
}
