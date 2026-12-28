//! Statements about a component: the code in a `spec`, chapter 16 of the specification.
//!
//! In a `spec`, `self` is a view. It and the views in it have facts, such as `v.left`, and a component has the states that it
//! can be in, and the turns between them.

mod budget;
mod facts;
mod states;

use std::sync::Arc;

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, Const, Expr, ExprKind, FuncId, LocalId, Spec, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self, Ident, SpecClauseKind};

use super::infer::{Callee, Defaults, Given};
use super::members::Target;
use super::{Body, Direct, Ret, VarKind};
use crate::checker::Checker;
use crate::comps::specs::{ANY, Takes};
use crate::comps::{CodeRole, Sort};
use crate::decl::{ModuleId, ParamSig, Sig};
use crate::text::similar;

/// Which part of a `spec` code is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stating {
    Given,
    Assert,
    Budget,
    /// A function with a parameter for a component or a view.
    Function,
}

/// What has facts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Subject {
    /// `self`, and a `c: Component`.
    Component,
    View,
    State(CompId),
    /// One turn, from a state to the next.
    Turn(CompId),
}

/// Facts of views that are numbers of pixels.
const SIZES: [&str; 8] = [
    "left",
    "right",
    "top",
    "bottom",
    "width",
    "height",
    "natural_width",
    "natural_height",
];
/// Facts of views that are lists of views.
const LISTS: [&str; 5] = ["children", "descendants", "texts", "images", "controls"];
const OTHERS: [&str; 8] = [
    "index",
    "parent",
    "role",
    "label",
    "overflow",
    "visible",
    "contrast",
    "reachable_by_keyboard",
];
/// Facts of views that need something else.
const RELATIONS: [&str; 3] = ["overlaps", "inside", "handles"];
/// What only a component has.
const ALL_TIMES: [&str; 2] = ["states", "transitions"];
/// What a budget can limit.
const MEASURES: [&str; 2] = ["update_time", "memory"];
/// The devices that a budget can name.
const PROFILES: [&str; 1] = ["mid_android"];

/// Whether `self.name` is a fact that only specs can use.
pub(crate) fn is_fact(name: Symbol) -> bool {
    let name = name.as_str();
    let mut all = [
        &SIZES[..],
        &LISTS,
        &OTHERS,
        &RELATIONS,
        &ALL_TIMES,
        &MEASURES,
    ]
    .into_iter();
    all.any(|names| names.contains(&name))
}

impl<'a> Checker<'a> {
    /// Checks and lowers a `spec`.
    pub fn spec(&mut self, comp: CompId, module: ModuleId, of: &'a ast::Spec, quiet: bool) {
        let before = self.before();
        let mut spec = Spec {
            givens: Vec::new(),
            asserts: Vec::new(),
            budgets: Vec::new(),
            span: of.span,
        };
        for clause in &of.clauses {
            match &clause.kind {
                SpecClauseKind::Given(e) => {
                    let code = self.statement(comp, module, Stating::Given, quiet, |b| b.states(e));
                    spec.givens.push(code);
                }
                SpecClauseKind::Assert(e) => {
                    let code =
                        self.statement(comp, module, Stating::Assert, quiet, |b| b.states(e));
                    spec.asserts.push(code);
                }
                SpecClauseKind::Budget(e, on) => {
                    let code =
                        self.statement(comp, module, Stating::Budget, quiet, |b| b.budget(e));
                    let on = match on {
                        None => None,
                        Some(on) => match self.profile(on) {
                            Some(on) => Some(on),
                            None => continue,
                        },
                    };
                    if code.expr.ty != TypeTable::ERROR {
                        spec.budgets.push((code, on));
                    }
                }
            }
        }
        self.program.comps[comp].specs.push(spec);
        if quiet {
            self.take_back(before, of.span);
        }
    }

    /// What a function is in specs, if it is made for them.
    pub(super) fn stating_of(&self, id: FuncId) -> Option<Stating> {
        let is_for_specs = self.takes_views.contains_key(&id);
        is_for_specs.then_some(Stating::Function)
    }

