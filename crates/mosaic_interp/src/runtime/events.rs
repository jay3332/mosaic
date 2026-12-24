//! Events: from the scene to handlers and gestures, and from components to whoever uses them.

use std::rc::Rc;

use mosaic_abi::{EventId, PropId};
use mosaic_scene::{Drag, DropItem, EventData, Key, Modifiers, NodeId, Point, Pointer, Size, Str};

use super::Runtime;
use crate::context::Outside;
use crate::instance::Scope;
use crate::value::{Fields, List};
use crate::views::{Item, NodeView, Press, Shown};
use crate::{Trap, Value};

fn point(point: Point) -> Value {
    Value::structure([Value::Float(point.x.into()), Value::Float(point.y.into())])
}

fn size(size: Size) -> Value {
    Value::structure([Value::Float(size.width.into()), Value::Float(size.height.into())])
}

fn modifiers(keys: Modifiers) -> Value {
    Value::structure([keys.shift, keys.control, keys.alt, keys.meta].map(Value::Bool))
}

fn case(number: u8) -> Value {
    Value::case(number.into(), [])
}

fn pointer(p: &Pointer) -> Value {
    Value::structure([
        point(p.position),
        point(p.window_position),
        size(p.view_size),
        case(p.kind as u8),
        case(p.button as u8),
        Value::Float(p.pressure.into()),
        modifiers(p.modifiers),
        Value::Int(p.id.into()),
        Value::Int(p.clicks.into()),
    ])
}

fn drag(d: &Drag) -> Value {
    Value::structure([
        case(d.phase as u8),
        point(d.start),
        point(d.position),
        point(d.offset),
        point(d.delta),
        point(d.velocity),
        size(d.size),
    ])
}

fn key(k: &Key) -> Value {
    Value::structure([
        case(k.named as u8),
        Value::Str(k.text.clone()),
        modifiers(k.modifiers),
        Value::Bool(k.repeated),
        Value::Bool(k.command),
    ])
}

fn drop_item(item: &DropItem) -> Value {
    match item {
        DropItem::Text(text) => Value::case(0, [Value::Str(text.clone())]),
        DropItem::File { name, data } => Value::case(1, [Value::Str(name.clone()), Value::bytes(data.to_vec())]),
    }
}

/// The parameters of a handler. The parts of each are in the order of `std/core/input.mos`.
pub(super) fn arguments(data: &EventData) -> Vec<Value> {
    let one = match data {
        EventData::None => return Vec::new(),
        EventData::Pointer(p) => pointer(p),
        EventData::Hover(inside) => Value::Bool(*inside),
        EventData::Drag(d) => drag(d),
        EventData::Wheel { delta, modifiers: keys } => Value::structure([point(*delta), modifiers(*keys)]),
        EventData::Key(k) => key(k),
        EventData::Size(s) => size(*s),
        EventData::Scroll { offset, viewport, content } => Value::structure([point(*offset), size(*viewport), size(*content)]),
        EventData::Drop(items) => Value::List(items.iter().map(drop_item).collect::<Vec<_>>().into()),
        EventData::Text(text) => Value::Str(text.clone()),
    };
    vec![one]
}

/// A claim that was made in this turn.
pub(super) struct Claim {
    node: Rc<NodeView>,
    gesture: Rc<Scope>,
    /// Pointers.
    presses: Vec<i32>,
}

impl Runtime {
    /// An event of the scene for a node: a turn. True if a handler has used the key.
    pub(super) fn event_for(&mut self, view: &Rc<NodeView>, event: EventId, data: &EventData) -> bool {
        let args = arguments(data);
        let id = match data {
            EventData::Pointer(pointer) => Some(pointer.id),
            _ => None,
        };
        if let (EventId::PointerDown, Some(pointer)) = (event, id) {
            view.presses.borrow_mut().push(Press { pointer, claimed: None });
        }
        let mut is_used = false;
        self.turn(event.name(), |rt| {
            is_used = rt.offer(view, event, id, &args)?;
            Ok(())
        });
        if let (EventId::PointerUp | EventId::PointerCancel, Some(pointer)) = (event, id) {
            view.presses.borrow_mut().retain(|press| press.pointer != pointer);
        }
        self.settle_claims(view, data);
        is_used
    }

