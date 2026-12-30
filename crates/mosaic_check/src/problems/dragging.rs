//! What can only be done by dragging. Not everybody can hold a button and move at the same time, with a trembling hand or with their eyes.

use mosaic_abi::{EventId, NodeKind};
use mosaic_base::Diagnostic;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, CompKind, CompUse, Expr, ExprKind, FuncBody, FuncId, Handler, HandlerEvent, Node,
    Program, Ty, TyId, View,
};

use super::Look;
use crate::hash::Set;

/// Events that come with moving or by themselves, so that a handler for them is no other way to do something.
const NO_WAY: [EventId; 14] = [
    EventId::Drag,
    EventId::PointerMove,
    EventId::PointerCancel,
    EventId::Hover,
    EventId::Appear,
    EventId::Disappear,
    EventId::Resize,
    EventId::Scroll,
    EventId::Pull,
    EventId::Focus,
    EventId::Blur,
    EventId::SelectionChange,
    // They only offer a key to the commands, whose functions are found where they are made.
    EventId::Shortcut,
    EventId::HasShortcut,
];

/// Fields of a `Drag` that are also right for a press that doesn't move, as on a slider: it goes to where the press is.
const OF_PRESS: [&str; 3] = ["start", "position", "claimed"];

impl Look<'_> {
    /// Dragging that changes something of the component which nothing else in it changes. Only the component itself can change its state. What it
    /// tells others, or does with a service, may have other ways elsewhere.
    pub(super) fn only_dragged(&mut self) {
        let program = self.program;
        let mut all = Handlers {
            is_drawing: false,
            is_in_views: true,
            program,
            drags: Vec::new(),
            others: Vec::new(),
        };
        read::walk_component(&mut all, &program.comps[self.of]);
        if all.drags.is_empty() {
            return;
        }
        all.is_in_views = false;
        for func in &program.funcs {
            if func.owner.is_some_and(|(comp, _)| comp == self.of) {
                read::walk_func(&mut all, func);
            }
        }
        for (at, handler) in all.drags.iter().enumerate() {
            let changed = &program.funcs[handler.func].writes;
            // Generic components have copies, and what is made in a function can be found twice.
            let is_said = all.drags[..at].iter().any(|old| old.func == handler.func);
            if is_said || changed.is_empty() || !program.funcs[handler.func].needs.is_empty() {
                continue;
            }
            let has_way = all
                .others
                .iter()
                .any(|other| changed.intersects(&program.funcs[*other].writes));
            if has_way || Does::of(program, handler.func).is_more {
                continue;
            }
            self.found.push(
                Diagnostic::warning(
                    "access.only_drag",
                    handler.span,
                    "this can only be done by dragging, and not everybody can do that",
                )
                .note("let a press, a button or a key do the same"),
            );
        }
    }
}

/// The handlers of a component.
struct Handlers<'p> {
    program: &'p Program,
    /// What is looked at is something to draw on: a line can't be drawn without moving.
    is_drawing: bool,
    /// Functions that are made here belong to a command, or to somebody else who runs them.
    is_in_views: bool,
    drags: Vec<Handler>,
    others: Vec<FuncId>,
}

impl Handlers<'_> {
    fn is_drawing(&self, comp: CompId) -> bool {
        matches!(self.program.comps[comp].kind, CompKind::Draw(_))
    }

    /// Whether a drawing is right inside of a view.
    fn has_drawing(&self, views: &[View]) -> bool {
        views.iter().any(|view| match view {
            View::Node(node) => node.kind == NodeKind::Canvas || self.has_drawing(&node.children),
            View::Comp(usage) => self.is_drawing(usage.comp),
            _ => false,
        })
    }
}

impl Visitor for Handlers<'_> {
    fn node(&mut self, block: mosaic_ir::BlockId, node: &Node) {
        let is_drawing = node.kind == NodeKind::Canvas
            || self.has_drawing(&node.children)
            || node
                .comp
                .as_ref()
                .is_some_and(|of| self.is_drawing(of.comp));
        let outer = std::mem::replace(&mut self.is_drawing, is_drawing);
        node.handlers.iter().for_each(|on| self.handler(on));
        self.is_drawing = outer;
        node.children.iter().for_each(|view| self.view(block, view));
        if let Some(usage) = &node.comp {
            self.comp_use(usage);
        }
        for attr in &node.attrs {
            self.attr(attr);
        }
        for gesture in &node.gestures {
            self.comp_use(gesture);
        }
    }

    fn comp_use(&mut self, usage: &CompUse) {
        let is_drawing = self.is_drawing(usage.comp);
        let outer = std::mem::replace(&mut self.is_drawing, is_drawing);
        read::walk_comp_use(self, usage);
        self.is_drawing = outer;
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Closure(func, _) = e.kind
            && self.is_in_views
        {
            self.others.push(func);
        }
        read::walk_expr(self, e);
    }

    fn handler(&mut self, handler: &Handler) {
        match handler.event {
            HandlerEvent::Scene(EventId::Drag) if self.is_drawing => {}
            HandlerEvent::Scene(EventId::Drag) => self.drags.push(handler.clone()),
            HandlerEvent::Scene(event) if NO_WAY.contains(&event) => {}
            _ => self.others.push(handler.func),
        }
    }
}

/// What a handler does besides changing the state around it.
pub(super) struct Does<'p> {
    program: &'p Program,
    seen: Set<FuncId>,
    /// It tells others, or does something for a press that doesn't move.
    pub is_more: bool,
}

impl<'p> Does<'p> {
    pub fn of(program: &'p Program, func: FuncId) -> Self {
        let mut does = Self {
            program,
            seen: Set::default(),
            is_more: false,
        };
        does.func_id(&func, None);
        does
    }
}

impl Visitor for Does<'_> {
    fn expr(&mut self, e: &Expr) {
        self.is_more |= match &e.kind {
            ExprKind::Emit(..) => true,
            // A function that somebody has given to the component.
            ExprKind::CallValue(value, _) => matches!(value.kind, ExprKind::Cell(_)),
            ExprKind::Field(of, field) => match self.program.types.get(of.ty) {
                Ty::Struct(id, _) => {
                    let of = &self.program.structs[*id];
                    let name = of.fields.get(*field as usize).map(|field| field.name);
                    of.name.as_str() == "Drag"
                        && name.is_some_and(|name| OF_PRESS.contains(&name.as_str()))
                }
                _ => false,
            },
            _ => false,
        };
        read::walk_expr(self, e);
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        let program = self.program;
        if self.seen.insert(*id)
            && let FuncBody::Expr(body) = &program.funcs[*id].body
        {
            self.expr(body);
        }
    }
}
