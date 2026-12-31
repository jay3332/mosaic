//! Making instances, blocks and views.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_ir::{BlockId, CellId, Sides};
use mosaic_scene::{NodeId, Size, Str};

use super::theme::InForce;
use super::{Props, Runtime};
use crate::instance::{
    ContextCell, Entry, Flags, GIVEN, How, Inst, Level, Load, Provided, Scope, Watch,
};
use crate::plan::{
    CompPlan, Default as PropDefault, KeptLet, LayerPlan, NodePlan, UsePlan, ViewPlan,
};
use crate::value::View;
use crate::views::{Item, Items, Made, NodeView, Place, Root, Shown, nodes_of};
use crate::{Trap, Value};

impl Runtime {
    /// Fills an instance that is in its place in the tree already.
    pub(super) fn create(
        &mut self,
        scope: &Rc<Scope>,
        props: Props<'_>,
        moved: Option<&Place>,
    ) -> Result<(), Trap> {
        let plan = scope.plan.clone();
        let inst = scope.inst();
        // 1. Properties
        for (cell, default) in &plan.defaults {
            if let PropDefault::Value(value) = default {
                scope.cells[self.place_of(scope, *cell)]
                    .value
                    .replace(value.clone());
            }
        }
        match props {
            Props::None => {}
            Props::Values(values) => {
                for (cell, value) in values {
                    self.give(scope, *cell, value.clone());
                }
            }
            Props::Plan(plan, site) => {
                for (cell, part) in &plan.props {
                    let value = self.run_part(part, site, None)?;
                    self.give(scope, *cell, value);
                }
            }
            Props::Call => {
                let root = inst.root.clone().expect("a view has a call");
                let usage = root.usage.clone().expect("a view has a call");
                for (cell, part) in &usage.props {
                    let value = self.run_part(part, root.site.as_ref(), Some(&root))?;
                    self.give(scope, *cell, value);
                }
            }
        }
        // The code of the instance itself has its own theme.
        let theme = std::mem::take(&mut self.theme_now);
        // 2. What it uses
        for context in &plan.contexts {
            self.context_for(Some(scope), *context)?;
        }
        for service in &plan.services {
            self.service_for(Some(scope), *service)?;
        }
        for load in &plan.loads {
            scope.cells[load.cell as usize]
                .value
                .replace(Value::case(0, []));
            if let Some(last) = load.last {
                scope.cells[last as usize].value.replace(Value::None);
            }
        }
        // 3. First values
        self.begin_cells(scope)?;
        // 4. Views
        if plan
            .blocks
            .get(BlockId(0))
            .is_some_and(|block| !block.views.is_empty() || !block.kept.is_empty())
        {
            let place = Place {
                level: scope.level.clone(),
                root: inst.root.clone(),
                window: inst.window,
                moved: moved.map(|place| place.moved.clone()).unwrap_or_default(),
            };
            self.fill(scope, &place)?;
        }
        // 5. Watches
        for watch in &plan.watches {
            let mut known = Watch::default();
            if !watch.value.waits || inst.is_sized.get() {
                known.known = self.evaluate(&watch.value.code, scope)?;
                known.seen = self.now.now();
            }
            inst.watches.borrow_mut().push(known);
        }
        if plan.title.is_some() {
            self.titled.push(Rc::downgrade(scope));
        }
        inst.looked.set(self.now.now());
        if !plan.mounts.is_empty() {
            inst.is_fresh.set(true);
            scope.flag(Flags::FRESH);
        }
        self.theme_now = theme;
        Ok(())
    }

    /// Gives states their first values and notes what has to load. This is on its own because what is around it is on the stack once for each
    /// component around a component.
    #[inline(never)]
    fn begin_cells(&mut self, scope: &Rc<Scope>) -> Result<(), Trap> {
        let (plan, inst) = (scope.plan.clone(), scope.inst());
        let kept = self.kept_for(scope);
        for (index, code) in &plan.states {
            let old = match &kept {
                Some(kept) => self.kept_state(kept, scope, *index),
                None => None,
            };
            let value = match old {
                Some(value) => value,
                None => self.evaluate(code, scope)?,
            };
            scope.cells[*index as usize].value.replace(value);
        }
        if self.is_traced() {
            self.trace_made(scope);
        }
        inst.loads
            .borrow_mut()
            .extend(plan.loads.iter().map(|_| Load::default()));
        for (at, load) in plan.loads.iter().enumerate() {
            let is_done = match &kept {
                Some(kept) => self.keep_load(kept, scope, at)?,
                None => false,
            };
            if !load.waits && !is_done {
                // It starts in the next step of the turn, when all views are made.
                scope.flag(Flags::LOADS);
            }
        }
        Ok(())
    }

