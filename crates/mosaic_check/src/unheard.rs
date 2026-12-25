//! Events that a component sends when it is removed already, so that nobody hears them.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::Visitor;
use mosaic_ir::visit::read::walk_expr;
use mosaic_ir::{
    CompId, Expr, ExprKind, FuncBody, FuncId, Handler, HandlerEvent, StmtKind, View,
};

use crate::checker::Checker;

/// How many components may only show another one.
const DEPTH: u32 = 8;

/// Finds the events that a piece of code sends itself. Functions that it makes have their own code.
struct Sent(Vec<(u32, Span)>);

impl Visitor for Sent {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Emit(event, _) = &e.kind {
            self.0.push((*event, e.span));
        }
        walk_expr(self, e);
    }
}

fn sent(e: &Expr) -> Vec<(u32, Span)> {
    let mut found = Sent(Vec::new());
    found.expr(e);
    found.0
}

impl Checker<'_> {
    /// Warns about events in a `defer` of a `mount`, and in a handler of `disappear` for a view that only goes away with its
    /// component.
    pub fn unheard_events(&mut self) {
        for id in self.program.comps.indices() {
            if self.program.comps[id].events.is_empty() {
                continue;
            }
            let mut found = Vec::new();
            for mount in &self.program.comps[id].mounts {
                // Those in inner blocks run at the end of their block.
                let FuncBody::Expr(code) = &self.program.funcs[*mount].body else {
                    continue;
                };
                let ExprKind::Block(stmts, _) = &code.kind else {
                    continue;
                };
                for stmt in stmts {
                    if let StmtKind::Defer(e) = &stmt.kind {
                        found.extend(sent(e));
                    }
                }
            }
            if let Some(root) = self.program.comps[id].blocks.raw.first() {
                self.unheard_in(&root.views, id, &mut found);
            }
            for (event, span) in found {
                let of = &self.program.comps[id];
                let name = of.events[event as usize].name;
                let diagnostic = Diagnostic::warning(
                    "event.unheard",
                    span,
                    format!(
                        "nobody hears `{name}`: when this runs, the `{}` is removed already",
                        of.name
                    ),
                )
                .note("a service still hears what it is told here, and so does a function that the parent gives as a property");
                self.report(diagnostic);
            }
        }
    }

    /// Those in views that stay as long as their component.
    fn unheard_in(&self, views: &[View], of: CompId, found: &mut Vec<(u32, Span)>) {
        for view in views {
            match view {
                View::Node(node) => {
                    self.unheard_of(&node.handlers, found);
                    self.unheard_in(&node.children, of, found);
                }
                View::Comp(used) if self.keeps_its_root(used.comp, DEPTH) => {
                    self.unheard_of(&used.outer_handlers, found);
                }
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    let body = &self.program.comps[of].blocks[*body];
                    self.unheard_in(&body.views, of, found);
                }
                _ => {}
            }
        }
    }

    fn unheard_of(&self, handlers: &[Handler], found: &mut Vec<(u32, Span)>) {
        let is_last = |h: &&Handler| h.event == HandlerEvent::Scene(EventId::Disappear);
        for handler in handlers.iter().filter(is_last) {
            found.extend(self.sent_by(handler.func));
        }
    }

    fn sent_by(&self, func: FuncId) -> Vec<(u32, Span)> {
        match &self.program.funcs[func].body {
            FuncBody::Expr(code) => sent(code),
            _ => Vec::new(),
        }
    }

    /// Whether the root view of a component is the same one as long as the component is there.
    fn keeps_its_root(&self, comp: CompId, depth: u32) -> bool {
        let root = self.program.comps[comp].blocks.raw.first();
        match root.map(|block| &block.views[..]) {
            Some([View::Node(_)]) => true,
            Some([View::Comp(used)]) => depth > 0 && self.keeps_its_root(used.comp, depth - 1),
            _ => false,
        }
    }
}
