//! Events: from the scene to handlers and gestures, and from components to whoever uses them.

use std::rc::Rc;

use mosaic_abi::{Around, EventId, PropId, ScrollAlign, ScrollGoal};
use mosaic_base::Span;
use mosaic_scene::{
    Drag, DropItem, EventData, Key, Modifiers, NodeId, Point, Pointer, PointerKind, Size, SpaceHit,
    Str, TextRange,
};

use super::{Runtime, Warning};
use crate::context::Outside;
use crate::instance::Scope;
use crate::plan::LayerPlan;
use crate::value::{Fields, List};
use crate::views::{Item, NodeView, Press, Shown, nodes_of};
use crate::{Trap, Value};

fn point(point: Point) -> Value {
    Value::structure([Value::Float(point.x.into()), Value::Float(point.y.into())])
}

fn size(size: Size) -> Value {
    Value::structure([
        Value::Float(size.width.into()),
        Value::Float(size.height.into()),
    ])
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
        Value::Bool(d.claimed),
    ])
}

fn key(k: &Key) -> Value {
    Value::structure([
        case(k.named as u8),
        Value::Str(k.text.clone()),
        modifiers(k.modifiers),
        Value::Bool(k.repeated),
        Value::Bool(k.command),
        Value::Str(k.base.clone()),
    ])
}

fn drop_item(item: &DropItem) -> Value {
    match item {
        DropItem::Text(text) => Value::case(0, [Value::Str(text.clone())]),
        DropItem::File(file) => Value::case(1, [crate::intrinsics::file_value(file.clone())]),
        DropItem::Picture(data) => Value::case(2, [Value::bytes(data.to_vec())]),
    }
}

fn place(place: [f32; 3]) -> Value {
    Value::structure(place.map(|v| Value::Float(v.into())))
}

fn hit(hit: &SpaceHit) -> Value {
    Value::structure([
        place(hit.at),
        place(hit.scene_at),
        place(hit.normal),
        pointer(&hit.pointer),
    ])
}

fn text_range(range: TextRange) -> Value {
    Value::structure([
        Value::Int(range.start.into()),
        Value::Int(range.end.into()),
        Value::Bool(range.caret_first),
    ])
}

/// The parameters of a handler. The parts of each are in the order of `std/core/input.mos` and `std/ui/scene3d.mos`.
pub(super) fn arguments(data: &EventData) -> Vec<Value> {
    let one = match data {
        // The runtime asks the views for the values.
        EventData::None | EventData::Carried(_) => return Vec::new(),
        EventData::Pointer(p) => pointer(p),
        EventData::Hit(at) => hit(at),
        EventData::SpaceDrag(d) => Value::structure([
            drag(&d.pointer),
            d.over.as_ref().map_or(Value::None, hit),
            place(d.began),
            place(d.taken),
            place(d.eye),
            place(d.way),
        ]),
        EventData::Hover(inside) => Value::Bool(*inside),
        EventData::Drag(d) => drag(d),
        EventData::Wheel {
            delta,
            modifiers: keys,
            position,
        } => Value::structure([point(*delta), modifiers(*keys), point(*position)]),
        EventData::Key(k) => key(k),
        EventData::Size(s) => size(*s),
        EventData::Scroll {
            offset,
            viewport,
            content,
        } => Value::structure([
            point(*offset),
            size(*viewport),
            size(*content),
            case(ScrollGoal::Nowhere as u8),
            Value::Str(Str::default()),
            case(ScrollAlign::Nearest as u8),
        ]),
        EventData::Pull { distance, let_go } => {
            Value::structure([Value::Float(f64::from(*distance)), Value::Bool(*let_go)])
        }
        EventData::Drop(items) => {
            Value::List(items.iter().map(drop_item).collect::<Vec<_>>().into())
        }
        EventData::Text(text) | EventData::Edited { text, .. } => Value::Str(text.clone()),
        EventData::Range(range) => text_range(*range),
        EventData::Seen(seen) => {
            let Around {
                middle,
                radius,
                height,
            } = seen.around;
            let number = |v: f32| Value::Float(v.into());
            Value::structure([
                size(seen.size),
                Value::structure(middle.map(number)),
                number(radius),
                number(height),
                Value::Bool(seen.in_scroll),
            ])
        }
    };
    vec![one]
}

/// What the program wants of the focus when the turn is over.
pub(crate) enum FocusWish {
    /// To the view with this `id`.
    To(Str),
    Clear,
    /// To what had it before it came into the component that calls.
    Back,
}

/// The first view that a component has made, unless it is gone.
fn first_view(of: &Scope) -> Option<NodeId> {
    let mut first = None;
    if !of.gone.get() {
        nodes_of(&of.contents.borrow(), &mut |node| {
            first.get_or_insert(node);
        });
    }
    first
}