    /// Where an instance has a cell.
    pub(super) fn place_of(&self, scope: &Scope, cell: CellId) -> usize {
        self.facts.places[scope.plan.comp][cell].index.into()
    }

    /// Gives a property its first value.
    fn give(&self, scope: &Scope, cell: CellId, value: Value) {
        let slot = &scope.cells[self.place_of(scope, cell)];
        slot.value.replace(value);
        slot.seen.set(GIVEN);
    }

    /// Makes an instance for a call in a view. If the call has the property `theme`, all of its code and what it shows has that one.
    pub(super) fn make_instance(
        &mut self,
        usage: &Rc<UsePlan>,
        site: Option<&Rc<Scope>>,
        given: Option<Rc<Made>>,
        above: Option<&Rc<Scope>>,
        place: &Place,
    ) -> Result<Rc<Scope>, Trap> {
        self.go_deeper().map_err(|trap| trap.at(usage.span))?;
        let plan = self.plan(usage.comp)?;
        let (scope, around) = self.new_instance(plan, usage, site, given, above, place)?;
        self.create(&scope, Props::Call, Some(place))
            .map_err(|trap| trap.at(usage.span))?;
        if let Some(around) = around {
            self.theme_now = around;
        }
        Ok(scope)
    }

    /// Makes an instance with nothing in it, and turns to the theme for which it was called. The theme from before has to come back after it.
    #[inline(never)]
    fn new_instance(
        &mut self,
        plan: Rc<CompPlan>,
        usage: &Rc<UsePlan>,
        site: Option<&Rc<Scope>>,
        given: Option<Rc<Made>>,
        above: Option<&Rc<Scope>>,
        place: &Place,
    ) -> Result<(Rc<Scope>, Option<InForce>), Trap> {
        let root = Root::new(
            Some(usage.clone()),
            site.cloned(),
            given,
            place.root.clone(),
        );
        let mut inst = Inst::new(place.window);
        inst.handlers = usage.handlers.clone().into();
        inst.handler_scope = site.cloned();
        inst.root = Some(root.clone());
        let cells = self.facts.sizes[usage.comp].0;
        let theme = usage.outer.as_ref().and_then(|outer| outer.theme.as_ref());
        let level = self.themed_level(theme, site, Some(&root), &place.level)?;
        let around = level
            .as_ref()
            .map(|level| std::mem::replace(&mut self.theme_now, InForce::on(level)));
        let level = level.unwrap_or_else(|| place.level.clone());
        let scope = Scope::new(plan, BlockId(0), cells, None, level, Some(Box::new(inst)));
        scope.made.set(self.pass);
        *root.instance.borrow_mut() = Rc::downgrade(&scope);
        if let Some(above) = above {
            *scope.above.borrow_mut() = Rc::downgrade(above);
        }
        Ok((scope, around))
    }

    /// Makes an instance of a block without its views. `outer` is the block around it in the source.
    pub(super) fn new_block(
        &self,
        outer: &Rc<Scope>,
        block: BlockId,
        above: &Rc<Scope>,
        level: &Rc<Level>,
    ) -> Rc<Scope> {
        let cells = self.facts.sizes[outer.plan.comp].1[block];
        let scope = Scope::new(
            outer.plan.clone(),
            block,
            cells,
            Some(outer.clone()),
            level.clone(),
            None,
        );
        scope.made.set(self.pass);
        *scope.above.borrow_mut() = Rc::downgrade(above);
        scope
    }

    /// Makes the views of a block, or of the root block of an instance.
    pub(super) fn fill(&mut self, scope: &Rc<Scope>, place: &Place) -> Result<(), Trap> {
        scope.join();
        let plan = scope.plan.clone();
        for kept in &plan.blocks[scope.block].kept {
            let value = self.run_let(kept, scope)?;
            scope.cells[kept.index as usize].value.replace(value);
        }
        let mut items = Vec::with_capacity(plan.blocks[scope.block].views.len());
        for view in &plan.blocks[scope.block].views {
            items.push(self.make(view, scope, place)?);
        }
        place.moved.set(true);
        scope.contents.replace(items);
        Ok(())
    }

