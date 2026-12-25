//! Statements about a component: the code in a `spec`, chapter 16 of the specification.
//!
//! In a `spec`, `self` is a view. It and the views in it have facts, such as `v.left`, and a component has the states that it
//! can be in, and the turns between them.

use std::rc::Rc;

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, Const, Dim, Expr, ExprKind, FuncId, LocalId, Pattern, Spec, Ty,
    TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, PatternKind, SpecClauseKind};

use super::infer::{Callee, Defaults, Given};
use super::members::Target;
use super::pattern::Role;
use super::{Body, Direct, Ret, VarKind};
use crate::checker::Checker;
use crate::comps::specs::{ANY, Takes};
use crate::comps::{CodeRole, Sort};
use crate::decl::{ModuleId, ParamSig, Sig};
use crate::text::{list_of_names, similar};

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
pub(super) fn is_fact(name: Symbol) -> bool {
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

    /// The device after `on`. `None` after a report.
    fn profile(&mut self, on: &ast::Expr) -> Option<Symbol> {
        let name = match &on.kind {
            ast::ExprKind::Error => return None,
            ast::ExprKind::Implied(name) => Some(name.name),
            ast::ExprKind::Name(name) => Some(*name),
            _ => None,
        };
        let is_known = name.is_some_and(|name| PROFILES.contains(&name.as_str()));
        if is_known && matches!(on.kind, ast::ExprKind::Implied(_)) {
            return name;
        }
        if name == Some(Symbol::EMPTY) {
            return None;
        }
        let diagnostic = Diagnostic::error(
            "budget.form",
            on.span,
            format!("there is no device profile `{}`", self.text(on.span)),
        );
        let meant = name.and_then(|name| match is_known {
            true => Some(name.as_str()),
            false => similar(name.as_str(), PROFILES),
        });
        self.report(match meant {
            Some(meant) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `.{meant}`"),
                on.span,
                format!(".{meant}"),
            ),
            None => diagnostic.note(format!(
                "there is {}; without `on`, the budget is for the device that measures",
                list_of_names(PROFILES.map(|p| format!(".{p}")).iter())
            )),
        });
        None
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

    fn unknown_fact(&mut self, subject: Subject, name: Ident) {
        let what = match subject {
            Subject::Component => "a component",
            Subject::View => "a view",
            Subject::State(_) => "a state",
            Subject::Turn(_) => "a transition",
        };
        let mut names: Vec<&str> = relations(subject).to_vec();
        match subject {
            Subject::Component | Subject::View => {
                names.extend(SIZES.iter().chain(&LISTS).chain(&OTHERS));
                if subject == Subject::Component {
                    names.extend(ALL_TIMES);
                }
            }
            Subject::State(comp) if comp != ANY => {
                let members = self.c.comps[comp].members.iter();
                let cells =
                    members.filter(|(_, m)| matches!(m.kind, crate::comps::InstanceKind::Cell(..)));
                names.extend(cells.map(|(name, _)| name.as_str()));
            }
            Subject::State(_) => {}
            Subject::Turn(_) => names.extend(["from", "to", "event"]),
        }
        names.sort_unstable();
        let text = name.name.as_str();
        let mut diagnostic = Diagnostic::error(
            "spec.fact",
            name.span,
            format!("nothing is known about `{text}` of {what}"),
        );
        let is_of_component = [&ALL_TIMES[..], &MEASURES]
            .iter()
            .any(|n| n.contains(&text));
        if subject == Subject::Component && ALL_TIMES.contains(&text) {
            diagnostic.message = format!("a layout or drawing has no {text}");
            self.report(diagnostic.note("it is placed and painted again from its parameters"));
            return;
        }
        if subject == Subject::View && is_of_component {
            self.report(diagnostic.note(format!(
                "only `self`, or a parameter with the type `Component`, has `{text}`"
            )));
            return;
        }
        let other = match text {
            "size" | "w" => Some("width"),
            "h" => Some("height"),
            "x" | "start" => Some("left"),
            "y" => Some("top"),
            "end" => Some("right"),
            "is_visible" | "shown" => Some("visible"),
            "position" => Some("index"),
            "state" => Some("states"),
            _ => None,
        };
        let better = other
            .filter(|o| names.contains(o))
            .or_else(|| similar(text, names.iter().copied()));
        diagnostic = match better {
            Some(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            None => diagnostic.note(format!("there is {}", list_of_names(names.iter()))),
        };
        self.report(diagnostic);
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

    // States

    /// `.paid` in `s.reaches(.paid)`: whether the state is that one.
    fn reached(&mut self, state: &Expr, comp: CompId, e: &'a ast::Expr) -> Option<Expr> {
        if matches!(e.kind, ast::ExprKind::Error) {
            return None;
        }
        let case = match &e.kind {
            ast::ExprKind::Implied(name) => {
                self.states_here(name.span, comp);
                Some(name.name)
            }
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Implied(name) => {
                    self.states_here(name.span, comp);
                    Some(name.name)
                }
                _ => None,
            },
            ast::ExprKind::Bool(_) | ast::ExprKind::None => None,
            _ => {
                let diagnostic = Diagnostic::error(
                    "type.mismatch",
                    e.span,
                    "`reaches` asks for a case of a state, such as `.paid`",
                );
                let is_case = match &e.kind {
                    ast::ExprKind::Name(name) => self.c.state_cells(comp).into_iter().any(|cell| {
                        let ty = self.c.program.comps[comp].cells[cell].ty;
                        has_case(self.c, ty, *name)
                    }),
                    _ => false,
                };
                self.report(match is_case {
                    true => diagnostic.fix(
                        FixStatus::Likely,
                        "write the case with a dot",
                        e.span.at_start(),
                        ".",
                    ),
                    false => diagnostic,
                });
                return None;
            }
        };
        let cell = self.which_state(comp, e.span, case, |c, ty| match &e.kind {
            ast::ExprKind::Bool(_) => ty == TypeTable::BOOL,
            ast::ExprKind::None => matches!(c.kind(ty), Ty::Optional(_)),
            _ => case.is_some_and(|case| has_case(c, ty, case)),
        })?;
        let ty = self.c.program.comps[comp].cells[cell].ty;
        let pattern = self.pattern_of(e, ty)?;
        let kind = ExprKind::SpecStateIs(Box::new(state.clone()), cell, Box::new(pattern));
        Some(Expr::new(kind, TypeTable::BOOL, e.span))
    }

    /// The pattern that an expression after `reaches` stands for.
    fn pattern_of(&mut self, e: &'a ast::Expr, ty: TyId) -> Option<Pattern> {
        if let Ty::Optional(inner) = *self.c.kind(ty) {
            if matches!(e.kind, ast::ExprKind::None) {
                return Some(Pattern::None);
            }
            return Some(Pattern::Some(Box::new(self.pattern_of(e, inner)?)));
        }
        let base = self.c.underlying(ty);
        let (name, args) = match &e.kind {
            ast::ExprKind::Name(name) if name == "_" => return Some(Pattern::Any),
            ast::ExprKind::Implied(name) => (*name, None),
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Implied(name) => (*name, call.args.as_deref()),
                _ => return self.no_pattern(e),
            },
            _ => {
                let value = self.check(e, base);
                return match value.kind {
                    ExprKind::Const(value) => Some(Pattern::Const(value)),
                    ExprKind::Error => None,
                    _ => self.no_pattern(e),
                };
            }
        };
        let Ty::Enum(id, type_args) = self.c.kind(base).clone() else {
            return self.no_pattern(e);
        };
        let cases = self.c.program.enums[id].cases.iter();
        let mut cases = cases.enumerate();
        let Some((case, of)) = cases.find(|(_, c)| c.name == name.name) else {
            let shown = self.show(base);
            self.report(Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!("`{shown}` has no case `{}`", name.name),
            ));
            return None;
        };
        let payload: Vec<TyId> = of.payload.iter().map(|(_, ty)| *ty).collect();
        self.refer_case(id, case as u32, name.span);
        let payload = self.c.subst_all(&payload, &type_args, None);
        let Some(args) = args else {
            return Some(Pattern::Variant(
                case as u32,
                vec![Pattern::Any; payload.len()],
            ));
        };
        if args.len() != payload.len() {
            return self.no_pattern(e);
        }
        let mut parts = Vec::with_capacity(args.len());
        for (arg, ty) in args.iter().zip(payload) {
            let ast::ArgKind::Value { value, .. } = &arg.kind else {
                return self.no_pattern(e);
            };
            parts.push(self.pattern_of(value, ty)?);
        }
        Some(Pattern::Variant(case as u32, parts))
    }

    fn no_pattern<T>(&mut self, e: &ast::Expr) -> Option<T> {
        self.report(
            Diagnostic::error(
                "type.mismatch",
                e.span,
                "this isn't a case that a state can have",
            )
            .note("`reaches` takes a case, with `_` for a part that can be anything: `.failed(_)`"),
        );
        None
    }

    /// `s is paid`, for a state of a component.
    pub(super) fn state_is(
        &mut self,
        state: Expr,
        comp: CompId,
        pattern: &'a ast::Pattern,
        span: Span,
    ) -> Expr {
        let case = match &pattern.kind {
            PatternKind::Name(name) => {
                self.states_here(pattern.span, comp);
                Some(*name)
            }
            PatternKind::Case { name, .. } => {
                self.states_here(name.span, comp);
                Some(name.name)
            }
            _ => None,
        };
        let found = self.which_state(comp, pattern.span, case, |c, ty| fits(c, pattern, ty));
        let Some(cell) = found else {
            return self.wrong(span);
        };
        let ty = self.c.program.comps[comp].cells[cell].ty;
        let lowered = self.pattern(pattern, ty, true, Role::Test(state.span));
        let kind = ExprKind::SpecStateIs(Box::new(state), cell, Box::new(lowered.ir));
        Expr::new(kind, TypeTable::BOOL, span)
    }

    /// The only state cell whose values can match a pattern.
    fn which_state(
        &mut self,
        comp: CompId,
        span: Span,
        case: Option<Symbol>,
        fits: impl Fn(&Checker<'a>, TyId) -> bool,
    ) -> Option<CellId> {
        let text = self.c.text(span);
        let text = text.trim_start_matches('.').to_string();
        if comp == ANY {
            self.report(
                Diagnostic::error(
                    "spec.which_state",
                    span,
                    "a function about any component can't know what its states are called",
                )
                .note("compare states with each other here, and ask for a case in the `spec` of the component"),
            );
            return None;
        }
        let states = self.c.state_cells(comp);
        for cell in &states {
            // Some get their type from their value.
            let ty = self.type_of_cell(*cell, span);
            if self.c.has_error(ty) {
                // Nobody knows what this one could be.
                return None;
            }
        }
        let cells = &self.c.program.comps[comp].cells;
        let found: Vec<CellId> = states
            .iter()
            .copied()
            .filter(|cell| fits(self.c, cells[*cell].ty))
            .collect();
        if let [one] = found[..] {
            return Some(one);
        }
        let names = |of: &[CellId]| {
            let names: Vec<Symbol> = of.iter().map(|cell| cells[*cell].name).collect();
            list_of_names(names.iter())
        };
        let mut diagnostic = Diagnostic::error("spec.which_state", span, String::new());
        if found.len() > 1 {
            diagnostic.message = format!(
                "`{text}` can be said of {}, so it isn't clear which one is meant",
                names(&found)
            );
            for cell in &found {
                let cell = &cells[*cell];
                diagnostic = diagnostic.label(cell.span, format!("a `{}`", self.show(cell.ty)));
            }
            self.report(
                diagnostic
                    .note("a case with a name of its own in one of the enums tells them apart"),
            );
            return None;
        }
        let of = self.c.comps[comp].name;
        diagnostic.message = match states.is_empty() {
            true => format!("`{of}` has no states, so nothing in it can be `{text}`"),
            false => format!("no state of `{of}` can be `{text}`"),
        };
        for cell in &states {
            let cell = &cells[*cell];
            diagnostic = diagnostic.label(cell.span, format!("a `{}`", self.show(cell.ty)));
        }
        let mut cases = Vec::new();
        for cell in &states {
            let ty = self.c.below_optionals(cells[*cell].ty);
            if let Ty::Enum(id, _) = self.c.kind(ty) {
                let all = self.c.program.enums[*id].cases.iter();
                cases.extend(all.map(|c| c.name.as_str()));
            }
        }
        if let Some(case) = case
            && let Some(better) = similar(case.as_str(), cases)
        {
            let whole = self.c.text(span);
            let start = span.start + whole.find(case.as_str()).unwrap_or(0) as u32;
            let at = Span::new(span.file, start, start + case.as_str().len() as u32);
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("use `{better}`"), at, better);
        }
        self.report(diagnostic);
        None
    }

    // Functions about components

    /// Reports a function about components or views that stands outside of a spec.
    pub(super) fn is_out_of_place(&mut self, func: FuncId, span: Span) -> bool {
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
            **takes == Takes::Component && value.ty != TypeTable::ERROR && !self.is_component(value)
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

    // Budgets

    /// `self.update_time <= 2ms`
    fn budget(&mut self, e: &'a ast::Expr) -> Expr {
        use ast::BinaryOp as Op;
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let first = match &inner.kind {
            ast::ExprKind::Binary(_, first, _) => first,
            _ => inner,
        };
        if let Some(measure) = measured(first) {
            self.facts_here(measure.span, Subject::Component);
        }
        let ast::ExprKind::Binary(op, a, b) = &inner.kind else {
            if matches!(inner.kind, ast::ExprKind::Error) {
                return self.error(e.span);
            }
            return self.no_budget(e.span, "a budget compares a measure with a limit");
        };
        let Some(measure) = measured(a) else {
            if measured(b).is_some() && matches!(op, Op::Gt | Op::Ge) {
                let (a, b) = (self.c.text(a.span), self.c.text(b.span));
                let sign = if *op == Op::Gt { "<" } else { "<=" };
                self.report(
                    Diagnostic::error(
                        "budget.form",
                        e.span,
                        "the measure of a budget stands first",
                    )
                    .fix(
                        FixStatus::Certain,
                        "turn it around",
                        inner.span,
                        format!("{b} {sign} {a}"),
                    ),
                );
                return self.error(e.span);
            }
            return self.no_budget(a.span, "a budget compares a measure with a limit");
        };
        let ty = match measure.name.as_str() {
            "update_time" => TypeTable::DURATION,
            "memory" => TypeTable::BYTES,
            text => {
                let diagnostic = Diagnostic::error(
                    "budget.form",
                    a.span,
                    format!("nothing measures `{}`", self.c.text(a.span)),
                );
                self.report(match similar(text, MEASURES) {
                    Some(better) => diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        measure.span,
                        better,
                    ),
                    None => {
                        diagnostic.note("the measures are `self.update_time` and `self.memory`")
                    }
                });
                return self.error(e.span);
            }
        };
        // Nothing else looks at the measure as an expression, and editors want to say what it is.
        self.c.index.types.push((a.span, ty));
        let kind = match op {
            Op::Le => mosaic_ir::BinaryOp::Le,
            Op::Lt => mosaic_ir::BinaryOp::Lt,
            _ => {
                let between = Span::new(e.span.file, a.span.end, b.span.start);
                self.report(
                    Diagnostic::error(
                        "budget.form",
                        between_sign(self.c, between),
                        "a budget is the most that something may take",
                    )
                    .fix(
                        FixStatus::Likely,
                        "use `<=`",
                        between_sign(self.c, between),
                        "<=",
                    ),
                );
                return self.error(e.span);
            }
        };
        let limit = self.check(b, ty);
        if limit.ty == TypeTable::ERROR {
            return limit;
        }
        if let Some(span) = changes(&limit) {
            self.report(
                Diagnostic::error(
                    "budget.form",
                    span,
                    "the limit of a budget is a constant, and this can change",
                )
                .note("write a number, or a `const`"),
            );
            return self.error(e.span);
        }
        let own = Expr::new(ExprKind::SpecSelf, TypeTable::VIEW_REF, a.span);
        let measure = ExprKind::SpecAttr(Box::new(own), measure.name);
        let measure = Expr::new(measure, ty, a.span);
        Expr::new(
            ExprKind::Binary(kind, Box::new(measure), Box::new(limit)),
            TypeTable::BOOL,
            e.span,
        )
    }

    fn no_budget(&mut self, span: Span, message: &str) -> Expr {
        self.report(
            Diagnostic::error("budget.form", span, message)
                .note("such as `budget self.update_time <= 2ms` or `budget self.memory <= 1mb`"),
        );
        self.error(span)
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
            has_default: false,
            span: Span::default(),
        }],
        this: None,
        ret: TypeTable::BOOL,
        is_async: false,
    };
    Callee {
        sig: Rc::new(sig),
        known: Vec::new(),
        this: None,
        defaults: Defaults::None,
        direct: Direct::No,
    }
}

