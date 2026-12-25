//! Gestures: the handlers of their phases, `go`, `claim()`, and `use` in the arguments of a view.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::builder::assign_cell;
use mosaic_ir::{
    CellId, CompId, CompKind, CompUse, Const, Expr, ExprKind, FuncBody, FuncId, Handler,
    HandlerEvent, Stmt, StmtKind, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, ArgKind, Ident, ItemKind};

use super::super::infer::Given;
use super::super::{Body, Ret};
use crate::checker::Checker;
use crate::comps::Sort;
use crate::decl::{ModuleId, OtherId};
use crate::hash::Map;
use crate::suggest::{Use as Place, foreign};
use crate::text::{list_of_names, similar};

/// The events that a phase can handle.
const EVENTS: [&str; 7] = [
    "pointer_down",
    "pointer_move",
    "pointer_up",
    "pointer_cancel",
    "wheel",
    "hover",
    "key",
];

/// The phases of the gesture whose handlers are being checked.
#[derive(Clone)]
pub(in crate::body) struct Phases {
    /// The state with the number of the phase.
    cell: CellId,
    names: Vec<Symbol>,
    /// Which ones a `go` leads to.
    reached: Vec<bool>,
}

impl<'a> Checker<'a> {
    /// Checks the handlers of all phases of a gesture.
    pub fn phases(&mut self, comp: CompId, id: OtherId, module: ModuleId) {
        let ItemKind::Gesture(ast) = &self.others[id].item.kind else {
            return;
        };
        let CompKind::Gesture { phase: cell, .. } = self.program.comps[comp].kind else {
            return;
        };
        let mut seen: Map<Symbol, Span> = Map::default();
        for phase in &ast.phases {
            let Ident { name, span } = phase.name;
            if let Some(first) = seen.get(&name) {
                self.report(
                    Diagnostic::error(
                        "gesture.phase",
                        span,
                        format!("this gesture already has a phase `{name}`"),
                    )
                    .label(*first, "the first one is here")
                    .note("a phase has one `when`, with all its handlers"),
                );
            } else {
                seen.insert(name, span);
            }
        }
        if ast.phases.is_empty() {
            self.report(
                Diagnostic::error(
                    "gesture.phase",
                    ast.name.span,
                    format!(
                        "`{}` has no phase, so it never does anything",
                        ast.name.name
                    ),
                )
                .note("handlers stand in a phase: `when idle { on pointer_down => … }`"),
            );
        }
        let every = self.every_view();
        let mut phases = Phases {
            cell,
            names: ast.phases.iter().map(|p| p.name.name).collect(),
            reached: vec![false; ast.phases.len()],
        };
        let before = self.diagnostics.len();
        let mut all = Vec::with_capacity(ast.phases.len());
        for phase in &ast.phases {
            let mut handled: Map<Symbol, Span> = Map::default();
            let mut handlers = Vec::new();
            for handler in &phase.handlers {
                let Ident { name, span } = handler.event;
                let event = EVENTS
                    .contains(&name.as_str())
                    .then(|| every.event(name))
                    .flatten();
                let Some(event) = event.map(|at| every.events[at].clone()) else {
                    self.no_event_of_phases(handler.event);
                    continue;
                };
                self.index.refer(span, event.def);
                if let Some(first) = handled.insert(name, span) {
                    self.report(
                        Diagnostic::error(
                            "gesture.handler",
                            span,
                            format!("this phase already handles `{name}`"),
                        )
                        .label(first, "the first handler is here")
                        .note("one handler can do both, one after the other"),
                    );
                }
                let mut body = self.comp_body(comp, module);
                body.phases = Some(phases);
                let types: Vec<TyId> = event.sig.params.iter().map(|p| p.ty).collect();
                let func = body.handler(&event, &types, name == "key", None, Some(handler));
                phases = body.phases.take().expect("it was put there");
                handlers.extend(EventId::from_name(name.as_str()).map(|id| Handler {
                    event: HandlerEvent::Scene(id),
                    func,
                    span: handler.span,
                }));
            }
            all.push(handlers);
        }
        // A `go` to it can be missing because of a mistake.
        let is_right = self.diagnostics[before..].iter().all(|d| !d.is_error());
        // One with a name that is taken was reported.
        let names: Vec<_> = ast.phases.iter().map(|phase| phase.name.name).collect();
        let is_first = |(i, name)| !names[..i].contains(name);
        let first: Vec<bool> = names.iter().enumerate().map(is_first).collect();
        let unreachable = ast.phases.iter().zip(&phases.reached).zip(first);
        let unreachable = unreachable.filter(|(_, is_first)| *is_first);
        let unreachable = unreachable.map(|(phase, _)| phase).skip(1);
        for (phase, _) in unreachable.filter(|(_, reached)| is_right && !**reached) {
            self.report(
                Diagnostic::warning(
                    "gesture.unreachable",
                    phase.name.span,
                    format!(
                        "no `go` leads to `{}`, so its handlers never run",
                        phase.name.name
                    ),
                )
                .note(format!(
                    "a gesture starts in its first phase, which is `{}`",
                    ast.phases[0].name.name
                )),
            );
        }
        if let CompKind::Gesture { phases, .. } = &mut self.program.comps[comp].kind {
            *phases = all;
        }
    }

