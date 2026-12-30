//! Removing instances, blocks and nodes.
//!
//! What is removed is gone at once, and code of the program runs because of it only when the views are up to date: the ends of tasks, handlers
//! of `disappear`, and what `mount`s have left. So nothing changes while views are updated.

use std::rc::Rc;

use mosaic_abi::EventId;
use mosaic_scene::NodeId;

use super::Runtime;
use super::theme::InForce;
use crate::instance::{Level, Outdated, Scope};
use crate::plan::{LayerPlan, SlotValue};
use crate::task::{Body, Task};
use crate::views::{Item, NodeView, Root, Shown, add_scopes_in, nodes_of, scopes_in};
use crate::{Code, Trap, Value};

/// Something that was removed and whose code hasn't run yet.
pub(crate) struct Removed {
    scope: Rc<Scope>,
    /// The nodes in it that listen to `disappear`, from last to first.
    hearing: Vec<Rc<NodeView>>,
}

impl Runtime {
    /// Removes what some items show while the program goes on without it. How it leaves depends on what is so now.
    pub(super) fn let_go(&mut self, items: &[Item], window: u32) -> Result<(), Trap> {
        let theme = std::mem::take(&mut self.theme_now);
        let done = items
            .iter()
            .try_for_each(|item| self.exits_again(item, None, window));
        self.theme_now = theme;
        done?;
        self.remove_items(items, window);
        Ok(())
    }

    /// Works out once more how each view in an item goes away. `level` is that of what the item is in, if that isn't the one of its block.
    fn exits_again(
        &mut self,
        item: &Item,
        level: Option<&Rc<Level>>,
        window: u32,
    ) -> Result<(), Trap> {
        if let Item::Node(node) = item {
            let level = node.level.as_ref().or(level);
            if let Some(plan) = &node.plan {
                let here = level.unwrap_or(&node.scope.level);
                self.theme_now = InForce::on(here);
                self.layer_exits(node.id, 0, &plan.layer, Some(&node.scope), None, window)?;
                for root in node.root.iter().flat_map(|root| root.chain()) {
                    if let Some(outer) = root.outer() {
                        let (layer, site) = (root.layer.get(), root.site.as_ref());
                        if let Some(instance) = root.instance.borrow().upgrade() {
                            self.theme_now = InForce::on(&instance.level);
                        }
                        self.layer_exits(node.id, layer, outer, site, Some(root), window)?;
                    }
                }
            }
            let children = node.children.borrow();
            return children
                .iter()
                .try_for_each(|child| self.exits_again(child, level, window));
        }
        let mut scopes = Vec::new();
        item.scopes(&mut |scope| scopes.push(scope.clone()));
        for scope in scopes {
            let items = scope.contents.borrow();
            items
                .iter()
                .try_for_each(|item| self.exits_again(item, None, window))?;
        }
        Ok(())
    }

    fn layer_exits(
        &mut self,
        node: NodeId,
        layer: u8,
        plan: &LayerPlan,
        scope: Option<&Rc<Scope>>,
        root: Option<&Rc<Root>>,
        window: u32,
    ) -> Result<(), Trap> {
        for slot in plan.slots.iter().filter(|slot| slot.leaves) {
            if let SlotValue::Code(part) = &slot.source {
                // What was true while the view was there may no longer be. If the code stops, the value from before counts. But whoever looks for
                // mistakes of the checker has to hear of one here too.
                let value = match self.run_part(part, scope, root) {
                    Ok(value) => value,
                    Err(trap) if matches!(trap.code(), Code::Interrupted | Code::Unsupported) => {
                        return Err(trap);
                    }
                    Err(_) => continue,
                };
                self.set_slot(window, node, layer, slot, &value, scope)?;
            }
        }
        Ok(())
    }

    /// Removes what some items show, from last to first, and takes their nodes out of the scene.
    pub(super) fn remove_items(&mut self, items: &[Item], window: u32) {
        let mut nodes = Vec::new();
        nodes_of(items, &mut |node| nodes.push(node));
        for item in items.iter().rev() {
            self.remove_item(item, window);
        }
        let scene = self.scene_of(window);
        nodes.into_iter().for_each(|node| scene.remove(node));
    }

