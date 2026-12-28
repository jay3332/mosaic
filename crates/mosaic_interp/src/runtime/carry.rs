//! What views carry, and what takes it: `carry: task`, `on drop(task: Task, before: Task?) => …`. The scene knows only the numbers of types.
//! The values, the items and their keys are here.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind};
use mosaic_base::Span;
use mosaic_ir::carry::Carries;
use mosaic_ir::{BlockId, FuncId};
use mosaic_scene::{Carried, NodeId, Takes};

use super::{Runtime, Warning};
use crate::instance::Scope;
use crate::plan::{Part, Quick, ViewPlan};
use crate::value::same_key;
use crate::views::{Item, Items, NodeView, Root, Shown, nodes_of};
use crate::{Trap, Value};

/// What was let go last, so that the view that shows it afterwards can be found.
pub(super) struct LetGo {
    /// The key of the item that it was in.
    key: Option<Value>,
    value: Value,
}

/// A handler for `drop` with where it belongs.
type Taker = (FuncId, Option<Rc<Scope>>, Takes);

/// A `for` whose items carry what a target asks for.
struct Places {
    /// The view that has the items as children.
    list: NodeId,
    items: Vec<Place>,
    /// How many children of the list are before the end of the `for`.
    end: usize,
    /// The child of the list after it.
    next: Option<NodeId>,
    sure: Carries,
    /// Why nothing can be put there.
    problem: Option<&'static str>,
    span: Span,
}

struct Place {
    item: NodeId,
    /// The view that carries its value.
    view: Rc<NodeView>,
    key: Option<Value>,
}

/// Looks for the items in a target.
struct Search<'a> {
    rt: &'a Runtime,
    window: u32,
    /// The number of the type that is carried, and of that of the items.
    what: i32,
    before: i32,
    found: Vec<Places>,
}

impl NodeView {
    /// What its handlers for `drop` take, in the order in which they are asked.
    pub(super) fn takers(&self) -> Vec<Taker> {
        let mut found = Vec::new();
        self.each_layer(&mut |layer, scope| {
            let funcs = layer.handlers.iter().filter(|(e, _)| *e == EventId::Drop);
            let takers = funcs.zip(&layer.drops);
            found.extend(takers.map(|((_, func), takes)| (*func, scope.cloned(), *takes)));
        });
        found
    }
}

impl Runtime {
    /// Tells the scene what a new view carries and takes.
    pub(super) fn begin_carrying(&mut self, window: u32, view: &Rc<NodeView>) -> Result<(), Trap> {
        let (mut carries, mut drops) = (false, Vec::new());
        view.each_layer(&mut |layer, _| {
            carries |= layer.carry.is_some();
            drops.extend(layer.drops.iter().copied());
        });
        if !drops.is_empty() {
            self.scene_of(window).set_drops(view.id, drops);
        }
        if carries {
            self.tell_carry(window, view)?;
        }
        Ok(())
    }

    /// Tells the scene which type of value a view carries now, if any.
    pub(super) fn tell_carry(&mut self, window: u32, view: &Rc<NodeView>) -> Result<(), Trap> {
        let carry = self.carry_of(view, true)?;
        let number = carry.map_or(0, |(_, number)| number);
        self.scene_of(window).set_carry(view.id, number);
        Ok(())
    }

    /// The value that a view carries now, and the number of its type. That of a call counts before that of the view itself.
    /// `is_noted` says that this is an update of the view.
    fn carry_of(&mut self, view: &NodeView, is_noted: bool) -> Result<Option<(Value, i32)>, Trap> {
        let mut found = None;
        if let Some((part, number)) = view
            .plan
            .as_ref()
            .and_then(|plan| plan.layer.carry.as_ref())
        {
            let value = self.value_in_view(part, Some(&view.scope), None, is_noted)?;
            found = value.into_option().map(|value| (value, *number));
        }
        for root in view.root.iter().flat_map(|root| root.chain()) {
            let Some((part, number)) = root.outer().and_then(|outer| outer.carry.as_ref()) else {
                continue;
            };
            let value = self.value_in_view(part, root.site.as_ref(), Some(root), is_noted)?;
            if let Some(value) = value.into_option() {
                found = Some((value, *number));
            }
        }
        Ok(found)
    }

