//! Views that wait for a key to be let go that they never use.

use mosaic_abi::EventId;
use mosaic_base::Diagnostic;
use mosaic_ir::{CompKind, CompUse, Handler, HandlerEvent, Node, View};

use super::Look;
use super::around::listens;

impl Look<'_> {
    pub(super) fn waits_for_key(&mut self, node: &Node) {
        if !self.uses_keys(&node.handlers, &node.gestures) {
            self.never_let_go(&node.handlers);
        }
    }

    pub(super) fn waits_for_key_of(&mut self, usage: &CompUse) {
        if listens(&usage.outer_handlers, EventId::KeyUp) && !self.can_use_keys(usage) {
            self.never_let_go(&usage.outer_handlers);
        }
    }

    fn never_let_go(&mut self, handlers: &[Handler]) {
        let is_wanted = |on: &&Handler| on.event == HandlerEvent::Scene(EventId::KeyUp);
        let Some(handler) = handlers.iter().find(is_wanted) else {
            return;
        };
        self.found.push(
            Diagnostic::warning(
                "key_up.unused",
                handler.span,
                "this never runs, because the view has no `on key`",
            )
            .note("only the view that used the key hears when it is let go"),
        );
    }

    /// Whether a view hears keys, itself or by a gesture.
    fn uses_keys(&self, handlers: &[Handler], gestures: &[CompUse]) -> bool {
        listens(handlers, EventId::Key)
            || gestures.iter().any(|gesture| {
                let CompKind::Gesture { phases, .. } = &self.program.comps[gesture.comp].kind
                else {
                    return false;
                };
                phases.iter().any(|phase| listens(phase, EventId::Key))
            })
    }

    /// The same for the outermost view of a component, which has the handlers of the component beside those that it is given.
    fn can_use_keys(&self, usage: &CompUse) -> bool {
        if self.uses_keys(&usage.outer_handlers, &usage.outer_gestures) {
            return true;
        }
        let root = self.program.comps[usage.comp].blocks.iter().next();
        match root.map(|block| &block.views[..]) {
            Some([View::Node(node)]) => self.uses_keys(&node.handlers, &node.gestures),
            Some([View::Comp(inner)]) if inner.comp != usage.comp => self.can_use_keys(inner),
            // It depends on something which one it is.
            _ => true,
        }
    }
}