    fn remove_item(&mut self, item: &Item, window: u32) {
        match item {
            Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node)) => {
                // These are removed alone only if they are text or a box in place of something.
                self.forget_node(window, node);
            }
            other => {
                let mut scopes = Vec::new();
                other.scopes(&mut |scope| scopes.push(scope.clone()));
                for scope in scopes.iter().rev() {
                    self.remove_scope(scope);
                }
            }
        }
    }

    /// Removes an instance or block instance with everything in it, except for the nodes of the scene.
    pub(super) fn remove_scope(&mut self, scope: &Rc<Scope>) {
        if scope.gone.replace(true) {
            return;
        }
        if self.is_traced() && scope.inst.is_some() {
            self.trace_removed(scope);
        }
        let before = self.going.0.len();
        add_scopes_in(scope, &mut self.going.0);
        while self.going.0.len() > before
            && let Some(inner) = self.going.0.pop()
        {
            self.remove_scope(&inner);
        }
        let window = scope.inst().window;
        let items = scope.contents.take();
        let first = self.going.1.len();
        items
            .iter()
            .for_each(|item| own_nodes(item, &mut self.going.1));
        let hearing = heard(&self.going.1[first..]);
        let mut has_code = !hearing.is_empty();
        if let Some(inst) = &scope.inst {
            has_code |= !inst.tasks.borrow().is_empty() || !inst.mounted.borrow().is_empty();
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
        while self.going.1.len() > first
            && let Some(node) = self.going.1.pop()
        {
            self.forget_node(window, &node);
            node.sized.take();
            node.asking.take();
        }
        if has_code {
            let scope = scope.clone();
            self.ending.push_back(Removed { scope, hearing });
        }
    }

    /// Runs the code of what was removed, in the order in which it was removed. False if there is none.
    pub(super) fn end_removed(&mut self) -> Result<bool, Trap> {
        let mut has_run = false;
        while let Some(removed) = self.ending.pop_front() {
            has_run = true;
            self.end_scope(removed)?;
        }
        Ok(has_run)
    }

    fn end_scope(&mut self, Removed { scope, hearing }: Removed) -> Result<(), Trap> {
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.tasks.borrow().last().cloned();
                let Some(task) = last else { break };
                let ended = self.cancel(&task);
                self.has_ended(ended)?;
            }
        }
        for node in hearing {
            let heard = self.tell(&node, EventId::Disappear, &mut []);
            self.has_ended(heard)?;
        }
        if let Some(inst) = &scope.inst {
            loop {
                let last = inst.mounted.borrow_mut().pop();
                let Some(task) = last else { break };
                let ended = self.run_kept(&task);
                self.has_ended(ended)?;
            }
        }
        Ok(())
    }

    /// Ends all code as if everything was removed, though the instances stay.
    pub(super) fn end_scopes(&mut self) -> Result<(), Trap> {
        let mut gone = Vec::new();
        let ended = self.end_tops(&mut gone);
        gone.iter().for_each(|scope| scope.gone.set(false));
        ended
    }

    fn end_tops(&mut self, gone: &mut Vec<Rc<Scope>>) -> Result<(), Trap> {
        self.end_removed()?;
        // The windows come first, from last to first. The services are still there for them.
        for top in self.tops().iter().rev() {
            let first = gone.len();
            add_inner_first(top, gone);
            gone[first..].iter().for_each(|scope| scope.gone.set(true));
            for scope in &gone[first..] {
                let mut nodes = Vec::new();
                let items = scope.contents.borrow();
                items.iter().for_each(|item| own_nodes(item, &mut nodes));
                drop(items);
                let (scope, hearing) = (scope.clone(), heard(&nodes));
                self.end_scope(Removed { scope, hearing })?;
            }
        }
        while let Some(task) = self.loose.pop() {
            let ended = self.cancel(&task);
            self.has_ended(ended)?;
        }
        Ok(())
    }

    /// How the last code of something has ended. While all code ends, a stop is only noted, because the others have to end too.
    pub(super) fn has_ended(&mut self, ended: Result<(), Trap>) -> Result<(), Trap> {
        match (ended, &mut self.stops) {
            (Err(trap), Some(stops)) if trap.code() != Code::Interrupted => {
                stops.push(trap);
                Ok(())
            }
            (ended, _) => ended,
        }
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
            self.begin_handler(func);
            let mut args = args.to_vec();
            self.call_func(func, scope.as_ref(), &mut args)?;
        }
        Ok(())
    }
}

/// Those of some nodes that listen to `disappear`, from last to first. Whoever didn't hear that it is there doesn't hear that it is gone.
fn heard(nodes: &[Rc<NodeView>]) -> Vec<Rc<NodeView>> {
    let nodes = nodes.iter().rev();
    nodes
        .filter(|node| !node.is_fresh.get() && node.listens(EventId::Disappear))
        .cloned()
        .collect()
}

/// An instance or block with everything in it, in the order in which it would be removed.
fn add_inner_first(scope: &Rc<Scope>, found: &mut Vec<Rc<Scope>>) {
    if scope.gone.get() {
        return;
    }
    for inner in scopes_in(scope).iter().rev() {
        add_inner_first(inner, found);
    }
    found.push(scope.clone());
}

/// The nodes directly in an instance or block, in tree order, but not those in scopes inside of it.
pub(super) fn own_nodes(item: &Item, found: &mut Vec<Rc<NodeView>>) {
    if let Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node)) = item {
        found.push(node.clone());
        node.children
            .borrow()
            .iter()
            .for_each(|child| own_nodes(child, found));
    }
}