    fn value_in_view(
        &mut self,
        part: &Part,
        scope: Option<&Rc<Scope>>,
        root: Option<&Rc<Root>>,
        is_noted: bool,
    ) -> Result<Value, Trap> {
        match scope {
            Some(scope) if !is_noted && !matches!(part.code, Quick::Given(_)) => {
                self.evaluate(&part.code, scope)
            }
            _ => self.run_part(part, scope, root),
        }
    }

    /// The value that a node carries.
    fn brought(&mut self, window: u32, node: NodeId) -> Result<Option<Value>, Trap> {
        let Some(view) = self.view_of(window, node) else {
            return Ok(None);
        };
        Ok(self.carry_of(&view, false)?.map(|(value, _)| value))
    }

    /// Runs the handler of a target for what was let go on it.
    pub(super) fn put_down(
        &mut self,
        window: u32,
        view: &Rc<NodeView>,
        carried: &Carried,
    ) -> Result<(), Trap> {
        self.last_drop = None;
        let Some((func, scope, takes)) = view.takers().into_iter().nth(carried.handler) else {
            return Ok(());
        };
        let Some(value) = self.brought(window, carried.from)? else {
            return Ok(());
        };
        let key = self.key_around(window, carried.from);
        let mut args = vec![value.clone()];
        if takes.before != 0 {
            let before = match carried.before {
                Some(node) => self.brought(window, node)?,
                None => None,
            };
            args.push(Value::option(before));
        }
        if takes.is_asked {
            args.push(Value::Bool(false));
        }
        self.last_drop = Some(LetGo { key, value });
        self.call_handler(func, scope.as_ref(), &args)?;
        Ok(())
    }

    /// Runs the first handler of a view that takes files and text from other programs.
    pub(super) fn take_from_outside(
        &mut self,
        view: &Rc<NodeView>,
        items: &[Value],
    ) -> Result<(), Trap> {
        for (func, scope, takes) in view.takers() {
            if takes.what != Takes::FILES {
                continue;
            }
            let mut args = items.to_vec();
            if takes.is_asked {
                args.push(Value::Bool(false));
            }
            if self.call_handler(func, scope.as_ref(), &args)? || !takes.is_asked {
                break;
            }
        }
        Ok(())
    }

    /// Whether the condition of a handler holds. It can't change anything.
    pub(super) fn would_take(
        &mut self,
        window: u32,
        view: &Rc<NodeView>,
        handler: usize,
        from: Option<NodeId>,
    ) -> Result<bool, Trap> {
        let Some((func, scope, takes)) = view.takers().into_iter().nth(handler) else {
            return Ok(false);
        };
        let value = match from {
            Some(from) => self.brought(window, from)?,
            // They are known only when they are let go, and the condition doesn't ask for them.
            None => Some(Value::list(Vec::new())),
        };
        let Some(value) = value else {
            return Ok(false);
        };
        let mut args = vec![value];
        if takes.before != 0 {
            args.push(Value::None);
        }
        args.push(Value::Bool(true));
        self.call_handler(func, scope.as_ref(), &args)
    }

