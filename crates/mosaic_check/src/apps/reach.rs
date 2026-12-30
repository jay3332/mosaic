//! What an app reaches on a target that isn't there: functions of libraries, and platform views.
//!
//! All calls are followed from the windows and routes of the app. Code that only runs when `system.platform()` is another
//! target is left out, so a program can have something else for each.

use mosaic_base::{Ask, Diagnostic, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BinaryOp, BlockId, Code, CompId, CompKind, Const, Expr, ExprKind, ExternId, FuncBody, FuncId,
    Pattern, Program, ServiceId, TyId, UnaryOp, View,
};

use crate::checker::Checker;
use crate::externs::Lang;
use crate::hash::Set;
use crate::text::list_of_names;

/// Something that a target doesn't have or asks people about, and the first place that leads to it.
pub(super) struct Missing {
    pub what: What,
    pub at: Span,
}

pub(super) enum What {
    /// A function of a library whose language doesn't run there.
    Extern(FuncId, Lang),
    /// A platform view without an `impl`.
    Platform(CompId),
    /// A service that people are asked about.
    Asks(&'static Ask),
}

impl Checker<'_> {
    /// Reports what the app can't have on the targets that it names.
    pub fn what_targets_have(&mut self) {
        let Some(ast) = self.apps.ast else {
            return;
        };
        let has_views =
            (self.program.comps.iter()).any(|comp| matches!(comp.kind, CompKind::Platform(_)));
        if self.program.externs.is_empty() && !has_views {
            return;
        }
        let mut reported: Set<Symbol> = Set::default();
        for target in &ast.targets {
            if !super::targets::is_target(target.name) || !reported.insert(target.name) {
                continue;
            }
            for missing in Reach::of(&self.program, target.name) {
                if let Some(diagnostic) = self.not_there(target.name, target.span, &missing) {
                    self.report(diagnostic);
                }
            }
        }
    }

    fn not_there(&self, target: Symbol, span: Span, missing: &Missing) -> Option<Diagnostic> {
        Some(match missing.what {
            What::Extern(func, lang) => calls_elsewhere(&self.program, target, span, func, lang)
                .label(missing.at, "called here"),
            What::Platform(comp) => {
                let of = &self.program.comps[comp];
                Diagnostic::warning(
                    "platform.target",
                    span,
                    format!("`{}` is an empty box on `{target}`, for which it has no `impl`", of.name),
                )
                .label(missing.at, "shown here")
                .note(format!(
                    "add an `impl {target}` to it, or show something else when `system.platform()` is `\"{target}\"`"
                ))
            }
            // Only a build needs the reason: see [`super::reasons`].
            What::Asks(_) => return None,
        })
    }
}

/// That the app calls a function in a language that a target doesn't have.
fn calls_elsewhere(
    program: &Program,
    target: Symbol,
    span: Span,
    func: FuncId,
    lang: Lang,
) -> Diagnostic {
    let message = format!(
        "the app calls `{}`, which is written in {} and can't run on `{target}`",
        program.funcs[func].name,
        lang.name()
    );
    Diagnostic::error("extern.target", span, message).note(format!(
        "{} runs on {}; call something else when `system.platform()` is `\"{target}\"`",
        lang.name(),
        list_of_names(lang.targets().iter()),
    ))
}

/// What an app that is built for a target calls there and can't. For a target that it names, the checker has said it.
pub fn missing_calls(program: &Program, target: &str) -> Vec<Diagnostic> {
    if program.externs.is_empty() {
        return Vec::new();
    }
    let target = Symbol::new(target);
    let missing = Reach::of(program, target).into_iter();
    let found = missing.filter_map(|missing| match missing.what {
        What::Extern(func, lang) => Some(
            calls_elsewhere(program, target, missing.at, func, lang).note(format!(
                "an app is built for everything until it has `targets`, so name them if it isn't for `{target}`"
            )),
        ),
        _ => None,
    });
    found.collect()
}

/// Follows everything that can run on one target.
pub(super) struct Reach<'p> {
    program: &'p Program,
    target: Symbol,
    seen: Set<Item>,
    /// What still has to be looked at, with the place that led there.
    open: Vec<(Item, Span)>,
    /// The component whose code is looked at.
    comp: Option<CompId>,
    /// The place that is looked at.
    at: Span,
    found: Vec<Missing>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Item {
    Func(FuncId),
    Comp(CompId),
    Block(CompId, BlockId),
    Service(ServiceId),
}

