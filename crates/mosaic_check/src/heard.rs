//! Whether somebody handles an optional event: `if back != none { … }`.
//!
//! A component that asks gets one more property, which is `false` unless a call says something else. In the end, every call that
//! handles the event gives it `true`. A handler that only sends an optional event of the component around it, as
//! `on back => back()` does, counts if somebody handles that one.

use mosaic_base::Symbol;
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    Cell, CellId, CellKind, Code, CompId, CompUse, Const, Expr, ExprKind, FuncBody, FuncId,
    HandlerEvent, Prop, StmtKind, TypeTable,
};

use crate::checker::Checker;
use crate::comps::CellInfo;
use crate::hash::Map;

/// The properties for events that somebody asks about, by the component and the number of the event.
pub(crate) type Heard = Map<(CompId, u32), CellId>;

impl Checker<'_> {
    /// The cell that says whether somebody handles an optional event, made when it is first asked for.
    pub fn heard_cell(&mut self, comp: CompId, event: u32) -> CellId {
        if let Some(cell) = self.heard.get(&(comp, event)) {
            return *cell;
        }
        let of = &self.program.comps[comp].events[event as usize];
        let (name, span) = (Symbol::new(&format!("{}.handled", of.name)), of.span);
        let cell = Cell {
            name,
            ty: TypeTable::BOOL,
            kind: CellKind::Prop,
            block: None,
            span,
        };
        let cell = self.new_cell(comp, cell, CellInfo::done(self.comps[comp].module));
        let no = Expr::new(
            ExprKind::Const(Const::Bool(false)),
            TypeTable::BOOL,
            span,
        );
        self.program.comps[comp].props.push(Prop {
            cell,
            default: Some(Code::constant(no)),
        });
        self.heard.insert((comp, event), cell);
        cell
    }

    /// Lets every call say which events it handles. Has to run before copies of components are made.
    pub fn tell_handled(&mut self) {
        if self.heard.is_empty() {
            return;
        }
        let mut calls = Calls::default();
        for (id, comp) in self.program.comps.iter_enumerated() {
            calls.caller = Some(id);
            read::walk_component(&mut calls, comp);
        }
        for (id, func) in self.program.funcs.iter_enumerated() {
            calls.caller = func.owner.map(|(comp, _)| comp);
            read::walk_func(&mut calls, func);
            if let FuncBody::Expr(code) = &func.body
                && let Some(event) = only_sends(code)
            {
                calls.sends.insert(id, event);
            }
        }
        let originals = self.program.comps.indices();
        let originals: Vec<CompId> = originals
            .map(|id| self.comps[id].copy_of.unwrap_or(id))
            .collect();

        // Whoever hands on an event that is asked about has to know about its own one.
        loop {
            let before = self.heard.len();
            for (caller, comp, handled) in &calls.found {
                let of = originals[comp.0 as usize];
                for (event, func) in handled {
                    if let Some(sent) = calls.sends.get(func)
                        && let Some(caller) = *caller
                        && self.heard.contains_key(&(of, *event))
                        && self.program.comps[caller].events[*sent as usize].optional
                    {
                        self.heard_cell(caller, *sent);
                    }
                }
            }
            if self.heard.len() == before {
                break;
            }
        }

        let mut teller = Teller {
            caller: None,
            heard: &self.heard,
            sends: &calls.sends,
            originals: &originals,
        };
        for id in self.program.comps.indices() {
            teller.caller = Some(id);
            write::walk_component(&mut teller, &mut self.program.comps[id]);
        }
        for id in self.program.funcs.indices() {
            let func = &mut self.program.funcs[id];
            teller.caller = func.owner.map(|(comp, _)| comp);
            write::walk_func(&mut teller, func);
        }
    }
}

/// The event that a handler sends, if it does nothing else.
fn only_sends(code: &Expr) -> Option<u32> {
    match &code.kind {
        ExprKind::Emit(event, _) => Some(*event),
        ExprKind::Block(stmts, last) => match (&stmts[..], last) {
            ([], Some(last)) => only_sends(last),
            ([only], None) => match &only.kind {
                StmtKind::Expr(e) => only_sends(e),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Finds all calls of components that handle events.
#[derive(Default)]
struct Calls {
    /// The component around the code.
    caller: Option<CompId>,
    /// The caller, what is called, and its events with their handlers.
    found: Vec<(Option<CompId>, CompId, Vec<(u32, FuncId)>)>,
    /// Handlers that only send an event of the component around them.
    sends: Map<FuncId, u32>,
}

impl Visitor for Calls {
    fn comp_use(&mut self, usage: &CompUse) {
        let handled: Vec<_> = handled(usage).collect();
        if !handled.is_empty() {
            self.found.push((self.caller, usage.comp, handled));
        }
        read::walk_comp_use(self, usage);
    }
}

fn handled(usage: &CompUse) -> impl Iterator<Item = (u32, FuncId)> {
    usage.handlers.iter().filter_map(|h| match h.event {
        HandlerEvent::Comp(event) => Some((event, h.func)),
        HandlerEvent::Scene(_) => None,
    })
}

/// Gives the additional properties their values.
struct Teller<'h> {
    caller: Option<CompId>,
    heard: &'h Heard,
    sends: &'h Map<FuncId, u32>,
    /// The component that each one is a copy of, or itself.
    originals: &'h [CompId],
}

impl VisitorMut for Teller<'_> {
    fn comp_use(&mut self, usage: &mut CompUse) {
        let of = self.originals[usage.comp.0 as usize];
        let mut told = Vec::new();
        for (event, func) in handled(usage) {
            let Some(cell) = self.heard.get(&(of, event)) else {
                continue;
            };
            let own = self.caller.zip(self.sends.get(&func).copied());
            let kind = match own.and_then(|own| self.heard.get(&own)) {
                Some(own) => ExprKind::Cell(*own),
                None => ExprKind::Const(Const::Bool(true)),
            };
            let value = Expr::new(kind, TypeTable::BOOL, usage.span);
            told.push((*cell, Code::constant(value)));
        }
        usage.props.extend(told);
        write::walk_comp_use(self, usage);
    }
}
