//! Updating views: one walk over the tree, each thing before what is in it.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_ir::CellId;
use mosaic_scene::NodeId;

use super::Runtime;
use super::items::Spread;
use super::theme::InForce;
use crate::instance::{Due, Flags, GIVEN, Scope};
use crate::plan::{LayerPlan, NodePlan, Part, Quick, UsePlan, ViewPlan};
use crate::value::identical;
use crate::views::{Item, Made, NodeView, Place, Root, Shown, nodes_of};
use crate::{Trap, Value};

/// What makes the code of a call run again.
#[derive(Clone, Copy)]
pub(super) enum Again<'a> {
    /// Something that it reads has changed.
    Due,
    /// A function gave the view again, with other values.
    Given(&'a Made, &'a Made),
}

impl Runtime {
    /// Updates everything that has a flag.
    pub(super) fn update_all(&mut self) -> Result<(), Trap> {
        self.pass = self.pass.wrapping_add(1);
        let mut at = 0;
        while let Some(service) = self.services.get(at).cloned() {
            self.update(
                &service,
                &Place::inside(&service.level, service.inst().window),
            )?;
            at += 1;
        }
        for window in 0..self.windows.len() {
            let Some(top) = self.windows[window].top.clone() else {
                continue;
            };
            let place = Place {
                root: top.inst().root.clone(),
                ..Place::inside(&top.level, window as u32)
            };
            self.update(&top, &place)?;
            if place.moved.get() {
                let root = self.windows[window].scene.root();
                self.order(window as u32, root, &top.contents.borrow());
            }
        }
        Ok(())
    }

    /// Updates an instance or block instance and what is in it.
    pub(super) fn update(&mut self, scope: &Rc<Scope>, place: &Place) -> Result<(), Trap> {
        if scope.made.get() == self.pass {
            // What is made on the way isn't gone through.
            return Ok(());
        }
        if scope.flags.get().has(Flags::BEGIN) {
            self.begin(scope)?;
        }
        let flags = scope.flags.get();
        if !flags.has(Flags::VIEWS_IN.and(Flags::DUE)) {
            return Ok(());
        }
        self.go_deeper()?;
        let plan = scope.plan.clone();
        let Some(block) = plan.blocks.get(scope.block) else {
            scope.clear(Flags::VIEWS_IN.and(Flags::DUE));
            return Ok(());
        };
        if flags.has(Flags::DUE) {
            for kept in &block.kept {
                if self.is_due(scope, kept.value.at)? {
                    self.work()?;
                    let value = self.run_let(kept, scope)?;
                    self.rebind(scope, [(kept.index, value)]);
                }
            }
        }
        // Another value of a `let` can be news for what is in here.
        let flags = scope.flags.get();
        scope.clear(Flags::VIEWS_IN.and(Flags::DUE));
        let mut items = scope.contents.take();
        let mut result = Ok(());
        let due = flags.has(Flags::DUE);
        for (at, view) in block.views.iter().enumerate() {
            result = self.update_next(view, &mut items[at..], scope, place, due);
            if result.is_err() {
                break;
            }
        }
        if scope.flags.get().has(Flags::VIEWS_IN) {
            // Is that about something behind the walk, or was it done on the way?
            let mut left = false;
            let wanted = Flags::BEGIN.and(Flags::VIEWS_IN).and(Flags::DUE);
            items
                .iter()
                .for_each(|item| item.scopes(&mut |inner| left |= inner.flags.get().has(wanted)));
            if !left {
                scope.clear(Flags::VIEWS_IN);
            }
        }
        scope.contents.replace(items);
        result
    }

    /// Notes which code of an instance is out of date. Only this runs in the pass.
    fn begin(&mut self, instance: &Rc<Scope>) -> Result<(), Trap> {
        instance.clear(Flags::BEGIN);
        let inst = instance.inst();
        for block in inst.dirty.take() {
            block.clear(Flags::VIEWS);
            if block.gone.get() {
                continue;
            }
            let Some(plan) = block.plan.blocks.get(block.block) else {
                continue;
            };
            let mut due = inst.is_sized.get() && block.flags.get().has(Flags::WAITS);
            for (ran, reaction) in block.ran.iter().zip(&plan.reactions) {
                // What has never run waits for the size, or it didn't have to.
                if ran.due.get() == Due::No
                    && ran.seen.get() != 0
                    && self.any_since(&block, &reaction.deps, ran.seen.get())
                {
                    if self.has_changed(&block, &reaction.deps, ran.seen.get())? {
                        ran.due.set(Due::Yes);
                        due = true;
                    } else {
                        ran.seen.set(self.now.now());
                    }
                }
            }
            if due {
                block.flag(Flags::DUE);
            }
        }
        if let Some((_, deps)) = &instance.plan.look
            && self.any_since(instance, deps, inst.looked.get())
        {
            inst.looked.set(self.now.now());
            if let Some(node) = inst.root.as_ref().and_then(|root| root.node.get()) {
                self.scene_of(inst.window).redraw(node);
            }
        }
        Ok(())
    }