    /// Runs what a node has for an event: gestures, then handlers, those of the node itself before those that calls add.
    fn offer(&mut self, view: &Rc<NodeView>, event: EventId, pointer: Option<i32>, args: &[Value]) -> Result<bool, Trap> {
        // A pointer that a gesture has claimed is only for that one.
        let claimed = pointer.and_then(|pointer| {
            let presses = view.presses.borrow();
            presses.iter().find(|press| press.pointer == pointer).and_then(|press| press.claimed.clone())
        });
        for gesture in view.all_gestures() {
            if claimed.as_ref().is_some_and(|claimed| !Rc::ptr_eq(claimed, &gesture)) {
                continue;
            }
            if self.offer_gesture(view, &gesture, event, args)? {
                return Ok(true);
            }
        }
        if claimed.is_some() {
            return Ok(false);
        }
        for (func, scope) in view.handlers(event) {
            if self.call_handler(func, scope.as_ref(), args)? && event == EventId::Key {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Runs the handlers of a gesture in its phase.
    fn offer_gesture(&mut self, view: &NodeView, gesture: &Rc<Scope>, event: EventId, args: &[Value]) -> Result<bool, Trap> {
        if gesture.gone.get() {
            return Ok(false);
        }
        let plan = gesture.plan.clone();
        let Some(phases) = &plan.gesture else { return Ok(false) };
        let phase = phase_of(&gesture.cells[phases.phase as usize].value.borrow());
        let mut is_used = false;
        for (_, func) in phases.phases.get(phase).into_iter().flatten().filter(|(e, _)| *e == event) {
            is_used |= self.call_handler(*func, Some(gesture), args)? && event == EventId::Key;
            if is_used {
                break;
            }
        }
        if event == EventId::PointerCancel {
            // It may still have another finger for itself.
            let mine = |press: &Press| press.claimed.as_ref().is_some_and(|claimed| Rc::ptr_eq(claimed, gesture));
            let pointer = args.first().map(|p| p.as_struct()[7].as_int());
            let holds_on = view.presses.borrow().iter().any(|press| Some(i64::from(press.pointer)) != pointer && mine(press));
            if !holds_on {
                self.now.write(gesture, phases.phase, Value::Int(0));
            }
        }
        Ok(is_used)
    }

    /// Calls a handler. True if it gives `true`.
    fn call_handler(&mut self, func: mosaic_ir::FuncId, scope: Option<&Rc<Scope>>, args: &[Value]) -> Result<bool, Trap> {
        let mut args = args.to_vec();
        let chunk = self.compiled(func)?;
        if chunk.is_async {
            self.call_func(func, scope, &mut args)?;
            return Ok(false);
        }
        let home = self.scope_for(func, scope);
        let result = self.call_chunk(chunk, home, &[], &mut args, &mut Outside::Nothing)?;
        Ok(matches!(result, Value::Bool(true)))
    }

    /// `claim()`: from now on, everything that is pressed on the view belongs to this gesture.
    pub(crate) fn claim(&mut self, gesture: &Rc<Scope>) {
        let gesture = gesture.instance();
        let node = gesture.above.borrow().upgrade().and_then(|_| self.node_with(gesture));
        let Some(node) = node else { return };
        let mut presses = Vec::new();
        for press in node.presses.borrow_mut().iter_mut().filter(|press| press.claimed.is_none()) {
            press.claimed = Some(gesture.clone());
            presses.push(press.pointer);
        }
        if !presses.is_empty() {
            self.claims.push(Claim { node, gesture: gesture.clone(), presses });
        }
    }

    /// The node that a gesture belongs to.
    fn node_with(&self, gesture: &Rc<Scope>) -> Option<Rc<NodeView>> {
        let window = self.windows.get(gesture.inst().window as usize)?;
        let mut nodes = window.nodes.iter().flatten();
        nodes.find(|node| node.all_gestures().iter().any(|other| Rc::ptr_eq(other, gesture))).cloned()
    }

    /// After a turn with claims: whoever else had the press on these nodes hears that it is over, in another turn.
    fn settle_claims(&mut self, view: &NodeView, data: &EventData) {
        while !self.claims.is_empty() && self.stopped.is_none() {
            let claims = std::mem::take(&mut self.claims);
            for claim in &claims {
                let window = claim.gesture.inst().window;
                self.tell_claim(window, claim.node.id);
                for pointer in &claim.presses {
                    // Where the pointer is now, as far as this event says.
                    let args = match data {
                        EventData::Pointer(p) if p.id == *pointer && view.id == claim.node.id => arguments(data),
                        _ => arguments(&EventData::Pointer(Pointer { id: *pointer, ..Pointer::default() })),
                    };
                    self.turn(EventId::PointerCancel.name(), |rt| rt.cancel_others(claim, &args));
                }
            }
        }
    }

    /// Tells the scene that nobody else may use a press on this node: neither what is around it nor the scene itself, for scrolling.
    fn tell_claim(&mut self, _window: u32, _node: NodeId) {}

    fn cancel_others(&mut self, claim: &Claim, args: &[Value]) -> Result<(), Trap> {
        for gesture in claim.node.all_gestures() {
            if !Rc::ptr_eq(&gesture, &claim.gesture) {
                self.offer_gesture(&claim.node, &gesture, EventId::PointerCancel, args)?;
            }
        }
        for (func, scope) in claim.node.handlers(EventId::PointerCancel) {
            self.call_handler(func, scope.as_ref(), args)?;
        }
        Ok(())
    }

    /// A component tells whoever uses it that something happened. The handlers run at once.
    pub(crate) fn emit(&mut self, scope: &Rc<Scope>, event: u32, args: &mut [Value]) -> Result<(), Trap> {
        let instance = scope.instance().clone();
        if instance.gone.get() {
            return Ok(());
        }
        let inst = instance.inst();
        if let Some(heard) = &inst.heard {
            heard.borrow_mut().push(Value::Enum(event, Fields::from(args.to_vec())));
        }
        for (number, func) in &inst.handlers {
            if *number == event {
                self.call_func(*func, inst.handler_scope.as_ref(), &mut args.to_vec())?;
            }
        }
        Ok(())
    }

    /// The events that a rendered component has sent.
    pub(crate) fn events(&mut self, window: u32) -> Result<Value, Trap> {
        let heard = self.windows[window as usize].heard.as_ref();
        Ok(Value::List(heard.and_then(|top| Some(top.inst().heard.as_ref()?.borrow().clone())).map_or_else(List::new, List::from)))
    }

    // The focus

    /// `focus.to` and `focus.clear`: remembered until the turn is over. Belongs to the component that called.
    pub(crate) fn request_focus(&mut self, id: Option<Str>) {
        let caller = self.stack.frames.iter().rev().filter_map(|frame| frame.scope.as_ref());
        let caller = caller.map(|scope| scope.instance()).find(|scope| scope.plan.implements.is_none());
        self.wanted_focus = Some((id, caller.cloned()));
    }

    /// Gives the focus to where the turn wanted it.
    pub(super) fn move_focus(&mut self) {
        let Some((id, caller)) = self.wanted_focus.take() else { return };
        let Some(id) = id else {
            for window in 0..self.windows.len() {
                if self.windows[window].top.is_some() {
                    self.scene_of(window as u32).focus(None, false);
                }
            }
            return;
        };
        let Some(caller) = caller.filter(|caller| !caller.gone.get()) else { return };
        let window = caller.inst().window;
        let mut nodes = Vec::new();
        nodes_made_by(&caller, &caller, &mut nodes);
        let scene = self.scene_of(window);
        let named = |node: &NodeId| scene.prop(*node, PropId::Id) == mosaic_scene::Value::Str(id.clone());
        let Some(found) = nodes.into_iter().find(named) else { return };
        if let Some(target) = first_focusable(scene, found) {
            scene.focus(Some(target), true);
        }
    }
}

fn phase_of(value: &Value) -> usize {
    match value {
        Value::Enum(case, _) => *case as usize,
        value => value.as_int() as usize,
    }
}

/// The nodes that code of one instance has made, in the order of the tree, wherever they are inside of `scope`.
fn nodes_made_by(instance: &Rc<Scope>, scope: &Rc<Scope>, found: &mut Vec<NodeId>) {
    fn look(instance: &Rc<Scope>, item: &Item, found: &mut Vec<NodeId>) {
        if let Item::Node(node) | Item::Slot(Shown::Text(node)) = item {
            if Rc::ptr_eq(node.scope.instance(), instance) {
                found.push(node.id);
            }
            node.children.borrow().iter().for_each(|child| look(instance, child, found));
        } else {
            item.scopes(&mut |inner| nodes_made_by(instance, inner, found));
        }
    }
    scope.contents.borrow().iter().for_each(|item| look(instance, item, found));
}

/// The node itself, or the first one in it that can have the focus.
fn first_focusable(scene: &mosaic_scene::Scene, node: NodeId) -> Option<NodeId> {
    if crate::testing::can_focus(scene, node) {
        return Some(node);
    }
    let children: Vec<NodeId> = scene.children(node).collect();
    children.into_iter().find_map(|child| first_focusable(scene, child))
}