impl<'p> Reach<'p> {
    pub fn of(program: &'p Program, target: Symbol) -> Vec<Missing> {
        let Some(app) = &program.app else {
            return Vec::new();
        };
        let mut reach = Self {
            program,
            target,
            seen: Set::default(),
            open: Vec::new(),
            comp: None,
            at: app.span,
            found: Vec::new(),
        };
        for (_, provided) in &app.provides {
            reach.at = app.span;
            reach.provided(provided);
        }
        for (_, value) in &app.contexts {
            reach.code(value);
        }
        for window in &app.windows {
            reach.visit(Item::Comp(window.comp), app.span);
            for (_, value) in &window.args {
                reach.expr(value);
            }
        }
        for route in &app.routes {
            reach.visit(Item::Comp(route.comp), app.span);
        }
        if let Some(func) = app.on_stop {
            reach.visit(Item::Func(func), app.span);
        }
        while let Some((item, at)) = reach.open.pop() {
            reach.at = at;
            reach.look(item);
        }
        let order = |missing: &Missing| (missing.at.file, missing.at.start);
        reach.found.sort_by_key(order);
        reach.found
    }

    fn visit(&mut self, item: Item, at: Span) {
        if self.seen.insert(item) {
            self.open.push((item, at));
        }
    }

    fn look(&mut self, item: Item) {
        let program = self.program;
        match item {
            Item::Func(id) => {
                let func = &program.funcs[id];
                self.comp = func.owner.map(|(comp, _)| comp);
                match &func.body {
                    FuncBody::Expr(body) => self.expr(body),
                    FuncBody::Extern(library, _) => self.foreign(id, *library),
                    FuncBody::Kernel(kernel) => {
                        let kernel = &program.kernels[*kernel];
                        let versions = kernel.impls.iter().map(|(_, version)| *version);
                        for version in versions.chain([kernel.reference]) {
                            self.visit(Item::Func(version), self.at);
                        }
                    }
                    FuncBody::Intrinsic(_) | FuncBody::None => {}
                }
                for service in &func.needs {
                    self.visit(Item::Service(*service), self.at);
                }
            }
            Item::Service(id) => {
                let service = &program.services[id];
                let ask = Ask::of_service(service.name.as_str());
                if let Some(ask) = ask.filter(|_| service.is_library) {
                    self.found.push(Missing {
                        what: What::Asks(ask),
                        at: self.at,
                    });
                }
                if let Some(comp) = program.services[id].default {
                    self.visit(Item::Comp(comp), self.at);
                }
            }
            Item::Comp(id) => self.whole(id),
            Item::Block(comp, id) => {
                self.comp = Some(comp);
                let of = &program.comps[comp];
                for cell in of.cells.iter().filter(|cell| cell.block == Some(id)) {
                    self.cell_decl(cell);
                }
                for view in &of.blocks[id].views {
                    self.view(id, view);
                }
            }
        }
    }

    /// Members of a component, and what it always shows.
    fn whole(&mut self, id: CompId) {
        let of = &self.program.comps[id];
        if let CompKind::Platform(impls) = &of.kind {
            let is_there = impls.iter().any(|(target, _)| *target == self.target);
            if !is_there && !super::targets::has_no_views(self.target) {
                self.found.push(Missing {
                    what: What::Platform(id),
                    at: self.at,
                });
            }
        }
        self.comp = Some(id);
        // What the component doesn't use itself is reached by nobody, except for what a service has for others.
        for cell in of.cells.iter().filter(|cell| cell.block.is_none()) {
            self.cell_decl(cell);
        }
        for default in of.props.iter().filter_map(|prop| prop.default.as_ref()) {
            self.code(default);
        }
        for watch in &of.watches {
            self.code(&watch.value);
            self.visit(Item::Func(watch.func), self.at);
        }
        for func in &of.mounts {
            self.visit(Item::Func(*func), self.at);
        }
        for (_, code) in &of.page {
            self.code(code);
        }
        match &of.kind {
            CompKind::View | CompKind::Service | CompKind::Platform(_) => {}
            CompKind::Gesture { phases, .. } => {
                for handler in phases.iter().flatten() {
                    self.visit(Item::Func(handler.func), self.at);
                }
            }
            CompKind::Layout(func) | CompKind::Draw(func) => {
                self.visit(Item::Func(*func), self.at);
            }
        }
        if let Some(pixel) = &of.pixel {
            self.visit(Item::Func(pixel.func), self.at);
        }
        if let Some(implements) = &of.implements {
            for func in &implements.methods {
                self.visit(Item::Func(*func), self.program.funcs[*func].span);
            }
        }
        if of.blocks.is_empty() {
            return;
        }
        self.visit(Item::Block(id, BlockId(0)), self.at);
    }

    fn foreign(&mut self, func: FuncId, library: ExternId) {
        let lang = self.program.externs[library].lang;
        let Some(lang) = Lang::from_word(lang) else {
            return;
        };
        if !lang.targets().contains(&self.target.as_str()) {
            self.found.push(Missing {
                what: What::Extern(func, lang),
                at: self.at,
            });
        }
    }

    // What is known about the target

    /// Whether an expression is a call of `system.platform()`.
    fn is_platform(&self, e: &Expr) -> bool {
        let ExprKind::CallService(service, method, _) = &e.kind else {
            return false;
        };
        let of = &self.program.services[*service];
        let default = of
            .default
            .and_then(|comp| self.program.comps[comp].implements.as_ref());
        default.is_some_and(|implements| {
            let func = &self.program.funcs[implements.methods[*method as usize]];
            matches!(&func.body, FuncBody::Intrinsic(name) if *name == "system.platform")
        })
    }

