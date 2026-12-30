//! Events that a component never sends: nobody has to hear them, so what a program would do then isn't needed either.

use mosaic_base::{BitSet, IndexVec};

use crate::{
    CompId, CompKind, CompUse, Component, Expr, ExprKind, Func, HandlerEvent, Program,
    visit::{Visitor, VisitorMut, read, write},
};

/// Leaves out the handlers of such events.
pub(super) fn leave_unsent(program: &mut Program) {
    let mut sent = Sent {
        events: program.comps.iter().map(|_| BitSet::new()).collect(),
        inside: None,
        next: 0,
    };
    read::walk_program(&mut sent, program);
    let mut events = sent.events;
    for (comp, events) in program.comps.iter_mut().zip(events.iter_mut()) {
        // The others can have events from what runs the program.
        let is_view = matches!(comp.kind, CompKind::View);
        for (i, event) in comp.events.iter_mut().enumerate() {
            if !is_view {
                events.insert(i);
            }
            event.optional |= !events.contains(i);
        }
    }
    write::walk_program(&mut Leave(&events), program);
}

/// The events that each component sends.
struct Sent {
    events: IndexVec<CompId, BitSet>,
    /// The component whose code this is.
    inside: Option<CompId>,
    next: u32,
}

impl Visitor for Sent {
    fn expr(&mut self, e: &Expr) {
        if let (ExprKind::Emit(event, _), Some(comp)) = (&e.kind, self.inside) {
            self.events[comp].insert(*event as usize);
        }
        read::walk_expr(self, e);
    }
    fn component(&mut self, comp: &Component) {
        self.inside = Some(CompId(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.inside = None;
    }
    fn func(&mut self, func: &Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.inside = None;
    }
}

struct Leave<'a>(&'a IndexVec<CompId, BitSet>);

impl VisitorMut for Leave<'_> {
    fn comp_use(&mut self, usage: &mut CompUse) {
        let sent = &self.0[usage.comp];
        usage.handlers.retain(|handler| match handler.event {
            HandlerEvent::Comp(event) => sent.contains(event as usize),
            HandlerEvent::Scene(_) => true,
        });
        write::walk_comp_use(self, usage);
    }
}