impl Runtime {
    /// An event of the scene for a node: a turn. True if a handler has used the key or the wheel.
    pub(super) fn event_for(
        &mut self,
        view: &Rc<NodeView>,
        event: EventId,
        data: &EventData,
    ) -> bool {
        let args = arguments(data);
        let pointer = match data {
            EventData::Pointer(pointer) => Some((pointer.kind, pointer.id)),
            _ => None,
        };
        let mut is_used = false;
        if let EventData::Text(text) | EventData::Edited { text, .. } = data {
            self.typed(view.scope.inst().window, view.id, text);
        }
        self.turn(event.name(), |rt| {
            if rt.is_traced() {
                rt.trace_event(view, event.name(), data);
            }
            if let EventData::Carried(carried) = data {
                return rt.put_down(view.scope.inst().window, view, carried);
            }
            if let EventData::Edited { selection, .. } = data {
                // So that a handler for `change` can want the caret elsewhere.
                rt.offer(
                    view,
                    EventId::SelectionChange,
                    None,
                    &[text_range(*selection)],
                )?;
            }
            is_used = rt.offer(view, event, pointer, &args)?;
            Ok(())
        });
        is_used
    }

    /// Runs what a node has for an event: gestures, then handlers, those of the node itself before those that calls add.
    ///
    /// A press that a gesture has claimed is only for that one. The scene tells the node once that such a press is over, which is for
    /// everyone else here that has heard of it.
    fn offer(
        &mut self,
        view: &Rc<NodeView>,
        event: EventId,
        pointer: Option<(PointerKind, i32)>,
        args: &[Value],
    ) -> Result<bool, Trap> {
        let is_new = event == EventId::PointerDown;
        if is_new {
            // A gesture can have claimed one of whose end the view hasn't heard, because it began on something disabled.
            let is_old = |press: &Rc<Press>| Some(press.pointer) == pointer;
            view.presses.borrow_mut().retain(|press| !is_old(press));
        }
        let press = pointer.and_then(|pointer| view.press(pointer, is_new));
        let owner = press
            .as_ref()
            .and_then(|press| press.claimed.borrow().clone());
        let is_for_others = event == EventId::PointerCancel
            && owner.is_some()
            && press
                .as_ref()
                .is_some_and(|press| !press.told.replace(true));
        let is_over = event == EventId::PointerUp
            || event == EventId::PointerCancel && !is_for_others
            || press.as_ref().is_some_and(|press| press.is_over.get());
        if let Some(press) = &press {
            press.is_over.set(is_over);
        }
        let claims = || {
            let presses = view.presses.borrow();
            let claimed = presses
                .iter()
                .filter(|press| press.claimed.borrow().is_some());
            claimed.count()
        };
        let claims_before = claims();
        // Whether the gesture with this number, or the handlers behind them, hear of it. Nobody does as soon as a press is claimed on
        // the way.
        let hears = |number: usize, gesture: Option<&Rc<Scope>>| {
            if claims() > claims_before {
                return false;
            }
            let Some(press) = &press else { return true };
            let is_owner = matches!((&owner, gesture), (Some(owner), Some(gesture)) if Rc::ptr_eq(owner, gesture));
            match event {
                EventId::PointerDown => press.reached.set(number + 1),
                _ if is_for_others => return !is_owner && number < press.reached.get(),
                _ if owner.is_some() => return is_owner,
                EventId::PointerCancel => return number < press.reached.get(),
                _ => {}
            }
            true
        };
        let gestures = view.all_gestures();
        let mut is_used = false;
        for (number, gesture) in gestures.iter().enumerate() {
            is_used = is_used
                || hears(number, Some(gesture))
                    && self.offer_gesture(view, gesture, event, args)?;
        }
        // Also asked if there is no handler: the press has come this far.
        if !is_used && hears(gestures.len(), None) {
            if event == EventId::Drop {
                self.take_from_outside(view, args)?;
                return Ok(false);
            }
            for (func, scope) in view.handlers(event) {
                is_used = is_used || self.is_used_by(func, scope.as_ref(), event, args)?;
            }
        }
        // One that is claimed as it ends is still needed when the others hear of that.
        let is_awaited = press
            .as_ref()
            .is_some_and(|press| press.claimed.borrow().is_some() && !press.told.get());
        if is_over && !is_awaited {
            view.presses
                .borrow_mut()
                .retain(|press| Some(press.pointer) != pointer);
        }
        Ok(is_used)
    }

