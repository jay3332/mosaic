//! Gestures: what they declare, and the handlers of their phases.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Block, Cell, CellId, CellKind, Code, CompId, CompKind, Const, Expr, ExprKind, Handler,
    HandlerEvent, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident};

use super::signature::{Declared, Members, view_sig};
use super::{CellInfo, Sort, ViewSig, ViewTarget, Written};
use crate::body::{Handling, goes_on};
use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId, TypeParams};
use crate::index::{DefinitionId, DefinitionKind};
use crate::look::{Called, Parameter};
use crate::members::Env;
use crate::text::similar;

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

/// A phase of a gesture.
#[derive(Clone, Copy)]
pub(crate) struct Phase<'a> {
    pub ast: &'a ast::Phase,
    pub def: DefinitionId,
    /// Some `go` leads to it.
    pub is_reached: bool,
}

impl<'a> Checker<'a> {
    pub(super) fn gesture_signature(
        &mut self,
        id: OtherId,
        ast: &'a ast::Gesture,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let kind = CompKind::Gesture {
            phase: CellId(0),
            phases: Vec::new(),
        };
        let names = TypeParams::from([]);
        let env = Env::module(module);
        let comp = self.new_comp(ast.name, module, Sort::Gesture, kind, env, names);
        let exported = self.is_exported(module, ast.name.name, Def::Other(id));
        let of = &mut self.program.comps[comp];
        of.exported = exported;
        of.blocks.push(Block {
            parent: None,
            params: Vec::new(),
            lets: Vec::new(),
            views: Vec::new(),
        });
        let first = Expr::new(
            ExprKind::Const(Const::Int(0)),
            TypeTable::INT,
            ast.name.span,
        );
        let phase = Cell {
            name: Symbol::new("phase"),
            ty: TypeTable::INT,
            kind: CellKind::State(Code::constant(first)),
            block: None,
            span: ast.name.span,
        };
        self.new_cell(comp, phase, CellInfo::done(module));
        let written = ast.members.iter().map(|member| Written {
            member,
            module,
            quiet: false,
        });
        self.comps[comp].def = Some(def);
        self.comps[comp].written = written.collect();
        self.comps[comp].phases = self.declare_phases(ast, def);
        let mut members = Members::default();
        let mut declared = Declared::default();
        self.declare_params(comp, &ast.params, def, &mut members, &mut declared);
        let declared = self.declare_others(comp, def, members, declared);
        ViewSig {
            sig: view_sig(ViewKind::Flat, ast.name.name, Vec::new(), declared.params),
            prop_defs: declared.prop_defs,
            cells: declared.cells,
            events: declared.events,
            def,
            target: ViewTarget::Gesture(comp),
        }
    }

    fn declare_phases(&mut self, ast: &'a ast::Gesture, parent: DefinitionId) -> Vec<Phase<'a>> {
        if ast.phases.is_empty() {
            self.report(
                Diagnostic::error(
                    "gesture.phase",
                    ast.name.span,
                    format!(
                        "`{}` has no phase, so it never reacts to anything",
                        ast.name.name
                    ),
                )
                .note("its handlers stand in a phase: `when idle { on pointer_down(p) { … } }`"),
            );
        }
        for (i, phase) in ast.phases.iter().enumerate() {
            let name = phase.name;
            let first = ast.phases[..i].iter().find(|p| p.name.name == name.name);
            if let Some(first) = first.filter(|_| name.name != Symbol::EMPTY) {
                self.report(
                    Diagnostic::error(
                        "gesture.phase",
                        name.span,
                        format!("`{}` already has a phase `{}`", ast.name.name, name.name),
                    )
                    .label(first.name.span, "the first one is here"),
                );
            }
        }
        let phases = ast.phases.iter().map(|phase| {
            let name = phase.name;
            let kind = DefinitionKind::Cell;
            Phase {
                ast: phase,
                def: self
                    .index
                    .define(name.name, kind, name.span, None, Some(parent)),
                is_reached: false,
            }
        });
        phases.collect()
    }

    /// Checks the handlers of all phases.
    pub(super) fn phases(&mut self, comp: CompId) {
        let count = self.comps[comp].phases.len();
        let handlers = (0..count).map(|i| {
            let ast = self.comps[comp].phases[i].ast;
            self.phase(comp, ast)
        });
        let handlers = handlers.collect();
        if let CompKind::Gesture { phases, .. } = &mut self.program.comps[comp].kind {
            *phases = handlers;
        }
        // A `go` in something that couldn't be read may lead there.
        if self.has_mistake(comp) {
            return;
        }
        let phases = self.comps[comp].phases.clone();
        for (i, phase) in phases.iter().enumerate().skip(1) {
            let name = phase.ast.name;
            let is_first = |p: &Phase<'_>| p.ast.name.name != name.name;
            if !phase.is_reached && phases[..i].iter().all(is_first) {
                let first = phases[0].ast.name.name;
                self.report(
                    Diagnostic::warning(
                        "gesture.unreachable",
                        name.span,
                        format!(
                            "no `go` leads to `{}`, so its handlers never run",
                            name.name
                        ),
                    )
                    .note(format!("the gesture starts in `{first}`, its first phase")),
                );
            }
        }
    }

    fn phase(&mut self, comp: CompId, ast: &'a ast::Phase) -> Vec<Handler> {
        let every = self.every(ViewKind::Flat);
        let mut found: Vec<Handler> = Vec::new();
        let mut names: Vec<Ident> = Vec::new();
        self.phase_here(&every, ast);
        for handler in &ast.handlers {
            let name = handler.event;
            if name.name == Symbol::EMPTY {
                continue;
            }
            let own = EVENTS.iter().any(|e| name.name == **e);
            let event = own.then(|| every.event(name.name)).flatten();
            let Some(event) = event.map(|i| &every.events[i]) else {
                let free = EVENTS.iter().copied();
                let is_free = |e: &&str| ast.handlers.iter().all(|h| h.event.name != **e);
                let free: Vec<&str> = free.filter(is_free).collect();
                self.no_event_of_phase(comp, name, every.event(name.name).is_some(), &free);
                continue;
            };
            self.index.refer(name.span, event.def);
            let same = ast.handlers.iter().filter(|h| h.event.name == name.name);
            let same: Vec<&'a ast::Handler> = same.collect();
            let last = same.iter().copied().find(|h| h.guard.is_none());
            let is_behind = |h: &ast::Handler| last.is_some_and(|l| l.span.start < h.span.start);
            let guarded = same.iter().copied();
            let guarded = guarded.filter(|h| h.guard.is_some() && !is_behind(h));
            let guarded: Vec<&'a ast::Handler> = guarded.collect();
            let handling = if goes_on(name.name) {
                if let Some(last) = last.filter(|_| handler.guard.is_some() && is_behind(handler)) {
                    self.report(Checker::never_asked("gesture.handler", handler, last));
                    continue;
                }
                // The first of them stands for all.
                let is_known = handler.guard.is_some() || !is_behind(handler);
                if is_known && names.iter().any(|n| n.name == name.name) {
                    continue;
                }
                Handling {
                    guarded: &guarded,
                    last,
                    is_asked: false,
                    command: None,
                }
            } else {
                self.guard_of_other(handler);
                self.no_types_here(handler);
                Handling {
                    last: Some(handler),
                    ..Handling::default()
                }
            };
            if let Some(first) = names.iter().find(|n| n.name == name.name) {
                self.report(
                    Diagnostic::error(
                        "gesture.handler",
                        name.span,
                        format!(
                            "the phase `{}` has a handler for `{}` already",
                            ast.name.name, name.name
                        ),
                    )
                    .label(first.span, "the first one is here")
                    .note("one handler can do both, one after the other"),
                );
                continue;
            }
            names.push(name);
            let func = self.phase_handler(comp, event, handling);
            let Some(event) = EventId::from_name(name.name.as_str()) else {
                continue;
            };
            found.push(Handler {
                event: HandlerEvent::Scene(event),
                func,
                span: handler.span,
            });
        }
        found
    }

    /// Notes the events that a phase can handle, for an editor that asks what could stand after `on`.
    fn phase_here(&mut self, every: &ViewSig, ast: &'a ast::Phase) {
        let mut handlers = ast.handlers.iter();
        let Some(asked) = handlers.find(|h| self.is_here(h.event.span)) else {
            return;
        };
        let events = every.events.iter();
        let events = events.filter(|event| EVENTS.iter().any(|name| event.sig.name == **name));
        let events: Vec<Parameter> = events
            .map(|event| Parameter {
                name: event.sig.name,
                ty: None,
                declared: self.index.definitions[event.def].span,
                definition: Some(event.def),
                is_optional: true,
                is_given: ast.handlers.iter().any(|h| h.event.name == event.sig.name),
            })
            .collect();
        self.call_here(Called {
            name: ast.name.span,
            parens: asked.span,
            params: Vec::new(),
            own_params: 0,
            own_events: events.len(),
            events,
            gives: None,
        });
    }

    /// Reports a handler for something that a phase doesn't hear of. `of_view` says that views do, and `free` has the events
    /// without a handler.
    fn no_event_of_phase(&mut self, comp: CompId, name: Ident, of_view: bool, free: &[&str]) {
        let text = name.name.as_str();
        let mut diagnostic = Diagnostic::error(
            "gesture.handler",
            name.span,
            format!("a phase can't handle `{text}`"),
        );
        let all: Vec<String> = EVENTS.iter().map(|e| format!("`{e}`")).collect();
        let (last, others) = all.split_last().expect("there are some");
        let of = self.comps[comp].name;
        let meant = match text {
            "down" | "press" | "touch_start" | "mouse_down" => Some("pointer_down"),
            "move" | "drag" | "touch_move" | "mouse_move" => Some("pointer_move"),
            "up" | "release" | "touch_end" | "mouse_up" => Some("pointer_up"),
            "cancel" | "touch_cancel" => Some("pointer_cancel"),
            "scroll" => Some("wheel"),
            "key_down" | "key_press" => Some("key"),
            _ => None,
        };
        let meant = meant.filter(|event| free.contains(event));
        let meant = meant.or_else(|| similar(text, free.iter().copied()));
        if let Some(better) = meant.filter(|_| !of_view) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if of_view {
            diagnostic = diagnostic.note(format!(
                "the view with the gesture can: `use {of}(…), on {text} => …`"
            ));
        }
        self.report(diagnostic.note(format!("it can handle {} and {last}", others.join(", "))));
    }

    /// The number of a phase, which some `go` names.
    pub fn reach_phase(&mut self, comp: CompId, name: Symbol) -> Option<(usize, DefinitionId)> {
        let phases = &mut self.comps[comp].phases;
        let found = phases.iter().position(|p| p.ast.name.name == name)?;
        phases[found].is_reached = true;
        Some((found, phases[found].def))
    }

    /// Reports a `go` to a phase that isn't there.
    pub fn unknown_phase(&mut self, comp: CompId, to: Ident) {
        let info = &self.comps[comp];
        let names: Vec<&str> = info
            .phases
            .iter()
            .map(|p| p.ast.name.name.as_str())
            .collect();
        let diagnostic = Diagnostic::error(
            "gesture.phase",
            to.span,
            format!("`{}` has no phase `{}`", info.name, to.name),
        );
        let diagnostic = match similar(to.name.as_str(), names.iter().copied()) {
            Some(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                to.span,
                better,
            ),
            None => diagnostic.note(format!(
                "it has {}",
                crate::text::list_of_names(names.iter())
            )),
        };
        self.report(diagnostic);
    }

    /// The word `when` of a phase.
    pub(super) fn word_of(&self, phase: &Phase<'_>) -> Option<Span> {
        let name = phase.ast.name.span;
        let text = &self.project.sources.file(name.file).text[..name.start as usize];
        let start = text.trim_end().strip_suffix("when")?.len() as u32;
        Some(Span::new(name.file, start, start + 4))
    }
}