/// The name after `self.`
fn measured(e: &ast::Expr) -> Option<Ident> {
    match &e.kind {
        ast::ExprKind::Paren(e) => measured(e),
        ast::ExprKind::Member { object, name, .. }
            if matches!(object.kind, ast::ExprKind::SelfValue) =>
        {
            Some(*name)
        }
        _ => None,
    }
}

/// The operator in the space between two operands.
fn between_sign(c: &Checker<'_>, span: Span) -> Span {
    let text = c.text(span);
    let start = text.len() - text.trim_start().len();
    let len = text.trim().len();
    let start = span.start + start as u32;
    Span::new(span.file, start, start + len as u32)
}

/// The first part of an expression whose value can change while the program runs.
fn changes(e: &Expr) -> Option<Span> {
    let mut found = None;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        let can_change = matches!(
            e.kind,
            ExprKind::Cell(_)
                | ExprKind::ServiceCell(..)
                | ExprKind::Token(_)
                | ExprKind::SpecAttr(..)
                | ExprKind::SpecCall(..)
                | ExprKind::Quantifier(_)
        );
        if can_change && found.is_none() {
            found = Some(e.span);
        }
    });
    found
}

/// Whether a type is an enum with a case, or an optional of one.
fn has_case(c: &Checker<'_>, ty: TyId, case: Symbol) -> bool {
    match c.kind(ty) {
        Ty::Enum(id, _) => c.program.enums[*id].cases.iter().any(|c| c.name == case),
        Ty::Optional(inner) => has_case(c, *inner, case),
        Ty::Refined(id) => has_case(c, c.program.refined[*id].base, case),
        _ => false,
    }
}