    /// Runs the handlers of a gesture in its phase.
    fn offer_gesture(
        &mut self,
        view: &NodeView,
        gesture: &Rc<Scope>,
        event: EventId,
        args: &[Value],
    ) -> Result<bool, Trap> {
        if gesture.gone.get() {
            return Ok(false);
        }
        let plan = gesture.plan.clone();
        let Some(phases) = &plan.gesture else {
            return Ok(false);
        };
        let phase = phase_of(&gesture.cells[phases.phase as usize].value.borrow());
        let mut is_used = false;
        for (_, func) in phases
            .phases
            .get(phase)
            .into_iter()
            .flatten()
            .filter(|(e, _)| *e == event)
        {
            is_used |= self.is_used_by(*func, Some(gesture), event, args)?;
            if is_used {
                break;
            }
        }
        if event == EventId::PointerCancel
            && !view
                .presses
                .borrow()
                .iter()
                .any(|press| press.is_of(gesture) && !press.is_over.get())
        {
            self.now.write(gesture, phases.phase, Value::Int(0));
        }
        Ok(is_used)
    }

    /// Calls a handler for an event of the scene. True if the others don't get it any more.
    fn is_used_by(
        &mut self,
        func: mosaic_ir::FuncId,
        scope: Option<&Rc<Scope>>,
        event: EventId,
        args: &[Value],
    ) -> Result<bool, Trap> {
        let is_silent = self.program.funcs[func].ret != mosaic_ir::TypeTable::BOOL;
        let answer = self.call_handler(func, scope, args)?;
        Ok(event.is_answered() && (answer || is_silent && event.is_used_silently()))
    }