    /// The items between which a handler of a target puts what is let go.
    pub(super) fn places_in(
        &mut self,
        window: u32,
        view: &Rc<NodeView>,
        handler: usize,
    ) -> Option<mosaic_scene::Items> {
        let (_, _, takes) = view.takers().into_iter().nth(handler)?;
        let mut found = self.lists_in(window, view, takes.what, takes.before);
        if found.iter().any(|places| places.sure == Carries::Yes) {
            found.retain(|places| places.sure == Carries::Yes);
        } else if found.len() > 1 {
            found.clear();
        }
        let Some(first) = found.first() else {
            // Its list isn't shown now: something else is there while it is empty.
            return Some(mosaic_scene::Items {
                list: view.id,
                items: Vec::new(),
                next: None,
            });
        };
        let kind = self.scene_of(window).kind(first.list);
        let can_make_room = matches!(
            kind,
            Some(NodeKind::Column | NodeKind::Row | NodeKind::Flow | NodeKind::Grid)
        );
        let problem = if found.len() > 1 {
            Some("two lists in this view carry the same type, and only one can have the places")
        } else if !can_make_room {
            Some("the places are between views: put this `for` into a `Column` or `Row`")
        } else {
            first.problem
        };
        if let Some(problem) = problem {
            let warning = Warning {
                message: problem.to_owned(),
                span: first.span,
            };
            if !self.warnings.contains(&warning) {
                self.warn(warning);
            }
            return None;
        }
        let places = found.pop()?;
        let items = places.items.iter();
        Some(mosaic_scene::Items {
            list: places.list,
            items: items.map(|place| (place.item, place.view.id)).collect(),
            next: places.next,
        })
    }

    /// The item of a target that shows now what was let go on it.
    pub(super) fn shows_let_go(
        &mut self,
        window: u32,
        view: &Rc<NodeView>,
        handler: usize,
    ) -> Result<Option<NodeId>, Trap> {
        let let_go = self.last_drop.take();
        let Some((_, _, takes)) = view.takers().into_iter().nth(handler) else {
            return Ok(None);
        };
        let Some(LetGo { key, value }) = let_go else {
            return Ok(None);
        };
        let found = self.lists_in(window, view, takes.what, takes.what);
        for place in found.iter().flat_map(|places| &places.items) {
            let is_it = match (&key, &place.key) {
                (Some(old), Some(new)) => same_key(old, new),
                _ => {
                    let now = self.carry_of(&place.view, false)?;
                    now.is_some_and(|(now, _)| same_key(&now, &value))
                }
            };
            if is_it {
                return Ok(Some(place.item));
            }
        }
        Ok(None)
    }

    /// Runs code that answers the scene something about a target. It changes nothing, so it isn't a turn.
    pub(super) fn about_target<T: Default>(
        &mut self,
        window: u32,
        target: NodeId,
        f: impl FnOnce(&mut Self, &Rc<NodeView>) -> Result<T, Trap>,
    ) -> T {
        let Some(view) = self
            .view_of(window, target)
            .filter(|_| self.stopped.is_none())
        else {
            return T::default();
        };
        let answer = f(self, &view);
        answer.unwrap_or_else(|trap| {
            self.stop(trap.in_turn(|| EventId::Drop.name().to_owned()));
            T::default()
        })
    }

    fn lists_in(&self, window: u32, target: &NodeView, what: i32, before: i32) -> Vec<Places> {
        let mut search = Search {
            rt: self,
            window,
            what,
            before,
            found: Vec::new(),
        };
        search.children(target);
        search.found
    }

    /// The key of the innermost item of a `for` that a view is in.
    fn key_around(&self, window: u32, node: NodeId) -> Option<Value> {
        let mut block = self.view_of(window, node)?.scope.clone();
        loop {
            let above = block.above.borrow().upgrade()?;
            let key = key_in(&above.contents.borrow(), &block);
            if let Some(key) = key {
                return key;
            }
            block = above;
        }
    }
}

/// The key of a block, if one of the `for`s that are written here has made it.
fn key_in(items: &[Item], block: &Rc<Scope>) -> Option<Option<Value>> {
    items.iter().find_map(|item| match item {
        Item::For(items) => {
            let at = (items.blocks.iter()).position(|made| Rc::ptr_eq(made, block))?;
            Some(items.keys.get(at).cloned())
        }
        Item::Node(node) => key_in(&node.children.borrow(), block),
        _ => None,
    })
}

