//! Nodes of the scenes: their styles, what the program computes for them, and which view has which node.

use std::rc::Rc;

use mosaic_abi::{PropId, ValueKind};
use mosaic_base::Idx;
use mosaic_ir::style as ir;
use mosaic_scene::{Cond, NodeId, Scene, StyleDef, StyleId, StyleRule, StyleValue};

use super::Runtime;
use super::convert::{lasting, to_scene, wants_motion};
use crate::instance::Scope;
use crate::plan::{CompPlan, LayerPlan, NodePlan, SlotCode, SlotValue, UsePlan, ViewPlan};
use crate::views::{NodeView, Place, Root};
use crate::{Code, Str, Trap, Value};

/// The attributes that say how much room a view takes.
const SIZES: [PropId; 6] = [
    PropId::Width,
    PropId::Height,
    PropId::MinWidth,
    PropId::MaxWidth,
    PropId::MinHeight,
    PropId::MaxHeight,
];

impl Runtime {
    /// The scene of a window.
    pub(super) fn scene_of(&mut self, window: u32) -> &mut Scene {
        &mut self.windows[window as usize].scene
    }

    /// Has a screen reader say a text in a window, if that is there. Anything in the program can do that, also in the middle of a turn.
    pub(crate) fn say(&mut self, window: u32, words: Str, urgent: bool) {
        if let Some(window) = self.windows.get_mut(window as usize) {
            window.scene.say(words, urgent);
        }
    }

    /// Remembers which view a node belongs to.
    pub(super) fn remember_node(&mut self, window: u32, view: &Rc<NodeView>) {
        let nodes = &mut self.windows[window as usize].nodes;
        let at = index_of(view.id);
        if nodes.len() <= at {
            nodes.resize_with(at + 1, || None);
        }
        nodes[at] = Some(view.clone());
    }

    pub(super) fn forget_node(&mut self, window: u32, view: &NodeView) {
        let nodes = &mut self.windows[window as usize].nodes;
        if let Some(place) = nodes
            .get_mut(index_of(view.id))
            .filter(|n| n.as_ref().is_some_and(|n| n.id == view.id))
        {
            place.take();
        }
        for root in view.root.iter().flat_map(|root| root.chain()) {
            if root.node.get() == Some(view.id) {
                root.node.set(None);
                root.gestures.take();
            }
        }
        for asking in view.asking.borrow().iter() {
            if !asking.gone.get() && asking.inst().state.get() != 0 {
                self.rootless.push(Rc::downgrade(asking));
            }
        }
    }

    /// The view that a node belongs to.
    pub(super) fn view_of(&self, window: u32, node: NodeId) -> Option<Rc<NodeView>> {
        let view = self
            .windows
            .get(window as usize)?
            .nodes
            .get(index_of(node))?
            .as_ref()?;
        (view.id == node).then(|| view.clone())
    }

    /// A style of the program in the scene of a window.
    pub(super) fn style_for(&mut self, window: u32, style: ir::StyleId) -> Result<StyleId, Trap> {
        let at = style.index();
        if let Some(Some(known)) = self.windows[window as usize].styles.get(at) {
            return Ok(*known);
        }
        let style = self.facts.styles.borrow().list()[style].clone();
        self.check_tokens(window, &style.tokens())?;
        let def = self.style_def(&style);
        let made = self.scene_of(window).define_style(def);
        let styles = &mut self.windows[window as usize].styles;
        if styles.len() <= at {
            styles.resize(at + 1, None);
        }
        styles[at] = Some(made);
        Ok(made)
    }

    fn style_def(&mut self, style: &ir::Style) -> StyleDef {
        // These are computed, though the program has a constant there.
        let mut themed = crate::plan::themed(&self.program, style).into_iter();
        let mut values = |rt: &mut Self, list: &[(PropId, ir::StyleValue)]| {
            let value = |(prop, value): &(PropId, ir::StyleValue)| {
                let value = match value {
                    ir::StyleValue::Const(constant) => {
                        let value = crate::compile::constant::value(&rt.program, constant.expr())
                            .unwrap_or(Value::None);
                        let slot = if wants_motion(&value) && prop.kind() == ValueKind::Transition {
                            themed.next()
                        } else {
                            None
                        };
                        match slot {
                            Some((slot, ..)) => StyleValue::Slot(slot),
                            None => StyleValue::Const(lasting(&value, prop.kind(), &mut rt.images)),
                        }
                    }
                    ir::StyleValue::Token(token) => StyleValue::Token(token.index() as u32),
                    ir::StyleValue::Slot(index) => StyleValue::Slot(*index),
                };
                (*prop, value)
            };
            list.iter().map(value).collect::<Vec<_>>()
        };
        let base = values(self, &style.base);
        let rules = style
            .rules
            .iter()
            .map(|rule| StyleRule {
                cond: cond(&rule.cond),
                values: values(self, &rule.values),
            })
            .collect();
        StyleDef { base, rules }
    }