    /// Calls a handler. True if it gives `true`.
    pub(super) fn call_handler(
        &mut self,
        func: mosaic_ir::FuncId,
        scope: Option<&Rc<Scope>>,
        args: &[Value],
    ) -> Result<bool, Trap> {
        self.begin_handler(func);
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

    /// `claim()`: every press that began in the view and that nobody has claimed belongs to this gesture now.
    pub(crate) fn claim(&mut self, gesture: &Rc<Scope>) {
        let gesture = gesture.instance();
        let Some(view) = self.node_with(gesture).filter(|_| !gesture.gone.get()) else {
            return;
        };
        for pointer in self.scene_of(gesture.inst().window).claim(view.id) {
            if let Some(press) = view.press(pointer, true) {
                press.claimed.replace(Some(gesture.clone()));
            }
        }
    }

    /// The node that a gesture belongs to.
    fn node_with(&self, gesture: &Rc<Scope>) -> Option<Rc<NodeView>> {
        let window = self.windows.get(gesture.inst().window as usize)?;
        let mut nodes = window.nodes.iter().flatten();
        nodes
            .find(|node| {
                node.all_gestures()
                    .iter()
                    .any(|other| Rc::ptr_eq(other, gesture))
            })
            .cloned()
    }

    /// A component tells whoever uses it that something happened. The handlers run at once.
    pub(crate) fn emit(
        &mut self,
        scope: &Rc<Scope>,
        event: u32,
        args: &mut [Value],
    ) -> Result<(), Trap> {
        let instance = scope.instance().clone();
        if instance.gone.get() {
            return Ok(());
        }
        if self.is_traced() {
            self.trace_sent(&instance, event, args);
        }
        let inst = instance.inst();
        if let Some(heard) = &inst.heard {
            heard
                .borrow_mut()
                .push(Value::Enum(event, Fields::from(args.to_vec())));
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
        self.follow_test()?;
        let heard = self.windows[window as usize].heard.as_ref();
        Ok(Value::List(
            heard
                .and_then(|top| Some(top.inst().heard.as_ref()?.borrow().clone()))
                .map_or_else(List::new, List::from),
        ))
    }

    // The focus

    /// `focus.to`, `focus.back` and `focus.clear`: remembered until the turn is over, with the component that called.
    pub(crate) fn request_focus(&mut self, wish: FocusWish) {
        let mut caller = self.caller().cloned();
        // For a gesture, the component that attaches it: it has no views itself.
        while let Some(gesture) = caller.as_ref().filter(|scope| scope.plan.gesture.is_some()) {
            let around = gesture.inst().handler_scope.as_ref();
            caller = around.map(|scope| scope.instance().clone());
        }
        self.wanted_focus = Some((wish, caller));
    }

    /// The window that `window.close` is about: that of the component that called, or the first one without any.
    pub(crate) fn window_of_caller(&self) -> u32 {
        self.caller().map_or(0, |caller| caller.inst().window)
    }

    /// The first view of that component.
    pub(crate) fn view_of_caller(&self) -> Option<NodeId> {
        first_view(self.caller()?)
    }

    /// The innermost component whose code runs.
    fn caller(&self) -> Option<&Rc<Scope>> {
        let frames = self.stack.frames.iter().rev();
        let scopes = frames.filter_map(|frame| frame.scope.as_ref());
        scopes
            .map(|scope| scope.instance())
            .find(|scope| scope.plan.implements.is_none())
    }

    /// Gives the focus to where the turn wanted it.
    pub(super) fn move_focus(&mut self) {
        let Some((wish, caller)) = self.wanted_focus.take() else {
            return;
        };
        let id = match wish {
            FocusWish::Clear => {
                for window in 0..self.windows.len() {
                    if self.windows[window].top.is_some() {
                        self.scene_of(window as u32).focus(None, false);
                    }
                }
                return;
            }
            FocusWish::Back => {
                let window = caller.as_ref().map_or(0, |caller| caller.inst().window);
                let root = caller.and_then(|caller| first_view(&caller));
                if self
                    .windows
                    .get(window as usize)
                    .is_some_and(|window| window.top.is_some())
                {
                    self.scene_of(window).focus_back(root);
                }
                return;
            }
            FocusWish::To(id) => id,
        };
        let Some(caller) = caller.filter(|caller| !caller.gone.get()) else {
            return;
        };
        let window = caller.inst().window;
        let gives_id = |layer: &LayerPlan| {
            let styles = self.facts.styles.borrow();
            let base = &styles.list()[layer.style].base;
            base.iter().any(|(prop, _)| *prop == PropId::Id)
        };
        // Those of the component itself, and then of the ones around it, one after the other.
        let mut nodes = Vec::new();
        let mut around = Some(caller);
        while let Some(comp) = around.filter(|comp| !comp.gone.get()) {
            nodes_named_by(&comp, &comp, &gives_id, &mut nodes);
            let site = comp.inst().handler_scope.as_ref();
            around = site.map(|site| site.instance().clone());
        }
        let scene = self.scene_of(window);
        let wanted = mosaic_scene::Value::Str(id.clone());
        let mut nodes = nodes.into_iter();
        let found = nodes.find(|node| scene.prop(*node, PropId::Id) == wanted);
        let Some(found) = found else {
            self.focus_finds_nothing(&id);
            return;
        };
        if let Some(target) = first_focusable(scene, found) {
            scene.focus(Some(target), false);
        }
    }

    /// `mosaic check` says it only about an `id` that is written out.
    fn focus_finds_nothing(&mut self, id: &Str) {
        let warning = Warning {
            message: format!(
                "`focus.to({:?})` finds nothing: no view that this component or one around it writes has the `id`",
                id.as_str()
            ),
            span: Span::default(),
        };
        if !self.warnings.contains(&warning) {
            self.warn(warning);
        }
    }
}

fn phase_of(value: &Value) -> usize {
    match value {
        Value::Enum(case, _) => *case as usize,
        value => value.as_int() as usize,
    }
}

/// The nodes that can have an `id` from the code of one instance, in the order of the tree, wherever they are inside of `scope`:
/// those that it has made, and the root views of components that it gives an `id`.
fn nodes_named_by(
    instance: &Rc<Scope>,
    scope: &Rc<Scope>,
    gives_id: &dyn Fn(&LayerPlan) -> bool,
    found: &mut Vec<NodeId>,
) {
    let is_here = |scope: &Rc<Scope>| Rc::ptr_eq(scope.instance(), instance);
    for item in scope.contents.borrow().iter() {
        look(item, instance, &is_here, gives_id, found);
    }
}

fn look(
    item: &Item,
    instance: &Rc<Scope>,
    is_here: &dyn Fn(&Rc<Scope>) -> bool,
    gives_id: &dyn Fn(&LayerPlan) -> bool,
    found: &mut Vec<NodeId>,
) {
    if let Item::Node(node) | Item::Slot(Shown::Text(node)) = item {
        let mut calls = node.root.iter().flat_map(|root| root.chain());
        let is_named = calls.any(|root| {
            root.site.as_ref().is_some_and(is_here) && root.outer().is_some_and(gives_id)
        });
        if is_named || is_here(&node.scope) {
            found.push(node.id);
        }
        for child in node.children.borrow().iter() {
            look(child, instance, is_here, gives_id, found);
        }
    } else {
        item.scopes(&mut |inner| nodes_named_by(instance, inner, gives_id, found));
    }
}

/// The node itself, or the first one in it that can have the focus.
fn first_focusable(scene: &mosaic_scene::Scene, node: NodeId) -> Option<NodeId> {
    if crate::testing::can_focus(scene, node) {
        return Some(node);
    }
    let children: Vec<NodeId> = scene.children(node).collect();
    children
        .into_iter()
        .find_map(|child| first_focusable(scene, child))
}