impl Search<'_> {
    fn children(&mut self, view: &NodeView) {
        let Some(plan) = &view.plan else { return };
        let from = self.found.len();
        let mut nodes = Vec::new();
        let items = view.children.borrow();
        self.items(&items, &plan.children, &view.scope, view.id, &mut nodes);
        for places in &mut self.found[from..] {
            if places.list == view.id {
                places.next = nodes.get(places.end).copied();
            }
        }
    }

    /// What a block shows.
    fn block(&mut self, block: &Rc<Scope>, list: NodeId, nodes: &mut Vec<NodeId>) {
        let plan = block.plan.clone();
        let Some(views) = plan.blocks.get(block.block) else {
            return;
        };
        self.items(&block.contents.borrow(), &views.views, block, list, nodes);
    }

    /// Goes through items that are written in `scope`. Adds the nodes that `list` has as children.
    fn items(
        &mut self,
        items: &[Item],
        plans: &[ViewPlan],
        scope: &Rc<Scope>,
        list: NodeId,
        nodes: &mut Vec<NodeId>,
    ) {
        for (item, plan) in items.iter().zip(plans) {
            match item {
                Item::Waiting | Item::Choice(_, None) | Item::Slot(Shown::Nothing) => {}
                Item::StandIn(node) | Item::Slot(Shown::Text(node)) => nodes.push(node.id),
                Item::Node(node) => {
                    nodes.push(node.id);
                    if !self.is_target(node) {
                        self.children(node);
                    }
                }
                Item::Comp(block)
                | Item::Choice(_, Some(block))
                | Item::Slot(Shown::Block(block) | Shown::Comp(block, _))
                | Item::Provide(block, _) => self.block(block, list, nodes),
                Item::For(items) => {
                    if let ViewPlan::For(plan) = plan {
                        self.each(items, scope, (plan.body, plan.span), list, nodes);
                    }
                }
            }
        }
    }

    /// Whether the items inside of a view belong to that one.
    fn is_target(&self, view: &NodeView) -> bool {
        let takers = view.takers();
        let same = |(_, _, takes): &Taker| (takes.what, takes.before) == (self.what, self.before);
        takers.iter().any(same)
    }

    /// The items of a `for`.
    fn each(
        &mut self,
        items: &Items,
        scope: &Rc<Scope>,
        (body, span): (BlockId, Span),
        list: NodeId,
        nodes: &mut Vec<NodeId>,
    ) {
        let mut places = Places {
            list,
            items: Vec::new(),
            end: 0,
            next: None,
            sure: Carries::No,
            problem: None,
            span,
        };
        for (at, block) in items.blocks.iter().enumerate() {
            self.block(block, list, nodes);
            let Some(view) = self.carrier(&block.contents.borrow()) else {
                continue;
            };
            places.sure = Carries::Yes;
            let mut made = Vec::new();
            nodes_of(&block.contents.borrow(), &mut |node| made.push(node));
            match made[..] {
                [item] => places.items.push(Place {
                    item,
                    view,
                    key: items.keys.get(at).cloned(),
                }),
                _ => {
                    places.problem = Some(
                        "the places are between views, and this `for` makes several for an item",
                    );
                }
            }
        }
        if places.sure == Carries::No {
            let comp = scope.plan.comp;
            places.sure = (self.rt.program).carries(comp, body, self.what, self.before);
            if places.sure == Carries::Maybe && !items.blocks.is_empty() {
                places.sure = Carries::No;
            }
        }
        if items.lazy.is_some() {
            places.problem = Some("nothing can be put between the items of a lazy column yet");
        }
        places.end = nodes.len();
        if places.sure != Carries::No {
            self.found.push(places);
        }
    }

    /// The outermost view that carries the value of an item. What another `for` in it carries isn't that.
    fn carrier(&self, items: &[Item]) -> Option<Rc<NodeView>> {
        items.iter().find_map(|item| match item {
            Item::Node(node) => {
                let scene = &self.rt.windows[self.window as usize].scene;
                if scene.carries(node.id) == self.before {
                    return Some(node.clone());
                }
                match self.is_target(node) {
                    true => None,
                    false => self.carrier(&node.children.borrow()),
                }
            }
            Item::Comp(block)
            | Item::Choice(_, Some(block))
            | Item::Slot(Shown::Block(block) | Shown::Comp(block, _))
            | Item::Provide(block, _) => self.carrier(&block.contents.borrow()),
            _ => None,
        })
    }
}