    /// Updates the first of some views that are next to each other.
    fn update_next(
        &mut self,
        view: &ViewPlan,
        items: &mut [Item],
        scope: &Rc<Scope>,
        place: &Place,
        due: bool,
    ) -> Result<(), Trap> {
        let Some((item, rest)) = items.split_first_mut() else {
            return Ok(());
        };
        let has_moved = place.moved.replace(false);
        self.update_item(view, item, scope, place, due)?;
        if place.moved.get() {
            self.put_before(item, rest, place.window);
        } else {
            place.moved.set(has_moved);
        }
        Ok(())
    }

    /// Puts what is new in a view in front of the views after it. Those can still go in the same walk, and one that shows how it leaves is behind
    /// what is new then, as in the source. [`order`](Self::order) would only see what stays.
    fn put_before(&mut self, item: &Item, rest: &[Item], window: u32) {
        let mut next = None;
        for item in rest {
            item.nodes(&mut |node| next = next.or(Some(node)));
            if next.is_some() {
                break;
            }
        }
        let scene = self.scene_of(window);
        let Some((mut next, parent)) = next.and_then(|node| Some((node, scene.parent(node)?)))
        else {
            return;
        };
        let mut nodes = Vec::new();
        item.nodes(&mut |node| nodes.push(node));
        for node in nodes.into_iter().rev() {
            if scene.parent(node).is_none() {
                scene.insert(parent, node, Some(next));
            }
            next = node;
        }
    }

    fn update_item(
        &mut self,
        view: &ViewPlan,
        item: &mut Item,
        scope: &Rc<Scope>,
        place: &Place,
        due: bool,
    ) -> Result<(), Trap> {
        if let Item::Waiting | Item::StandIn(_) = item {
            if due && scope.inst().is_sized.get() {
                self.work()?;
                self.remove_items(&[std::mem::take(item)], place.window);
                place.moved.set(true);
                *item = self.make(view, scope, place)?;
            }
            return Ok(());
        }
        let theme = if due {
            Some(self.enter_theme(scope, place))
        } else {
            None
        };
        let result = if due {
            self.update_here(view, item, scope, place)
        } else {
            Ok(())
        };
        if let Some(theme) = theme {
            self.theme_now = theme;
        }
        result?;
        match item {
            Item::Waiting
            | Item::StandIn(_)
            | Item::Choice(_, None)
            | Item::Slot(Shown::Nothing | Shown::Text(_)) => Ok(()),
            Item::Node(node) => self.update_node(&node.clone(), scope, place, due),
            Item::Comp(instance) | Item::Slot(Shown::Comp(instance, _)) => {
                let root = instance.inst().root.clone();
                self.update(
                    instance,
                    // A call with the property `theme` has a level of its own.
                    &Place {
                        level: instance.level.clone(),
                        root,
                        // With a theme of its own, it isn't that of the place.
                        ..place.clone()
                    },
                )
            }
            Item::Choice(_, Some(block)) | Item::Slot(Shown::Block(block)) => {
                self.update(block, place)
            }
            Item::For(items) => {
                let inside = Place {
                    root: None,
                    ..place.clone()
                };
                for block in &items.blocks {
                    self.update(block, &inside)?;
                }
                Ok(())
            }
            Item::Provide(block, provided) => {
                if let Some(service) = provided
                    .as_ref()
                    .and_then(|provided| provided.instance.get())
                {
                    self.update(service, &Place::inside(&service.level, place.window))?;
                }
                self.update(block, &place.with(block.level.clone()))
            }
        }
    }