    fn statement(
        &mut self,
        comp: CompId,
        module: ModuleId,
        stating: Stating,
        quiet: bool,
        f: impl FnOnce(&mut Body<'_, 'a>) -> Expr,
    ) -> Code {
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::Spec);
        body.stating = Some(stating);
        body.quiet = quiet;
        body.enter(Ret::Nothing, false);
        let expr = f(&mut body);
        body.leave_code(expr, CodeRole::Spec)
    }

    /// The cells of a component that say in which state it is.
    pub(super) fn state_cells(&self, comp: CompId) -> Vec<CellId> {
        let cells = self.program.comps[comp].cells.iter_enumerated();
        let states =
            cells.filter(|(_, c)| matches!(c.kind, CellKind::State(_) | CellKind::Async { .. }));
        states.map(|(id, _)| id).collect()
    }
}

impl<'a> Body<'_, 'a> {
    /// The condition after `given` or `assert`.
    fn states(&mut self, e: &'a ast::Expr) -> Expr {
        self.check(e, TypeTable::BOOL)
    }

    /// Whether the code can use facts about views.
    pub(super) fn knows_views(&self) -> bool {
        self.stating.is_some()
    }

    /// `self` without a member name, in a `spec`.
    pub(super) fn whole_component(&mut self, span: Span) -> Option<Expr> {
        self.comp()?;
        Some(match self.stating? {
            Stating::Given => {
                self.report(
                    Diagnostic::error(
                        "spec.given",
                        span,
                        "`given` can't ask about the finished component, only about its size",
                    )
                    .note("what comes from outside are properties, contexts, `self.width` and `self.height`"),
                );
                self.error(span)
            }
            Stating::Budget => {
                self.report(
                    Diagnostic::error("budget.form", span, "the component itself isn't a measure")
                        .note("the measures are `self.update_time` and `self.memory`"),
                );
                self.error(span)
            }
            Stating::Assert | Stating::Function => {
                Expr::new(ExprKind::SpecSelf, TypeTable::VIEW_REF, span)
            }
        })
    }

    /// `self.name`, if nothing in the component has the name: a fact, or a report that only specs have them.
    pub(super) fn fact_of_self(&mut self, object: Span, name: Ident) -> Option<Target<'a>> {
        if self.stating.is_some() {
            let whole = Expr::new(ExprKind::SpecSelf, TypeTable::VIEW_REF, object);
            return Some(self.fact_of(whole, name));
        }
        if !is_fact(name.name) || !self.has_facts() {
            return None;
        }
        self.report(
            Diagnostic::error(
                "spec.outside",
                object.to(name.span),
                format!("only a `spec` can ask for `self.{}`", name.name),
            )
            .note("the views are made from what the component knows, so it can't know them; it does know `self.width` and `self.height`"),
        );
        Some(Target::Error)
    }

    // Facts

    fn subject(&self, value: &Expr) -> Subject {
        match *self.c.kind(value.ty) {
            Ty::StateRef(comp) => Subject::State(comp),
            Ty::TransitionRef(comp) => Subject::Turn(comp),
            _ if self.is_component(value) => Subject::Component,
            _ => Subject::View,
        }
    }

    /// Whether a value is a whole component and not only a view: `self`, or a parameter with the type `Component`.
    fn is_component(&self, value: &Expr) -> bool {
        match value.kind {
            ExprKind::SpecSelf => true,
            ExprKind::Local(local) => self.is_component_param(local),
            _ => false,
        }
    }

    fn is_component_param(&self, local: LocalId) -> bool {
        let Some(frame) = self.frames.last() else {
            return false;
        };
        let captured = frame.captures.iter().find(|(_, l)| *l == local);
        let var = match captured {
            Some((var, _)) => Some(*var),
            None => frame.vars.get(local.0 as usize).copied().flatten(),
        };
        let Some(var) = var.map(|var| &self.vars[var]) else {
            return false;
        };
        let takes = self.func.and_then(|func| self.c.takes_views.get(&func));
        var.kind == VarKind::Param
            && var.frame == 0
            && takes.is_some_and(|t| t.get(var.local.0 as usize) == Some(&Takes::Component))
    }

    /// Whether the code is what a `given` says.
    pub(super) fn is_in_given(&self) -> bool {
        self.stating == Some(Stating::Given)
    }

    /// The component that states and turns belong to, as far as it is known here.
    fn asked_component(&self) -> CompId {
        match self.stating {
            Some(Stating::Function) | None => ANY,
            _ => self.comp().unwrap_or(ANY),
        }
    }

    /// A fact about a view, a component, a state or a turn.
    pub(super) fn fact_of(&mut self, value: Expr, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY || value.ty == TypeTable::ERROR {
            return Target::Error;
        }
        let subject = self.subject(&value);
        self.facts_here(name.span, subject);
        let span = value.span.to(name.span);
        if subject == Subject::Component
            && self.stating == Some(Stating::Given)
            && !matches!(name.name.as_str(), "width" | "height")
        {
            if is_fact(name.name) {
                self.not_given(name, span);
            } else {
                self.unknown_fact(subject, name);
            }
            return Target::Error;
        }
        if relations(subject).contains(&name.name.as_str()) {
            return Target::Relation(Box::new(value), name);
        }
        let is_measure = subject == Subject::Component && MEASURES.contains(&name.name.as_str());
        if is_measure {
            let text = self.c.text(span);
            self.report(
                Diagnostic::error(
                    "spec.fact",
                    span,
                    format!("`{text}` is measured, and nothing can be proved about it"),
                )
                .note(format!("`budget {text} <= …` limits it")),
            );
            return Target::Error;
        }
        let Some(ty) = self.fact_type(subject, name.name) else {
            self.unknown_fact(subject, name);
            return Target::Error;
        };
        if let Subject::State(comp) = subject
            && let Some(member) = self.c.comps[comp].members.get(&name.name)
        {
            self.c.index.refer(name.span, member.def);
        }
        let kind = ExprKind::SpecAttr(Box::new(value), name.name);
        Target::Value(Expr::new(kind, ty, span))
    }

    fn not_given(&mut self, name: Ident, span: Span) {
        let text = self.c.text(span);
        self.report(
            Diagnostic::error(
                "spec.given",
                span,
                format!("`{text}` follows from what the component does, so `given` can't use it"),
            )
            .note(match name.name.as_str() {
                "natural_width" | "natural_height" => {
                    "`given self.width in 200px..800px` says how much room there is"
                }
                _ => "what comes from outside are properties, contexts, `self.width` and `self.height`",
            }),
        );
    }

    /// The names of all facts that code of a kind can ask for, those with a type of their own and the relations.
    pub(super) fn facts_of(&self, subject: Subject) -> Vec<Symbol> {
        let symbols = |names: &[&str]| -> Vec<Symbol> {
            let names = names.iter();
            names.map(|name| Symbol::new(name)).collect()
        };
        let mut names = match (subject, self.stating) {
            (Subject::Component, Some(Stating::Given)) => return symbols(&["width", "height"]),
            (Subject::Component, Some(Stating::Budget)) => return symbols(&MEASURES),
            (Subject::Component, _) => symbols(&ALL_TIMES),
            _ => Vec::new(),
        };
        match subject {
            Subject::Component | Subject::View => {
                names.extend([&LISTS[..], &SIZES, &OTHERS].into_iter().flat_map(symbols));
            }
            Subject::State(ANY) => {}
            Subject::State(comp) => {
                let cells = self.c.program.comps[comp]
                    .cells
                    .iter()
                    .map(|cell| cell.name);
                names.extend(cells.filter(|name| self.member_cell(comp, *name).is_some()));
            }
            Subject::Turn(_) => names.extend(symbols(&["from", "to", "event"])),
        }
        names.extend(symbols(relations(subject)));
        names
    }

    pub(super) fn fact_type(&mut self, subject: Subject, name: Symbol) -> Option<TyId> {
        let text = name.as_str();
        match subject {
            Subject::Component if ALL_TIMES.contains(&text) => {
                let comp = self.asked_component();
                if comp != ANY && !self.has_states(comp) {
                    return None;
                }
                let one = match text {
                    "states" => Ty::StateRef(comp),
                    _ => Ty::TransitionRef(comp),
                };
                let one = self.c.ty(one);
                Some(self.c.list(one))
            }
            Subject::Component | Subject::View => Some(match text {
                _ if SIZES.contains(&text) => TypeTable::PX,
                _ if LISTS.contains(&text) => self.c.list(TypeTable::VIEW_REF),
                "index" => TypeTable::INT,
                "parent" => TypeTable::VIEW_REF,
                "role" => {
                    let role = self.lang_enum("Role")?;
                    self.c.optional(role)
                }
                "label" => TypeTable::STR,
                "overflow" => self.lang_enum("Overflow")?,
                "visible" | "reachable_by_keyboard" => TypeTable::BOOL,
                "contrast" => TypeTable::FLOAT,
                _ => return None,
            }),
            Subject::State(comp) => {
                let cell = self.member_cell(comp, name)?;
                Some(self.type_of_cell(cell, Span::default()))
            }
            Subject::Turn(comp) => match text {
                "from" | "to" => Some(self.c.ty(Ty::StateRef(comp))),
                "event" => Some(TypeTable::STR),
                _ => None,
            },
        }
    }

    /// Whether a component has states that anyone could ask about. Layouts and drawings have none.
    fn has_states(&self, comp: CompId) -> bool {
        self.c.comps[comp].sort != Sort::Primitive
    }

    /// The property, state or computed value with a name.
    fn member_cell(&self, comp: CompId, name: Symbol) -> Option<CellId> {
        if comp == ANY {
            return None;
        }
        match self.c.comps[comp].members.get(&name)?.kind {
            crate::comps::InstanceKind::Cell(cell, _) => Some(cell),
            _ => None,
        }
    }

    // Relations: `v.inside(w)`, `s.reaches(.paid)`, `t.calls(payments.charge)`

    /// `v.inside` that isn't called.
    pub(super) fn relation_alone(&mut self, value: &Expr, name: Ident) -> Expr {
        let span = value.span.to(name.span);
        let example = match name.name.as_str() {
            "handles" => "click",
            "reaches" => ".done",
            "calls" => "payments.charge",
            _ => "other",
        };
        let name = name.name;
        self.report(
            Diagnostic::error("spec.fact", span, format!("`{name}` asks about something")).note(
                format!("what it asks about stands in parentheses: `{name}({example})`"),
            ),
        );
        self.error(span)
    }

    pub(super) fn call_relation(&mut self, value: Expr, name: Ident, given: Given<'a>) -> Expr {
        let subject = self.subject(&value);
        let arg = match name.name.as_str() {
            "overlaps" | "inside" => {
                let callee = asks(name.name, "view", TypeTable::VIEW_REF);
                let called = self.call_with(&callee, given, None);
                let Some(view) = called.values.into_iter().next() else {
                    return self.wrong(given.span);
                };
                Some(view)
            }
            word => {
                let Some(arg) = self.only_argument(name.name, given) else {
                    return self.wrong(given.span);
                };
                match (word, subject) {
                    ("handles", _) => self.event_name(arg),
                    ("reaches", Subject::State(comp)) => self.reached(&value, comp, arg),
                    _ => self.service_function(arg),
                }
            }
        };
        match arg {
            Some(arg) if arg.ty != TypeTable::ERROR => {
                let kind = ExprKind::SpecCall(Box::new(value), name.name, vec![arg]);
                Expr::new(kind, TypeTable::BOOL, given.span)
            }
            _ => self.wrong(given.span),
        }
    }

    /// A condition that was reported.
    fn wrong(&self, span: Span) -> Expr {
        Expr::new(ExprKind::Error, TypeTable::BOOL, span)
    }

    /// The only argument, which isn't a value.
    fn only_argument(&mut self, name: Symbol, given: Given<'a>) -> Option<&'a ast::Expr> {
        if let [arg] = given.args
            && let ast::ArgKind::Value {
                name: None,
                mode: ast::ArgMode::Plain,
                value,
            } = &arg.kind
        {
            return Some(value);
        }
        let (what, example) = match name.as_str() {
            "handles" => ("one event by its name", "handles(click)"),
            "reaches" => ("one case of a state", "reaches(.done)"),
            _ => ("one function of a service", "calls(payments.charge)"),
        };
        let at = match (given.args, given.parens) {
            ([first, .., last], _) => first.span.to(last.span),
            ([one], _) => one.span,
            (_, Some(parens)) => Span::new(parens.file, parens.end - 1, parens.end),
            _ => given.name,
        };
        self.report(
            Diagnostic::error("call.arguments", at, format!("`{name}` asks for {what}"))
                .note(format!("such as `{example}`")),
        );
        None
    }

    /// `click` in `v.handles(click)`.
    fn event_name(&mut self, e: &'a ast::Expr) -> Option<Expr> {
        self.events_here(e.span);
        let (name, is_text) = match &e.kind {
            ast::ExprKind::Error => return None,
            ast::ExprKind::Name(name) => (Some(*name), false),
            ast::ExprKind::Implied(name) => (Some(name.name), true),
            ast::ExprKind::Str(_) => {
                let text = self.c.text(e.span);
                (Some(Symbol::new(text.trim_matches('"'))), true)
            }
            _ => (None, false),
        };
        let known = name.filter(|name| EventId::from_name(name.as_str()).is_some());
        if let Some(name) = known.filter(|_| !is_text) {
            let event = ExprKind::Const(Const::Str(name));
            return Some(Expr::new(event, TypeTable::STR, e.span));
        }
        let text = self.c.text(e.span);
        let mut diagnostic = Diagnostic::error(
            "event.unknown",
            e.span,
            format!("there is no event `{}`", text.trim_matches('"')),
        );
        if known.is_some() {
            diagnostic.message = "the name of an event stands here by itself".to_string();
        }
        let all = EventId::ALL.iter().map(|event| event.name());
        let better = known
            .map(|name| name.as_str())
            .or_else(|| similar(name?.as_str(), all));
        self.report(match better {
            Some(better) => {
                diagnostic.fix(FixStatus::Likely, format!("use `{better}`"), e.span, better)
            }
            None => diagnostic.note("views handle events such as `click`, `change` or `key`"),
        });
        None
    }

    /// `payments.charge` in `t.calls(payments.charge)`, as a function value.
    fn service_function(&mut self, e: &'a ast::Expr) -> Option<Expr> {
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Member { object, name, .. } = &inner.kind {
            match self.member(inner, object, *name) {
                Target::Error => return None,
                Target::Service(service, method) => {
                    let func = self.c.program.services[service].methods[method as usize];
                    let sig = self.c.sig(func);
                    let ty = self.c.ty(Ty::Func {
                        is_async: sig.is_async,
                        params: sig.params.iter().map(|p| p.ty).collect(),
                        ret: sig.ret,
                    });
                    return Some(Expr::new(ExprKind::Closure(func, Vec::new()), ty, e.span));
                }
                _ => {}
            }
        } else if matches!(inner.kind, ast::ExprKind::Error) {
            return None;
        }
        self.report(
            Diagnostic::error(
                "type.mismatch",
                e.span,
                "`calls` asks about a function of a service",
            )
            .note("such as `t.calls(payments.charge)`, without parentheses after it"),
        );
        None
    }

    // Functions about components

    /// Reports a function about components or views that stands outside of a spec, and one that only a cancel calls.
    pub(super) fn is_out_of_place(&mut self, func: FuncId, span: Span) -> bool {
        if self.c.is_for_cancelling(func) {
            let name = self.c.program.funcs[func].name;
            let message =
                format!("only a cancel calls `{name}`: nothing runs here that it could end");
            self.report(
                Diagnostic::error("extern.cancel", span, message)
                    .note("cancel the task that waits for the call"),
            );
            return true;
        }
        if self.stating.is_some() || !self.c.takes_views.contains_key(&func) {
            return false;
        }
        let name = self.c.program.funcs[func].name;
        self.report(
            Diagnostic::error(
                "spec.outside",
                span,
                format!("`{name}` is about finished views, so only a `spec` can use it"),
            )
            .note("write it as `spec { assert … }` in the component"),
        );
        true
    }

    /// Checks that parameters with the type `Component` get one.
    pub(super) fn gets_components(&mut self, func: FuncId, before: u32, values: &[Expr]) -> bool {
        let Some(takes) = self.c.takes_views.get(&func).cloned() else {
            return true;
        };
        let takes = takes.iter().skip(before as usize);
        let wrong = values.iter().zip(takes).find(|(value, takes)| {
            let is_known = value.ty != TypeTable::ERROR && !matches!(value.kind, ExprKind::Error);
            **takes == Takes::Component && is_known && !self.is_component(value)
        });
        let Some((value, _)) = wrong else {
            return true;
        };
        self.report(
            Diagnostic::error(
                "type.mismatch",
                value.span,
                "a whole component is needed here, and this is only a view",
            )
            .note("`self` in a `spec` is the component; a function about any view has a parameter of the type `ViewFacts`"),
        );
        false
    }
}

/// The names that something can be asked about something else with.
fn relations(subject: Subject) -> &'static [&'static str] {
    match subject {
        Subject::Component | Subject::View => &RELATIONS,
        Subject::State(_) => &["reaches", "handles"],
        Subject::Turn(_) => &["calls"],
    }
}

fn asks(name: Symbol, param: &str, ty: TyId) -> Callee {
    let sig = Sig {
        name,
        generics: Vec::new(),
        params: vec![ParamSig {
            name: Symbol::new(param),
            ty,
            is_mutating: false,
            has_default: false,
            span: Span::default(),
        }],
        this: None,
        ret: TypeTable::BOOL,
        is_async: false,
    };
    Callee {
        sig: Arc::new(sig),
        known: Vec::new(),
        this: None,
        defaults: Defaults::None,
        direct: Direct::No,
    }
}
