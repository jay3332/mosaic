//! Removing instances, blocks and nodes.

use std::rc::Rc;

use mosaic_abi::EventId;

use super::Runtime;
use crate::instance::{Outdated, Scope};
use crate::task::{Body, Task};
use crate::views::{Item, NodeView, Shown, add_scopes_in, nodes_of};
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
        let before = self.going.0.len();
        add_scopes_in(scope, &mut self.going.0);
        while self.going.0.len() > before
            && let Some(inner) = self.going.0.pop()
        {
            if let Err(trap) = self.remove_scope(&inner) {
                self.going.0.truncate(before);
                return Err(trap);
            }
        }
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.tasks.borrow().last().cloned();
                let Some(task) = last else { break };
                self.cancel(&task)?;
            }
        }
        let window = scope.inst().window;
        let items = scope.contents.take();
        let first = self.going.1.len();
        items
            .iter()
            .for_each(|item| own_nodes(item, &mut self.going.1));
        let result = self.remove_nodes(scope, first, window);
        self.going.1.truncate(first);
        result
    }

    /// The second half of this, for the nodes from the one at `first` on that were found in the scope.
    fn remove_nodes(&mut self, scope: &Rc<Scope>, first: usize, window: u32) -> Result<(), Trap> {
        for at in (first..self.going.1.len()).rev() {
            let node = &self.going.1[at];
            // Whoever didn't hear that it is there doesn't hear that it is gone.
            if !node.is_fresh.get() && node.listens(EventId::Disappear) {
                let node = node.clone();
                self.tell(&node, EventId::Disappear, &mut [])?;
            }
        }
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.mounted.borrow_mut().pop();
                let Some(task) = last else { break };
                self.run_kept(&task)?;
            }
            // What ran for these belongs to the instance, which would keep itself.
            inst.watches.take();
            for load in inst.loads.take() {
                if let Outdated::Since(number) = load.outdated {
                    self.timers.remove(number);
                }
            }
        } else {
            scope.leave();
        }
        self.removed.push(Rc::downgrade(scope));
        for at in first..self.going.1.len() {
            let node = self.going.1[at].clone();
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