    /// Runs the code of a view, but not of what is in it.
    fn update_here(
        &mut self,
        view: &ViewPlan,
        item: &mut Item,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        match (view, item) {
            (ViewPlan::Comp(_), Item::Comp(instance)) => {
                let root = instance.inst().root.clone().expect("a view has a call");
                self.update_call(instance, &root, Again::Due, place)
            }
            (ViewPlan::If(plan), item) => {
                if self.is_due(scope, plan.cond.at)? {
                    self.work()?;
                    self.choose(view, item, scope, place)?;
                }
                Ok(())
            }
            (ViewPlan::Match(plan), item) => {
                let mut due = self.is_due(scope, plan.value.at)?;
                for guard in &plan.guards {
                    due = due || self.is_due(scope, guard.at)?;
                }
                if due {
                    self.work()?;
                    self.choose(view, item, scope, place)?;
                }
                Ok(())
            }
            (ViewPlan::For(plan), Item::For(items)) => {
                let mut due = self.is_due(scope, plan.items.at)?;
                if let Some(key) = &plan.key {
                    due = due || self.is_due(scope, key.at)?;
                }
                if due {
                    self.work()?;
                    self.show_items(plan, items, scope, place)?;
                }
                Ok(())
            }
            (ViewPlan::Slot(plan), Item::Slot(shown)) => {
                match self.again(&plan.value, Some(scope), Again::Due)? {
                    Some(value) => self.show(shown, value, scope, place),
                    None => Ok(()),
                }
            }
            (ViewPlan::Context { context, value, .. }, Item::Provide(block, _)) => {
                if let Some(value) = self.again(value, Some(scope), Again::Due)? {
                    let cell = block
                        .level
                        .context(*context)
                        .expect("the block has the value");
                    self.set_context(*context, &cell, value);
                }
                Ok(())
            }
            (ViewPlan::Service { plan, .. }, Item::Provide(_, Some(provided))) => match provided
                .instance
                .get()
            {
                Some(instance) => self.update_props(instance, &plan.props, Some(scope), Again::Due),
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// The new value of a piece of code, if it has to run again.
    fn again(
        &mut self,
        part: &Part,
        scope: Option<&Rc<Scope>>,
        again: Again<'_>,
    ) -> Result<Option<Value>, Trap> {
        match (&part.code, again) {
            (Quick::Given(at), Again::Given(old, new)) => {
                let (old, new) = (&old.given[*at as usize], &new.given[*at as usize]);
                Ok((!identical(old, new)).then(|| new.clone()))
            }
            (Quick::Given(_), Again::Due) | (_, Again::Given(..)) => Ok(None),
            (_, Again::Due) => match scope {
                Some(home) if self.is_due(home, part.at)? => {
                    self.work()?;
                    self.run_part(part, scope, None).map(Some)
                }
                _ => Ok(None),
            },
        }
    }

    /// Gives an instance new values for its properties.
    fn update_props(
        &mut self,
        instance: &Rc<Scope>,
        props: &[(CellId, Part)],
        site: Option<&Rc<Scope>>,
        again: Again<'_>,
    ) -> Result<(), Trap> {
        for (cell, part) in props {
            if let Some(value) = self.again(part, site, again)? {
                let index = self.place_of(instance, *cell) as u16;
                if self.replace(instance, index, value) {
                    instance.cells[index as usize].seen.set(GIVEN);
                    self.now.changed(instance, index);
                }
            }
        }
        Ok(())
    }

    /// Updates what a call gives to an instance: its properties, and what it adds to the root view.
    fn update_call(
        &mut self,
        instance: &Rc<Scope>,
        root: &Rc<Root>,
        again: Again<'_>,
        place: &Place,
    ) -> Result<(), Trap> {
        let usage: Rc<UsePlan> = root.usage.clone().expect("a view has a call");
        let site = root.site.clone();
        if let Some(part) = usage.outer.as_ref().and_then(|outer| outer.theme.as_ref())
            && let Some(value) = self.again(part, site.as_ref(), again)?
        {
            self.change_theme(&instance.level, &value, &[], None);
            super::theme::scope_moved(instance);
            site.iter().for_each(super::theme::expect_theme);
            if let Some(node) = root.node.get() {
                self.use_theme_around(place.window, node, root.layer.get(), &instance.level);
            }
        }
        let theme = std::mem::replace(&mut self.theme_now, InForce::on(&instance.level));
        self.update_props(instance, &usage.props, site.as_ref(), again)?;
        if let Some(outer) = &usage.outer {
            self.update_outer(root, outer, site.as_ref(), again, place.window)?;
        }
        self.theme_now = theme;
        Ok(())
    }

    /// Updates what a call adds to the root view.
    fn update_outer(
        &mut self,
        root: &Rc<Root>,
        outer: &LayerPlan,
        site: Option<&Rc<Scope>>,
        again: Again<'_>,
        window: u32,
    ) -> Result<(), Trap> {
        self.update_layer(
            window,
            root.node.get(),
            root.layer.get(),
            outer,
            site,
            again,
        )?;
        let gestures = root.gestures.borrow().clone();
        for (gesture, plan) in gestures.iter().zip(&outer.gestures) {
            self.update_props(gesture, &plan.props, site, again)?;
        }
        if let Some((part, _)) = &outer.carry
            && let Some(node) = root.node.get()
            && self.again(part, site, again)?.is_some()
            && let Some(view) = self.view_of(window, node)
        {
            self.tell_carry(window, &view)?;
        }
        Ok(())
    }

    /// Updates a component that a function gave, after it gave the same again with new values.
    pub(super) fn give_again(
        &mut self,
        instance: &Rc<Scope>,
        new: &Rc<Made>,
        place: &Place,
    ) -> Result<(), Trap> {
        let root = instance.inst().root.clone().expect("a view has a call");
        let old = root
            .given
            .replace(Some(new.clone()))
            .expect("a function gave it");
        self.update_call(instance, &root, Again::Given(&old, new), place)
    }

    /// Runs the code of a style layer again, and gives the scene what is new. Without a node, there is nothing yet that shows it, and all of it
    /// runs when there is.
    fn update_layer(
        &mut self,
        window: u32,
        node: Option<NodeId>,
        layer: u8,
        plan: &LayerPlan,
        scope: Option<&Rc<Scope>>,
        again: Again<'_>,
    ) -> Result<(), Trap> {
        let Some(node) = node else { return Ok(()) };
        for slot in &plan.slots {
            if let Some(value) = self.slot_again(slot, scope, again)? {
                self.set_slot(window, node, layer, slot, &value, scope)?;
            }
        }
        Ok(())
    }

    fn slot_again(
        &mut self,
        slot: &crate::plan::SlotCode,
        scope: Option<&Rc<Scope>>,
        again: Again<'_>,
    ) -> Result<Option<Value>, Trap> {
        match &slot.source {
            crate::plan::SlotValue::Code(part) => self.again(part, scope, again),
            crate::plan::SlotValue::Width(widths, at) => match scope {
                Some(scope) if self.is_due(scope, *at)? => {
                    self.note_run(scope, *at);
                    Ok(Some(Value::Bool(
                        widths.contains(self.size_of(scope).0 as f32),
                    )))
                }
                _ => Ok(None),
            },
        }
    }

    fn update_node(
        &mut self,
        node: &Rc<NodeView>,
        scope: &Rc<Scope>,
        place: &Place,
        due: bool,
    ) -> Result<(), Trap> {
        let Some(plan) = node.plan.clone() else {
            return Ok(());
        };
        let window = place.window;
        let level = node.level.as_ref().unwrap_or(&place.level);
        let inside = Place::inside(level, window);
        if due {
            let theme = self.enter_theme(scope, place);
            let result = self.update_node_here(&plan, node, scope, window);
            self.theme_now = theme;
            result?;
        }
        if let Some(inner) = &node.inner {
            self.update(inner, &inside)?;
        }
        let mut children = node.children.take();
        let mut result = Ok(());
        for (at, view) in plan.children.iter().enumerate() {
            result = self.update_next(view, &mut children[at..], scope, &inside, due);
            if result.is_err() {
                break;
            }
        }
        if result.is_ok() && inside.moved.get() {
            self.order(window, node.id, &children);
        }
        node.children.replace(children);
        result
    }

    /// Runs the code of a node itself.
    fn update_node_here(
        &mut self,
        plan: &NodePlan,
        node: &Rc<NodeView>,
        scope: &Rc<Scope>,
        window: u32,
    ) -> Result<(), Trap> {
        if let Some(part) = &plan.layer.theme
            && let Some(value) = self.again(part, Some(scope), Again::Due)?
        {
            let level = node.level.as_ref().expect("it has a theme");
            self.change_theme(level, &value, &node.children.borrow(), Some(scope));
            self.use_theme(window, node.id, level);
        }
        if let Some(level) = &node.level {
            self.theme_now = InForce::on(level);
        }
        if let (Some(inner), Some(usage)) = (&node.inner, &plan.inner) {
            self.update_props(inner, &usage.props, Some(scope), Again::Due)?;
        }
        self.update_layer(
            window,
            Some(node.id),
            0,
            &plan.layer,
            Some(scope),
            Again::Due,
        )?;
        let gestures = node.gestures.borrow().clone();
        for (gesture, plan) in gestures.iter().zip(&plan.layer.gestures) {
            self.update_props(gesture, &plan.props, Some(scope), Again::Due)?;
        }
        if let Some((part, _)) = &plan.layer.carry
            && self.again(part, Some(scope), Again::Due)?.is_some()
        {
            self.tell_carry(window, node)?;
        }
        if let [ViewPlan::For(items)] = &plan.children[..]
            && plan.can_be_lazy
        {
            self.change_laziness(node, items, window)?;
        }
        Ok(())
    }

    /// Puts the nodes of some items into the order of the items, and into the node around them if they aren't there yet.
    pub(super) fn order(&mut self, window: u32, parent: NodeId, items: &[Item]) {
        let mut wanted = Vec::new();
        nodes_of(items, &mut |node| wanted.push(node));
        let scene = self.scene_of(window);
        // Most of the time, only a few have come or gone.
        let old: Vec<NodeId> = scene.children(parent).collect();
        let pairs = wanted.iter().zip(&old);
        let start = pairs.take_while(|(new, old)| new == old).count();
        let (wanted, old) = (&wanted[start..], &old[start..]);
        let pairs = wanted.iter().rev().zip(old.iter().rev());
        let end = pairs.take_while(|(new, old)| new == old).count();
        let last = wanted.get(wanted.len() - end).copied();
        let (wanted, old) = (&wanted[..wanted.len() - end], &old[..old.len() - end]);
        if wanted.is_empty() {
            return;
        }
        let places = (0..).zip(old).map(|(at, node)| (node.to_u64(), at));
        let places: HashMap<u64, u32, Spread> = places.collect();
        let old = wanted.iter().map(|node| places.get(&node.to_u64()));
        let old: Vec<Option<u32>> = old.map(|place| place.copied()).collect();
        let stays = longest_run(&old);
        // What goes before the same node is put there from first to last. So new ones at the end are only added.
        let staying = wanted.iter().zip(&stays).filter(|(_, stays)| **stays);
        let mut staying = staying.map(|(node, _)| *node).chain(last);
        let mut next = staying.next();
        for (node, stays) in wanted.iter().zip(&stays) {
            if *stays {
                next = staying.next();
            } else {
                scene.insert(parent, *node, next);
            }
        }
    }
}

/// Which places are part of a longest run that only goes up: these can stay where they are.
fn longest_run(places: &[Option<u32>]) -> Vec<bool> {
    let mut stays = vec![false; places.len()];
    // For each length, the end of the run with the smallest last place.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; places.len()];
    for (at, place) in places.iter().enumerate() {
        let Some(place) = place else { continue };
        let length = ends.partition_point(|&end| places[end] < Some(*place));
        before[at] = length.checked_sub(1).map(|last| ends[last]);
        if length == ends.len() {
            ends.push(at);
        } else {
            ends[length] = at;
        }
    }
    let mut at = ends.last().copied();
    while let Some(place) = at {
        stays[place] = true;
        at = before[place];
    }
    stays
}

#[cfg(test)]
mod tests {
    use super::longest_run;

    #[test]
    fn only_moves_what_has_to() {
        let run = |places: &[i32]| {
            let places: Vec<_> = places.iter().map(|p| u32::try_from(*p).ok()).collect();
            longest_run(&places)
                .iter()
                .map(|s| u8::from(*s))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(&[0, 1, 2]), [1, 1, 1]);
        assert_eq!(run(&[2, 0, 1]), [0, 1, 1]);
        assert_eq!(run(&[-1, 1, -1, 2, 0]), [0, 1, 0, 1, 0]);
        assert_eq!(run(&[3, 2, 1, 0]).iter().sum::<u8>(), 1);
        assert_eq!(run(&[]), []);
    }
}