    /// Reports a handler in a phase for something that gestures don't see.
    fn no_event_of_phases(&mut self, name: Ident) {
        let text = name.name.as_str();
        if name.name == Symbol::EMPTY {
            return;
        }
        let is_known = self.every_view().event(name.name).is_some();
        let mut diagnostic = Diagnostic::error(
            "gesture.handler",
            name.span,
            match is_known {
                true => format!("a gesture doesn't get `{text}`, which is for the view itself"),
                false => format!("there is no event `{text}`"),
            },
        );
        let elsewhere = foreign(text, Place::Event)
            .map(|found| found.write)
            .filter(|name| EVENTS.contains(name));
        let better = elsewhere.or_else(|| similar(text, EVENTS));
        if let Some(better) = better.filter(|_| !is_known) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        }
        let events = list_of_names(EVENTS.iter());
        self.report(diagnostic.note(format!("a phase can handle {events}")));
    }

    /// The gesture that a component is, if it is one.
    fn is_gesture(&self, comp: Option<CompId>) -> bool {
        comp.is_some_and(|comp| matches!(self.comps[comp].sort, Sort::Gesture(_)))
    }
}

impl<'a> Body<'_, 'a> {
    /// `go pressed`
    pub(in crate::body) fn go(&mut self, to: Ident, span: Span, out: &mut Vec<Stmt>) {
        let word = Span::new(span.file, span.start, span.start + 2);
        if self.frame().in_defer {
            self.report(Diagnostic::error(
                "defer.leaves",
                word,
                "code after `defer` can't change the phase, because the handler is being left already",
            ));
            return;
        }
        let in_lambda = self.frames.len() > 1;
        let Some(phases) = self.phases.as_mut().filter(|_| !in_lambda) else {
            let is_inside = self.c.is_gesture(self.comp());
            let message = match (is_inside, in_lambda) {
                (true, true) => "a lambda can't change the phase, because it can run at any time",
                (true, false) => "only the handlers of a phase can change it, not a function",
                (false, _) => "`go` changes the phase of a gesture, and this isn't one",
            };
            let mut diagnostic = Diagnostic::error("gesture.go", word, message);
            if is_inside {
                diagnostic = diagnostic.note(format!(
                    "`go {}` can stand in the handler itself, after what it calls",
                    to.name
                ));
            }
            self.report(diagnostic);
            return;
        };
        let Some(number) = phases.names.iter().position(|name| *name == to.name) else {
            let names = phases.names.clone();
            self.no_phase(to, &names);
            return;
        };
        phases.reached[number] = true;
        let cell = phases.cell;
        let number = Expr::new(
            ExprKind::Const(Const::Int(number as i128)),
            TypeTable::INT,
            to.span,
        );
        let mut assign = assign_cell(cell, number);
        assign.span = span;
        out.push(assign);
        // A key that changes the phase has been used.
        let gives = matches!(self.frame().ret, Ret::Known(TypeTable::BOOL));
        let used =
            gives.then(|| Expr::new(ExprKind::Const(Const::Bool(true)), TypeTable::BOOL, span));
        out.push(Stmt {
            kind: StmtKind::Return(used),
            span,
        });
    }

    fn no_phase(&mut self, to: Ident, names: &[Symbol]) {
        if to.name == Symbol::EMPTY {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "gesture.phase",
            to.span,
            format!("this gesture has no phase `{}`", to.name),
        );
        let near = similar(to.name.as_str(), names.iter().map(|n| n.as_str()));
        if let Some(better) = near {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                to.span,
                better,
            );
        } else {
            let all = list_of_names(names.iter());
            diagnostic = diagnostic.note(match names {
                [_] => format!("its only phase is {all}"),
                _ => format!("its phases are {all}"),
            });
        }
        self.report(diagnostic);
    }

    /// Whether code of a gesture asks for `await`, which is reported.
    pub(in crate::body) fn waits_in_gesture(&mut self, word: Span) -> bool {
        if self.phases.is_none() || self.frames.len() != 1 {
            return false;
        }
        self.report(
            Diagnostic::error(
                "gesture.handler",
                word,
                "the handlers of a gesture can't wait, because its phase could change meanwhile",
            )
            .note("a call of an `async` function without `await` starts a task"),
        );
        true
    }

    /// Reports `claim` outside of a gesture, or without a call. Gives whether it did.
    pub(in crate::body) fn wrong_claim(&mut self, func: FuncId, span: Span, called: bool) -> bool {
        let body = &self.c.program.funcs[func].body;
        if !matches!(body, FuncBody::Intrinsic(name) if *name == "claim") {
            return false;
        }
        if !self.c.is_gesture(self.comp()) {
            self.report(
                Diagnostic::error(
                    "gesture.claim",
                    span,
                    "only a gesture can claim a press",
                )
                .note("write a `gesture` that calls `claim()` in one of its handlers, and attach it with `use`"),
            );
            return true;
        }
        if called {
            return false;
        }
        self.report(
            Diagnostic::error("gesture.claim", span, "`claim` can only be called")
                .note("`claim()` takes over the presses at the moment when it is called"),
        );
        true
    }

    // Use

    /// `use Swipe(threshold: 60px, on end(way) => …)`
    pub(super) fn attach(&mut self, gesture: OtherId, asked: &'a ast::Use) -> Option<CompUse> {
        let sig = self.c.view_sig(gesture)?;
        let comp = sig.comp()?;
        let name = path_span(&asked.name)?;
        let args = asked.args.as_deref().unwrap_or(&[]);
        let parens = asked.args.as_ref().map(|_| self.parens_after(name, args));
        let span = parens.map_or(name, |parens| name.to(parens));
        let given = Given {
            type_args: &[],
            args,
            span,
            name,
            children: None,
            parens,
        };
        let mut call = self.sorted(gesture, sig, given);
        let looks = args.iter().filter_map(|arg| match &arg.kind {
            ArgKind::Use(_) => Some((arg.span, "`use`")),
            ArgKind::When(..) => Some((arg.span, "`when`")),
            _ => None,
        });
        for (span, word) in looks.collect::<Vec<_>>() {
            let of = call.sig.sig.name;
            self.report(Diagnostic::error(
                "component.unknown_argument",
                span,
                format!(
                    "`{of}` is a gesture and has no look, so there is no {word} in its arguments"
                ),
            ));
        }
        let mut bounds = Vec::new();
        let own = self.own_values(&mut call, &mut bounds);
        let handlers = self.handlers(&call, &bounds);
        self.must_have(&call, false);
        self.unhandled(&call, &handlers);
        let props = self.props(&call, &own, None);
        Some(CompUse {
            comp,
            type_args: Vec::new(),
            props,
            handlers,
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span,
        })
    }

    /// The parentheses with the arguments after a name.
    fn parens_after(&self, name: Span, args: &[ast::Arg]) -> Span {
        let last = args.last().map_or(name, |arg| arg.span);
        let text = &self.c.project.sources.file(name.file).text;
        let from = |at: u32, what: char| {
            let found = text[at as usize..].find(what);
            at + found.unwrap_or(0) as u32
        };
        Span::new(name.file, from(name.end, '('), from(last.end, ')') + 1)
    }

    /// Reports a gesture in a template or a `when`, which only say how something looks.
    pub(super) fn gesture_in_style(&mut self, asked: &'a ast::Use) {
        let (Some(name), Some(of)) = (path_span(&asked.name), asked.name.parts.last()) else {
            return;
        };
        let of = of.name;
        self.report(
            Diagnostic::error(
                "template.unknown",
                name,
                format!("`{of}` is a gesture, and only a template can stand here"),
            )
            .note(format!(
                "`use {of}(…)` directly in the arguments of a view attaches it"
            )),
        );
    }
}

/// The place of a dotted name.
pub(super) fn path_span(path: &ast::Path) -> Option<Span> {
    let (first, last) = (path.parts.first()?, path.parts.last()?);
    Some(first.span.to(last.span))
}
