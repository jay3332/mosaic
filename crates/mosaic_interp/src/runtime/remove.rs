//! Removing instances, blocks and nodes.

use std::rc::Rc;

use mosaic_abi::EventId;

use super::Runtime;
use crate::instance::Scope;
use crate::task::{Body, Task};
use crate::views::{Item, NodeView, Shown, nodes_of, scopes_in};
use crate::{Trap, Value};

impl Runtime {
    /// Removes what some items show, from last to first, and takes their nodes out of the scene.
    pub(super) fn remove_items(&mut self, items: &[Item], window: u32) -> Result<(), Trap> {
        let mut nodes = Vec::new();
        nodes_of(items, &mut |node| nodes.push(node));
        for item in items.iter().rev() {
            self.remove_item(item, window)?;
        }
        let scene = self.scene_of(window);
        nodes.into_iter().for_each(|node| scene.remove(node));
        Ok(())
    }

    fn remove_item(&mut self, item: &Item, window: u32) -> Result<(), Trap> {
        match item {
            Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node)) => {
                // These are removed alone only if they are text or a box in place of something.
                self.forget_node(window, node);
                Ok(())
            }
            other => {
                let mut scopes = Vec::new();
                other.scopes(&mut |scope| scopes.push(scope.clone()));
                scopes
                    .iter()
                    .rev()
                    .try_for_each(|scope| self.remove_scope(scope))
            }
        }
    }

    /// Removes an instance or block instance with everything in it, except for the nodes of the scene.
    pub(super) fn remove_scope(&mut self, scope: &Rc<Scope>) -> Result<(), Trap> {
        if scope.gone.replace(true) {
            return Ok(());
        }
        if self.is_traced() && scope.inst.is_some() {
            self.trace_removed(scope);
        }
        for inner in scopes_in(scope).iter().rev() {
            self.remove_scope(inner)?;
        }
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.tasks.borrow().last().cloned();
                let Some(task) = last else { break };
                self.cancel(&task)?;
            }
        }
        let window = scope.inst().window;
        let mut nodes = Vec::new();
        let items = scope.contents.take();
        items.iter().for_each(|item| own_nodes(item, &mut nodes));
        for node in nodes.iter().rev() {
            // Whoever didn't hear that it is there doesn't hear that it is gone.
            if !node.is_fresh.get() && node.listens(EventId::Disappear) {
                self.tell(node, EventId::Disappear, &mut [])?;
            }
        }
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.mounted.borrow_mut().pop();
                let Some(task) = last else { break };
                self.run_kept(&task)?;
            }
            for service in inst.services.borrow().iter() {
                service
                    .1
                    .inst()
                    .users
                    .borrow_mut()
                    .retain(|user| !std::ptr::eq(user.as_ptr(), Rc::as_ptr(scope)));
            }
            self.removed.push(Rc::downgrade(scope));
        } else {
            scope.leave();
        }
        for node in nodes {
            self.forget_node(window, &node);
            node.sized.take();
        }
        Ok(())
    }

    /// Runs the `defer`s that a `mount` has left.
    pub(super) fn run_kept(&mut self, task: &Rc<Task>) -> Result<(), Trap> {
        match task.body.take() {
            Body::Defers(saved) => {
                self.stack.restore(saved, Some(task.clone()));
                self.run(&mut crate::context::Outside::Nothing)
            }
            _ => Ok(()),
        }
    }

    /// Calls the handlers of an event for a node.
    pub(super) fn tell(
        &mut self,
        node: &NodeView,
        event: EventId,
        args: &mut [Value],
    ) -> Result<(), Trap> {
        for (func, scope) in node.handlers(event) {
            let mut args = args.to_vec();
            self.call_func(func, scope.as_ref(), &mut args)?;
        }
        Ok(())
    }

    /// Forgets the scopes that were removed and that nobody can reach any more.
    pub(super) fn sweep_removed(&mut self) {
        if self.removed.len() > 2 * self.removed_before.max(64) {
            self.removed.retain(|scope| scope.strong_count() > 0);
            self.removed_before = self.removed.len();
        }
    }
}

/// The nodes directly in an instance or block, in tree order, but not those in scopes inside of it.
fn own_nodes(item: &Item, found: &mut Vec<Rc<NodeView>>) {
    if let Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node)) = item {
        found.push(node.clone());
        node.children
            .borrow()
            .iter()
            .for_each(|child| own_nodes(child, found));
    }
}