    /// The value of a condition that compares the target with a string.
    fn known(&self, e: &Expr) -> Option<bool> {
        match &e.kind {
            ExprKind::Const(Const::Bool(value)) => Some(*value),
            ExprKind::Unary(UnaryOp::Not, inner) => self.known(inner).map(|value| !value),
            ExprKind::And(a, b) => match (self.known(a), self.known(b)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            ExprKind::Or(a, b) => match (self.known(a), self.known(b)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => {
                let (text, of) = match (&a.kind, &b.kind) {
                    (ExprKind::Const(Const::Str(text)), _) => (text, b),
                    (_, ExprKind::Const(Const::Str(text))) => (text, a),
                    _ => return None,
                };
                self.is_platform(of)
                    .then(|| (*text == self.target) == (*op == BinaryOp::Eq))
            }
            ExprKind::Is(value, pattern) if self.is_platform(value) => self.fits(pattern),
            _ => None,
        }
    }

    /// Whether the name of the target fits a pattern.
    fn fits(&self, pattern: &Pattern) -> Option<bool> {
        match pattern {
            Pattern::Any | Pattern::Bind(_) => Some(true),
            Pattern::Const(Const::Str(text)) => Some(*text == self.target),
            Pattern::Or(all) => {
                let all: Option<Vec<bool>> = all.iter().map(|one| self.fits(one)).collect();
                Some(all?.contains(&true))
            }
            _ => None,
        }
    }

    /// Which arms of a `match` can be the right one.
    fn arms<'m>(
        &self,
        is_platform: bool,
        arms: impl Iterator<Item = (&'m Pattern, bool)>,
    ) -> Vec<bool> {
        let mut is_over = false;
        arms.map(|(pattern, has_guard)| {
            let fits = if is_platform {
                self.fits(pattern)
            } else {
                None
            };
            let can = !is_over && fits != Some(false);
            is_over |= fits == Some(true) && !has_guard;
            can
        })
        .collect()
    }
}

impl Visitor for Reach<'_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.visit(Item::Func(*id), self.at);
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        self.visit(Item::Comp(*id), self.at);
    }

    fn block_id(&mut self, id: &BlockId) {
        if let Some(comp) = self.comp {
            self.visit(Item::Block(comp, *id), self.at);
        }
    }

    fn service_id(&mut self, id: &ServiceId) {
        self.visit(Item::Service(*id), self.at);
    }

    fn code(&mut self, code: &Code) {
        self.expr(&code.expr);
    }

    fn expr(&mut self, e: &Expr) {
        let before = self.at;
        if e.span.start < e.span.end {
            self.at = e.span;
        }
        match &e.kind {
            ExprKind::If(cond, then, or_else) => {
                self.expr(cond);
                let known = self.known(cond);
                if known != Some(false) {
                    self.expr(then);
                }
                if let Some(or_else) = or_else.as_ref().filter(|_| known != Some(true)) {
                    self.expr(or_else);
                }
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.expr(a);
                // The left side can already decide.
                if self.known(a) != Some(matches!(e.kind, ExprKind::Or(..))) {
                    self.expr(b);
                }
            }
            ExprKind::Match(value, arms) => {
                self.expr(value);
                let patterns = arms.iter().map(|arm| (&arm.pattern, arm.guard.is_some()));
                let can = self.arms(self.is_platform(value), patterns);
                for (arm, _) in arms.iter().zip(can).filter(|(_, can)| *can) {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                }
            }
            ExprKind::CallTrait { of, method, .. } => {
                let program = self.program;
                for implementation in program.impls.iter().filter(|one| one.of == *of) {
                    if let Some(func) = implementation.methods.get(*method as usize) {
                        self.visit(Item::Func(*func), self.at);
                    }
                }
                read::walk_expr(self, e);
            }
            _ => read::walk_expr(self, e),
        }
        self.at = before;
    }

    fn view(&mut self, block: BlockId, view: &View) {
        match view {
            View::Node(node) => self.at = node.span,
            View::Comp(usage) => self.at = usage.span,
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                self.code(cond);
                let known = self.known(&cond.expr);
                if known != Some(false) {
                    self.block_id(then);
                }
                if let Some(or_else) = or_else.as_ref().filter(|_| known != Some(true)) {
                    self.block_id(or_else);
                }
                return;
            }
            View::Match { value, arms, .. } => {
                self.code(value);
                let patterns = arms.iter().map(|arm| (&arm.pattern, arm.guard.is_some()));
                let can = self.arms(self.is_platform(&value.expr), patterns);
                for (arm, _) in arms.iter().zip(can).filter(|(_, can)| *can) {
                    if let Some(guard) = &arm.guard {
                        self.code(guard);
                    }
                    self.block_id(&arm.body);
                }
                return;
            }
            _ => {}
        }
        read::walk_view(self, block, view);
    }
}
