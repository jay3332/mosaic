//! Which element of HTML each view is.

use std::collections::HashSet;

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::{Layer, Style};
use mosaic_ir::{Attr, CompId};

use super::super::element::{self, Element};
use super::{NodeIx, Plan, What};

impl<'p> Plan<'p> {
    /// Whether a view has something wherever its component is used: by itself, or because each of the calls gives it to it.
    fn always(&self, id: NodeIx, has: &dyn Fn(&Layer<'p>, &Style) -> bool) -> bool {
        let of = &self.nodes[id];
        if has(&of.layer, &of.style) {
            return true;
        }
        if !of.calls.iter().any(|id| {
            self.uses[*id]
                .outer
                .as_ref()
                .is_some_and(|(l, s)| has(l, s))
        }) {
            return false;
        }
        let mut seen = HashSet::from([of.comp]);
        self.is_root(of.comp, What::Node(id)) && self.always_given(of.comp, has, &mut seen)
    }

    /// The same for the root of a component.
    fn always_given(
        &self,
        comp: CompId,
        has: &dyn Fn(&Layer<'p>, &Style) -> bool,
        seen: &mut HashSet<CompId>,
    ) -> bool {
        if self.starts.contains(&comp) {
            return false;
        }
        let mut uses = self.uses_of.get(&comp).into_iter().flatten();
        uses.all(|&id| {
            let of = &self.uses[id];
            if of
                .outer
                .as_ref()
                .is_some_and(|(layer, style)| has(layer, style))
            {
                return true;
            }
            self.is_root(of.comp, What::Use(id))
                && seen.insert(of.comp)
                && self.always_given(of.comp, has, seen)
        })
    }

    /// Where keys pick something up: grips, and views with `carry` that have none in them. They can have the focus.
    fn decide_picks(
        &self,
        facts: &mut IndexVec<NodeIx, element::Facts>,
        children: &IndexVec<NodeIx, Vec<NodeIx>>,
    ) -> IndexVec<NodeIx, u8> {
        let has_carry = |attrs: &[Attr]| attrs.iter().any(|attr| attr.prop == PropId::Carry);
        let carries: IndexVec<NodeIx, bool> = (self.nodes.iter())
            .map(|of| {
                let mut calls = of.calls.iter().map(|id| &self.uses[*id].usage.outer);
                has_carry(&of.node.attrs) || calls.any(|attrs| has_carry(attrs))
            })
            .collect();
        let has_grip = |id: NodeIx| {
            let mut seen = HashSet::new();
            let mut waiting = children[id].clone();
            while let Some(id) = waiting.pop() {
                // One in a layer isn't always there, and what is carried by itself has its own.
                if facts[id].is_layer || carries[id] || !seen.insert(id) {
                    continue;
                }
                if facts[id].is_grip {
                    return true;
                }
                waiting.extend(children[id].iter().copied());
            }
            false
        };
        let picks: Vec<bool> = (self.nodes.indices())
            .map(|id| facts[id].is_grip || carries[id] && !has_grip(id))
            .collect();
        (facts.iter_mut().zip(picks))
            .map(|(facts, picks)| {
                let is_new = picks && !std::mem::replace(&mut facts.takes_focus, true);
                u8::from(picks) + u8::from(is_new)
            })
            .collect()
    }

    pub(super) fn decide_elements(&mut self, live: &HashSet<usize>) {
        let mut facts = IndexVec::new();
        for (id, of) in self.nodes.iter_enumerated() {
            let calls = of
                .calls
                .iter()
                .filter_map(|id| self.uses[*id].outer.as_ref());
            let calls: Vec<_> = calls.map(|(layer, style)| (layer, style)).collect();
            let sure = element::Sure {
                role: self.always(id, &|_, style| element::has(style, PropId::Role)),
                click: self.always(id, &|layer, _| layer.events.contains(EventId::Click)),
                focusable: self.always(id, &|_, style| element::has(style, PropId::Focusable)),
            };
            facts.push(element::Facts::new(
                self.program,
                of.node,
                &of.layer,
                &of.style,
                &calls,
                sure,
            ));
        }
        let children: IndexVec<NodeIx, Vec<NodeIx>> = self
            .nodes
            .iter()
            .map(|of| self.flat(&of.children))
            .collect();
        let picks = self.decide_picks(&mut facts, &children);
        // What is anywhere in it.
        let mut has_focus = vec![false; self.nodes.len()];
        let mut has_layer = vec![false; self.nodes.len()];
        let mut says = vec![false; self.nodes.len()];
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            // Those inside usually come later.
            for id in self.nodes.indices().rev() {
                let i = id.index();
                let focus = (children[id].iter())
                    .any(|child| facts[*child].takes_focus || has_focus[child.index()]);
                let layer = (children[id].iter())
                    .any(|child| facts[*child].is_layer || has_layer[child.index()]);
                let said =
                    (children[id].iter()).any(|child| facts[*child].says || says[child.index()]);
                goes_on |= focus != has_focus[i] || layer != has_layer[i] || said != says[i];
                has_focus[i] = focus;
                has_layer[i] = layer;
                says[i] = said;
            }
        }
        let is_role = |id: &NodeIx, role: Role| facts[*id].role == Some(role);
        // One that takes its controls along when it is disabled is a `<fieldset>`, which can't be in a `<ul>`.
        let is_item = |id: &NodeIx| {
            is_role(id, Role::ListItem) && !(facts[*id].can_be_disabled && has_focus[id.index()])
        };
        for id in self.nodes.indices() {
            let is_list = is_role(&id, Role::List)
                && !children[id].is_empty()
                && children[id].iter().all(is_item);
            let inside = element::Inside {
                has_focus: has_focus[id.index()],
                has_layer: has_layer[id.index()],
                says: says[id.index()],
                is_list,
            };
            self.nodes[id].element = Element::new(&facts[id], &inside);
        }
        // Items of a list are `<li>` only where every list around them is one.
        let is_inside: HashSet<NodeIx> = children.iter().flatten().copied().collect();
        let mut elsewhere = HashSet::new();
        for id in self.nodes.indices() {
            if self.nodes[id].element.tag != "ul" {
                elsewhere.extend(children[id].iter().copied());
            }
        }
        for id in self.nodes.indices() {
            let is_item =
                is_role(&id, Role::ListItem) && !elsewhere.contains(&id) && is_inside.contains(&id);
            if is_item && self.nodes[id].element.can_be_item {
                self.nodes[id].element.make_item();
            }
        }
        // In a paragraph, a button or a heading there is only text for HTML.
        let mut waiting: Vec<NodeIx> = (self.nodes.indices())
            .filter(|id| self.nodes[*id].element.is_phrasing())
            .flat_map(|id| children[id].iter().copied())
            .collect();
        let mut seen = HashSet::new();
        while let Some(id) = waiting.pop() {
            if seen.insert(id) {
                self.nodes[id].element.make_phrasing();
                waiting.extend(children[id].iter().copied());
            }
        }
        // Views that can't be used because something around them can't.
        let mut disabled: Vec<NodeIx> = (self.nodes.indices())
            .filter(|id| facts[*id].can_be_disabled)
            .flat_map(|id| children[id].iter().copied())
            .collect();
        while let Some(id) = disabled.pop() {
            if !std::mem::replace(&mut self.nodes[id].element.disabled_around, true) {
                disabled.extend(children[id].iter().copied());
            }
        }
        let mut in_pins: Vec<NodeIx> = (self.nodes.indices())
            .filter(|id| self.nodes[*id].node.kind == NodeKind::Pin)
            .flat_map(|id| children[id].iter().copied())
            .collect();
        let mut seen = HashSet::new();
        while let Some(id) = in_pins.pop() {
            if seen.insert(id) {
                self.nodes[id].element.hears = facts[id].hears || facts[id].is_pressed();
                in_pins.extend(children[id].iter().copied());
            }
        }
        for id in self.nodes.indices() {
            let node = super::address(self.nodes[id].node);
            let element = &mut self.nodes[id].element;
            element.picks = picks[id];
            element.focus_inside = has_focus[id.index()];
            element.has_leaving = (children[id].iter()).any(|child| facts[*child].has_exit);
            element.is_live = live.contains(&node);
        }
    }
}