    /// The style for text in a slot: the text is its only slot.
    pub(super) fn text_style(&mut self, window: u32) -> StyleId {
        if let Some(style) = self.windows[window as usize].text_style {
            return style;
        }
        let base = vec![(PropId::Text, StyleValue::Slot(0))];
        let style = self.scene_of(window).define_style(StyleDef {
            base,
            rules: Vec::new(),
        });
        self.windows[window as usize].text_style = Some(style);
        style
    }

    /// The style for the box in place of a root view that waits for its size: what all views that could be there say about their size.
    pub(super) fn stand_in_style(
        &mut self,
        scope: &Rc<Scope>,
        window: u32,
    ) -> Result<StyleId, Trap> {
        let plan = scope.plan.clone();
        let def = match plan.stand_in.get() {
            Some(def) => def.clone(),
            None => {
                let mut found = Vec::new();
                self.roots(&plan, mosaic_ir::BlockId(0), &mut found, 0)?;
                let mut base = found.first().cloned().unwrap_or_default();
                base.retain(|entry| found.iter().all(|other| other.contains(entry)));
                plan.stand_in
                    .get_or_init(|| StyleDef {
                        base,
                        rules: Vec::new(),
                    })
                    .clone()
            }
        };
        Ok(self.scene_of(window).define_style(def))
    }

    /// What each view that can be the root view says about its size.
    fn roots(
        &mut self,
        plan: &Rc<CompPlan>,
        block: mosaic_ir::BlockId,
        found: &mut Vec<Vec<(PropId, StyleValue)>>,
        depth: u32,
    ) -> Result<(), Trap> {
        let Some(block) = plan.blocks.get(block) else {
            return Ok(());
        };
        for view in &block.views {
            match view {
                ViewPlan::Node(node) => found.push(self.sizes_of(&node.layer)),
                ViewPlan::Comp(usage) if depth < 100 => self.roots_of_call(usage, found, depth)?,
                ViewPlan::Comp(_) => {}
                ViewPlan::If(choice) => {
                    self.roots(plan, choice.then, found, depth)?;
                    if let Some(other) = choice.or_else {
                        self.roots(plan, other, found, depth)?;
                    }
                }
                ViewPlan::Match(choice) => {
                    for arm in &choice.arms {
                        self.roots(plan, arm.body, found, depth)?;
                    }
                }
                ViewPlan::For(items) => self.roots(plan, items.body, found, depth)?,
                // Nobody knows what it shows.
                ViewPlan::Slot(_) => {}
                ViewPlan::Context { body, .. } | ViewPlan::Service { body, .. } => {
                    self.roots(plan, *body, found, depth)?
                }
            }
        }
        Ok(())
    }

    fn roots_of_call(
        &mut self,
        usage: &UsePlan,
        found: &mut Vec<Vec<(PropId, StyleValue)>>,
        depth: u32,
    ) -> Result<(), Trap> {
        let inner = self.plan(usage.comp)?;
        let from = found.len();
        self.roots(&inner, mosaic_ir::BlockId(0), found, depth + 1)?;
        let Some(outer) = &usage.outer else {
            return Ok(());
        };
        for (prop, value) in self.sizes_of(outer) {
            for root in &mut found[from..] {
                match root.binary_search_by_key(&prop, |(p, _)| *p) {
                    Ok(at) => root[at].1 = value.clone(),
                    Err(at) => root.insert(at, (prop, value.clone())),
                }
            }
        }
        Ok(())
    }