    /// Runs the code of a `let` that functions name. It belongs to the instance, whatever theme the view around the block has.
    pub(super) fn run_let(&mut self, kept: &KeptLet, scope: &Rc<Scope>) -> Result<Value, Trap> {
        let theme = std::mem::take(&mut self.theme_now);
        let value = self.run_part(&kept.value, Some(scope), None);
        self.theme_now = theme;
        value
    }

    fn make_all(
        &mut self,
        views: &[ViewPlan],
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Vec<Item>, Trap> {
        views
            .iter()
            .map(|view| self.make(view, scope, place))
            .collect()
    }

    /// Whether a view waits for the size of the instance that it belongs to.
    pub(super) fn must_wait(&self, view: &ViewPlan, scope: &Scope) -> bool {
        view.waits() && !scope.inst().is_sized.get()
    }

    /// Makes one view.
    pub(super) fn make(
        &mut self,
        view: &ViewPlan,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Item, Trap> {
        if self.must_wait(view, scope) {
            scope.flags.set(scope.flags.get().and(Flags::WAITS));
            return Ok(match &place.root {
                Some(_) => Item::StandIn(self.make_stand_in(scope, place)?),
                None => Item::Waiting,
            });
        }
        let theme = self.enter_theme(scope, place);
        let item = self.make_now(view, scope, place);
        self.theme_now = theme;
        item
    }

    fn make_now(
        &mut self,
        view: &ViewPlan,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Item, Trap> {
        Ok(match view {
            ViewPlan::Node(plan) => Item::Node(
                self.make_node(plan, scope, place)
                    .map_err(|trap| trap.at(plan.span))?,
            ),
            ViewPlan::Comp(usage) => {
                Item::Comp(self.make_instance(usage, Some(scope), None, Some(scope), place)?)
            }
            ViewPlan::If(_) | ViewPlan::Match(_) => {
                let mut item = Item::Choice(None, None);
                self.choose(view, &mut item, scope, place)?;
                item
            }
            ViewPlan::For(plan) => {
                let mut items = Items::default();
                self.show_items(plan, &mut items, scope, place)?;
                Item::For(Box::new(items))
            }
            ViewPlan::Slot(plan) => {
                let value = self.run_part(&plan.value, Some(scope), None)?;
                let mut shown = Shown::Nothing;
                self.show(&mut shown, value, scope, place)?;
                Item::Slot(shown)
            }
            ViewPlan::Context {
                context,
                value,
                body,
            } => {
                let value = self.run_part(value, Some(scope), None)?;
                let cell = Rc::new(ContextCell {
                    value: value.into(),
                    ..ContextCell::default()
                });
                let level = Level::new(
                    Some(place.level.clone()),
                    vec![Entry::Context(*context, cell)],
                    None,
                );
                let block = self.new_block(scope, *body, scope, &level);
                self.fill(&block, &place.with(level))?;
                Item::Provide(block, None)
            }
            ViewPlan::Service {
                service,
                plan,
                body,
            } => {
                let provided = Provided::new(How::Plan(plan.clone(), Some(scope.clone())));
                *provided.above.borrow_mut() = Rc::downgrade(scope);
                let level = Level::new(
                    Some(place.level.clone()),
                    vec![Entry::Service(*service, provided.clone())],
                    None,
                );
                let block = self.new_block(scope, *body, scope, &level);
                self.fill(&block, &place.with(level))?;
                Item::Provide(block, Some(provided))
            }
        })
    }

    /// Makes a node with everything in it.
    #[inline(never)]
    fn make_node(
        &mut self,
        plan: &Rc<NodePlan>,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Rc<NodeView>, Trap> {
        let window = place.window;
        let style = self.style_for(window, plan.layer.style)?;
        // A component that is a part of a text, and that a window shows without one around it, as a preview does.
        let kind = match plan.kind {
            NodeKind::Span if place.is_all_of_a_window() => NodeKind::Text,
            kind => kind,
        };
        let is_live = self.is_live;
        let scene = self.scene_of(window);
        if kind == NodeKind::SceneView || kind.is_thing() {
            scene.use_space(match is_live {
                true => || Box::new(mosaic_space::Space::beside_with_card()),
                false => || Box::new(mosaic_space::Space::new()),
            });
        }
        let id = scene.create(kind, style);
        let level = self.level_of(plan, scope, place)?;
        if let Some(level) = &level {
            self.use_theme(window, id, level);
        }
        let theme = level
            .as_ref()
            .map(|level| std::mem::replace(&mut self.theme_now, InForce::on(level)));
        // Everything in it is new, as the node is for whatever is around it, so both have the same to say about what has changed.
        let inside = Place {
            level: level.as_ref().unwrap_or(&place.level).clone(),
            root: None,
            window,
            moved: place.moved.clone(),
        };
        let inner = match &plan.inner {
            Some(usage) => {
                Some(self.make_instance(usage, Some(scope), None, Some(scope), &inside)?)
            }
            None => None,
        };
        self.apply_all(window, id, 0, &plan.layer, Some(scope), None)?;
        let view = Rc::new(NodeView {
            id,
            scope: scope.clone(),
            plan: Some(plan.clone()),
            children: Vec::new().into(),
            inner,
            gestures: Vec::new().into(),
            root: place.root.clone(),
            sized: Vec::new().into(),
            asking: Vec::new().into(),
            level,
            is_fresh: false.into(),
            presses: Vec::new().into(),
        });
        for gesture in &plan.layer.gestures {
            let gesture = self.make_instance(gesture, Some(scope), None, Some(scope), &inside)?;
            view.gestures.borrow_mut().push(gesture);
        }
        self.settle_in(&view, place)?;
        self.listen(window, id, &plan.layer);
        if let [ViewPlan::For(items)] = &plan.children[..]
            && plan.can_be_lazy
            && self.is_lazy(window, id)
        {
            let items = self.lazy_items(items, id, scope, window)?;
            view.children.replace(vec![Item::For(Box::new(items))]);
        } else {
            let children = self.make_all(&plan.children, scope, &inside)?;
            let scene = self.scene_of(window);
            nodes_of(&children, &mut |child| scene.insert(id, child, None));
            view.children.replace(children);
        }
        if let Some(theme) = theme {
            self.theme_now = theme;
        }
        Ok(view)
    }

    fn listen(&mut self, window: u32, node: NodeId, layer: &LayerPlan) {
        if layer.events.is_empty() && layer.gestures.is_empty() {
            return;
        }
        let scene = self.scene_of(window);
        for event in layer.events.iter() {
            scene.listen(node, event);
        }
        // Whatever phases a gesture has, it must know which presses are there.
        if !layer.gestures.is_empty() {
            for event in [
                EventId::PointerDown,
                EventId::PointerUp,
                EventId::PointerCancel,
            ] {
                scene.listen(node, event);
            }
        }
    }

    pub(super) fn is_lazy(&mut self, window: u32, node: NodeId) -> bool {
        self.scene_of(window).prop(node, PropId::Lazy) == mosaic_scene::Value::Bool(true)
    }

    /// Does what every new node needs: what calls add to it, and what is known about it by its number.
    fn settle_in(&mut self, view: &Rc<NodeView>, place: &Place) -> Result<(), Trap> {
        let (window, id) = (place.window, view.id);
        for root in place.root.iter().flat_map(|root| root.chain()) {
            root.node.set(Some(id));
            let instance = root.instance.borrow().upgrade();
            if let Some(outer) = root.outer() {
                // The code of the call has the theme of the place where the component is.
                let theme = instance
                    .as_ref()
                    .map(|instance| InForce::on(&instance.level))
                    .unwrap_or_default();
                let theme = std::mem::replace(&mut self.theme_now, theme);
                let style = self.style_for(window, outer.style)?;
                let layer = self.scene_of(window).add_layer(id, style);
                root.layer.set(layer);
                if let Some(instance) = instance.as_ref().filter(|_| outer.theme.is_some()) {
                    self.use_theme_around(window, id, layer, &instance.level);
                }
                self.apply_all(window, id, layer, outer, root.site.as_ref(), Some(root))?;
                let inside = Place::inside(&place.level, window);
                for gesture in &outer.gestures {
                    let given = root.given.borrow().clone();
                    let gesture = self.make_instance(
                        gesture,
                        root.site.as_ref(),
                        given,
                        instance.as_ref(),
                        &inside,
                    )?;
                    root.gestures.borrow_mut().push(gesture);
                }
                self.listen(window, id, outer);
                self.theme_now = theme;
            }
            if let Some(instance) = instance {
                if instance.plan.uses_state {
                    view.asking.borrow_mut().push(instance.clone());
                }
                if instance.plan.uses_size.any() {
                    view.sized.borrow_mut().push(instance);
                }
            }
        }
        if let Some(inner) = view
            .inner
            .as_ref()
            .filter(|inner| inner.plan.uses_size.any())
        {
            view.sized.borrow_mut().push(inner.clone());
        }
        if let Some(root) = view
            .inner
            .as_ref()
            .and_then(|inner| inner.inst().root.as_ref())
        {
            root.node.set(Some(id));
        }
        for instance in view.sized.borrow().iter() {
            let Sides { width, height } = instance.plan.uses_size;
            let inst = instance.inst();
            if inst.is_sized.get() {
                // Its root was another node before.
                let (w, h) = inst.size.get();
                let told = inst.resized_in.get() == self.frame_count;
                self.scene_of(window).watch_size_after(
                    id,
                    width,
                    height,
                    Size::new(w as f32, h as f32),
                    told,
                );
            } else {
                self.scene_of(window).watch_size(id, width, height);
            }
        }
        if let Some(inner) = view.inner.as_ref().filter(|inner| inner.plan.uses_state) {
            view.asking.borrow_mut().push(inner.clone());
        }
        if !view.asking.borrow().is_empty() {
            // Its root was another node before if something holds already.
            let holds = |scope: &Rc<Scope>| scope.inst().state.get() != 0;
            let held = view.asking.borrow().iter().any(holds);
            self.scene_of(window).watch_state(id, held);
        }
        self.begin_carrying(window, view)?;
        if view.listens(EventId::Appear) || view.listens(EventId::Disappear) {
            view.is_fresh.set(true);
            view.scope.flag(Flags::FRESH);
        }
        self.remember_node(window, view);
        Ok(())
    }

    /// Makes a box in place of the root view of a component that waits for its size.
    fn make_stand_in(&mut self, scope: &Rc<Scope>, place: &Place) -> Result<Rc<NodeView>, Trap> {
        let style = self.stand_in_style(scope, place.window)?;
        let id = self.scene_of(place.window).create(NodeKind::Box, style);
        let view = Rc::new(self.plain_view(id, scope, place));
        self.settle_in(&view, place)?;
        Ok(view)
    }

    /// Makes text in a slot.
    pub(super) fn make_text(
        &mut self,
        text: &Str,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Rc<NodeView>, Trap> {
        let style = self.text_style(place.window);
        let scene = self.scene_of(place.window);
        let id = scene.create(NodeKind::Text, style);
        scene.set(id, 0, 0, mosaic_scene::Value::Str(text.clone()));
        let view = Rc::new(self.plain_view(id, scope, place));
        self.settle_in(&view, place)?;
        Ok(view)
    }

    fn plain_view(&self, id: NodeId, scope: &Rc<Scope>, place: &Place) -> NodeView {
        NodeView {
            id,
            scope: scope.clone(),
            plan: None,
            children: Vec::new().into(),
            inner: None,
            gestures: Vec::new().into(),
            root: place.root.clone(),
            sized: Vec::new().into(),
            asking: Vec::new().into(),
            level: None,
            is_fresh: false.into(),
            presses: Vec::new().into(),
        }
    }

    /// Brings a slot up to date with the value that it shows.
    pub(super) fn show(
        &mut self,
        shown: &mut Shown,
        value: Value,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        let view = match value.into_option() {
            Some(Value::View(view)) => Some(view),
            Some(Value::Str(text)) => Some(Rc::new(View::Text(text))),
            _ => None,
        };
        match (&*shown, view.as_deref()) {
            (Shown::Nothing, None) => return Ok(()),
            (Shown::Text(node), Some(View::Text(text))) => {
                let id = node.id;
                self.scene_of(place.window)
                    .set(id, 0, 0, mosaic_scene::Value::Str(text.clone()));
                return Ok(());
            }
            (Shown::Block(block), Some(View::Block(new)))
                if block.block == new.block
                    && block
                        .outer
                        .as_ref()
                        .is_some_and(|outer| Rc::ptr_eq(outer, &new.scope)) =>
            {
                let plan = block.plan.clone();
                let params = plan.blocks[block.block].params.iter().copied();
                self.rebind(block, params.zip(new.args.iter().cloned()));
                return Ok(());
            }
            (Shown::Comp(instance, old), Some(View::Comp(new)))
                if Rc::ptr_eq(&old.usage, &new.usage)
                    && same_scope(old.scope.as_ref(), new.scope.as_ref()) =>
            {
                let (instance, new) = (instance.clone(), new.clone());
                self.give_again(&instance, &new, place)?;
                *shown = Shown::Comp(instance, new);
                return Ok(());
            }
            _ => {}
        }
        let old = std::mem::take(shown);
        self.let_go(&[Item::Slot(old)], place.window)?;
        place.moved.set(true);
        *shown = match view.as_deref() {
            None => Shown::Nothing,
            Some(View::Text(text)) => Shown::Text(self.make_text(text, scope, place)?),
            Some(View::Block(new)) => {
                let block = self.new_block(&new.scope, new.block, scope, &place.level);
                let plan = block.plan.clone();
                for (param, value) in plan.blocks[new.block].params.iter().zip(new.args.iter()) {
                    block.cells[*param as usize].value.replace(value.clone());
                }
                self.fill(&block, place)?;
                Shown::Block(block)
            }
            Some(View::Comp(made)) => {
                let instance = self.make_instance(
                    &made.usage,
                    made.scope.as_ref(),
                    Some(made.clone()),
                    Some(scope),
                    place,
                )?;
                Shown::Comp(instance, made.clone())
            }
        };
        Ok(())
    }

    /// What an `if` or `match` shows: which block, counted in the plan, and an instance of it with the names that it binds.
    fn choice(
        &mut self,
        view: &ViewPlan,
        scope: &Rc<Scope>,
        level: &Rc<Level>,
    ) -> Result<Option<(u32, Rc<Scope>)>, Trap> {
        match view {
            ViewPlan::If(plan) => {
                // Without names in the condition, the block is only needed if it holds.
                let block = |rt: &Self| rt.new_block(scope, plan.then, scope, level);
                let with_names = plan.binds.then(|| block(self));
                let home = with_names.as_ref().unwrap_or(scope);
                let holds = self.evaluate_for(&plan.cond, home, scope)?.as_bool();
                Ok(match plan.or_else {
                    _ if holds => Some((0, with_names.unwrap_or_else(|| block(self)))),
                    Some(other) => Some((1, self.new_block(scope, other, scope, level))),
                    None => None,
                })
            }
            ViewPlan::Match(plan) => {
                let value = self.run_part(&plan.value, Some(scope), None)?;
                plan.guards
                    .iter()
                    .for_each(|guard| self.note_run(scope, guard.at));
                for (at, arm) in plan.arms.iter().enumerate() {
                    let block = self.new_block(scope, arm.body, scope, level);
                    if !self.bind(&arm.pattern, &block, value.clone())? {
                        continue;
                    }
                    if let Some(guard) = arm.guard
                        && !self.evaluate(&plan.guards[guard].code, &block)?.as_bool()
                    {
                        continue;
                    }
                    return Ok(Some((at as u32, block)));
                }
                Ok(None)
            }
            _ => unreachable!("only `if` and `match` choose"),
        }
    }

    /// Runs a piece of code of `scope` in a block inside of it.
    pub(super) fn evaluate_for(
        &mut self,
        part: &crate::plan::Part,
        home: &Rc<Scope>,
        scope: &Rc<Scope>,
    ) -> Result<Value, Trap> {
        let value = self.evaluate(&part.code, home)?;
        self.note_run(scope, part.at);
        Ok(value)
    }

    /// Brings an `if` or `match` up to date.
    pub(super) fn choose(
        &mut self,
        view: &ViewPlan,
        item: &mut Item,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<(), Trap> {
        let chosen = self.choice(view, scope, &place.level)?;
        let Item::Choice(which, shown) = item else {
            unreachable!("an `if` stays one")
        };
        if let (Some(old), Some(block), Some((new, fresh))) = (&which, &shown, &chosen)
            && old == new
        {
            let plan = block.plan.clone();
            let params = plan.blocks[block.block].params.iter();
            self.rebind(
                block,
                params.map(|param| (*param, fresh.cells[*param as usize].value.take())),
            );
            return Ok(());
        }
        if which.is_none() && chosen.is_none() {
            return Ok(());
        }
        let old = Item::Choice(which.take(), shown.take());
        self.let_go(&[old], place.window)?;
        place.moved.set(true);
        if let Some((new, block)) = chosen {
            self.fill(&block, place)?;
            *item = Item::Choice(Some(new), Some(block));
        }
        Ok(())
    }
}

fn same_scope(a: Option<&Rc<Scope>>, b: Option<&Rc<Scope>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}