/// Whether some value of a type can match a pattern, as far as its shape says.
fn fits(c: &Checker<'_>, p: &ast::Pattern, ty: TyId) -> bool {
    if let Ty::Refined(id) = c.kind(ty) {
        return fits(c, p, c.program.refined[*id].base);
    }
    if let Ty::Optional(inner) = c.kind(ty) {
        let is_none =
            matches!(&p.kind, PatternKind::Literal(e) if matches!(e.kind, ast::ExprKind::None));
        return is_none || fits(c, p, *inner);
    }
    let is_number = |unit: Option<Dim>| match c.kind(ty) {
        Ty::Int(_) | Ty::Float | Ty::Float32 => unit.is_none(),
        Ty::Dim(dim) => unit == Some(*dim),
        _ => false,
    };
    match &p.kind {
        PatternKind::Any | PatternKind::Error => true,
        PatternKind::Name(name) => has_case(c, ty, *name),
        PatternKind::Case { name, .. } => has_case(c, ty, name.name),
        PatternKind::Literal(e) => match &e.kind {
            ast::ExprKind::Bool(_) => ty == TypeTable::BOOL,
            ast::ExprKind::Char(_) => ty == TypeTable::CHAR,
            ast::ExprKind::Str(_) => ty == TypeTable::STR,
            ast::ExprKind::Color(_) => ty == TypeTable::COLOR,
            ast::ExprKind::None => false,
            _ => is_number(super::expr::unit_in(e)),
        },
        PatternKind::Range { start, .. } => {
            is_number(super::expr::unit_in(start))
                || ty == TypeTable::CHAR && matches!(start.kind, ast::ExprKind::Char(_))
        }
        PatternKind::Tuple(parts) => match c.kind(ty) {
            Ty::Tuple(types) => {
                types.len() == parts.len() && parts.iter().zip(types).all(|(p, ty)| fits(c, p, *ty))
            }
            _ => false,
        },
        PatternKind::Or(parts) => parts.iter().any(|p| fits(c, p, ty)),
    }
}