    /// The attributes for the size that always apply and have a value that doesn't depend on the program.
    fn sizes_of(&mut self, layer: &LayerPlan) -> Vec<(PropId, StyleValue)> {
        let style = self.facts.styles.borrow().list()[layer.style].clone();
        let def = self.style_def(&style);
        let wanted = |(prop, value): &(PropId, StyleValue)| {
            SIZES.contains(prop) && !matches!(value, StyleValue::Slot(_))
        };
        def.base.into_iter().filter(wanted).collect()
    }

    /// Runs all code of a style layer and gives the results to the scene.
    pub(super) fn apply_all(
        &mut self,
        window: u32,
        node: NodeId,
        layer: u8,
        plan: &LayerPlan,
        scope: Option<&Rc<Scope>>,
        root: Option<&Rc<Root>>,
    ) -> Result<(), Trap> {
        for slot in &plan.slots {
            let value = match &slot.source {
                SlotValue::Code(part) => self.run_part(part, scope, root)?,
                SlotValue::Width(widths, at) => {
                    let scope = scope.expect("only components have a width");
                    self.note_run(scope, *at);
                    Value::Bool(widths.contains(self.size_of(scope).0 as f32))
                }
            };
            self.set_slot(window, node, layer, slot, &value, scope)?;
        }
        Ok(())
    }

    /// Gives the scene one computed value.
    pub(super) fn set_slot(
        &mut self,
        window: u32,
        node: NodeId,
        layer: u8,
        slot: &SlotCode,
        value: &Value,
        scope: Option<&Rc<Scope>>,
    ) -> Result<(), Trap> {
        if self.is_traced() {
            self.trace_slot(window, node, layer, slot.index, value);
        }
        if let Some(some) = slot.some {
            let is_there = !matches!(value, Value::None);
            self.scene_of(window)
                .set(node, layer, some, mosaic_scene::Value::Bool(is_there));
            if !is_there {
                return Ok(());
            }
        }
        let usual = match slot.kind {
            ValueKind::Transition if wants_motion(value) => {
                self.usual_motion(scope, slot.leaves)?
            }
            _ => None,
        };
        let value = to_scene(value, slot.kind, usual, &mut self.images);
        self.scene_of(window).set(node, layer, slot.index, value);
        Ok(())
    }

    /// The level for what is in a node, if it has another theme.
    pub(super) fn level_of(
        &mut self,
        plan: &NodePlan,
        scope: &Rc<Scope>,
        place: &Place,
    ) -> Result<Option<Rc<crate::instance::Level>>, Trap> {
        self.themed_level(plan.layer.theme.as_ref(), Some(scope), None, &place.level)
    }

    /// Whether a component can be used with values only for these properties, as the content of a window.
    pub(super) fn needs_nothing_but(
        &self,
        comp: mosaic_ir::CompId,
        given: &[mosaic_ir::CellId],
    ) -> Result<(), Trap> {
        let comp = &self.program.comps[comp];
        match comp
            .props
            .iter()
            .find(|prop| prop.default.is_none() && !given.contains(&prop.cell))
        {
            Some(prop) => {
                let (name, prop) = (comp.name, comp.cells[prop.cell].name);
                Err(Trap::new(
                    Code::Unsupported,
                    format!("`{name}` needs a value for `{prop}`"),
                )
                .at(comp.span))
            }
            None => Ok(()),
        }
    }
}

/// Where the scene keeps a node.
fn index_of(node: NodeId) -> usize {
    (node.to_u64() & u64::from(u32::MAX)) as usize
}

fn cond(from: &ir::Cond) -> Cond {
    match from {
        ir::Cond::Interaction(what) => Cond::Interaction(*what),
        ir::Cond::Dark => Cond::Dark,
        ir::Cond::ReducedMotion => Cond::ReducedMotion,
        ir::Cond::CanHover => Cond::CanHover,
        ir::Cond::SelfWidth(widths) => Cond::SelfWidth(widths.from, widths.below),
        ir::Cond::WindowWidth(widths) => Cond::WindowWidth(widths.from, widths.below),
        ir::Cond::Slot(index) => Cond::Slot(*index),
        ir::Cond::Not(inner) => Cond::Not(Box::new(cond(inner))),
        ir::Cond::All(parts) => Cond::All(parts.iter().map(cond).collect()),
        ir::Cond::Any(parts) => Cond::Any(parts.iter().map(cond).collect()),
    }
}
