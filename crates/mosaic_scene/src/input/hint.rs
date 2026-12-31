//! Layers with `hover_only`, such as tooltips. Each is attached to a view, its anchor, and shown while that is the
//! innermost one around the pointer that has such a layer, or the one around the focus if somebody has brought that there. The pointer can go
//! onto the layer, and Escape closes it.

use mosaic_abi::{Interaction, PropId};

use crate::{NodeId, Scene, Value};

/// How long the pointer has to be there, in ms.
const DELAY: f64 = 400.0;

#[derive(Default)]
pub(super) struct Hint {
    pointer: Option<Resting>,
    /// The anchor around what somebody has brought the focus to.
    focus: Option<Anchor>,
}

/// The anchor around the pointer.
#[derive(Clone, Copy)]
struct Resting {
    anchor: Anchor,
    /// When the pointer came.
    since: f64,
    /// It was there long enough.
    long: bool,
}

#[derive(Clone, Copy)]
struct Anchor {
    view: NodeId,
    /// Something was pressed since then, so nothing is shown before the pointer or the focus comes again.
    closed: bool,
}

impl Hint {
    fn shows(&self, view: NodeId) -> bool {
        let by_pointer = self.pointer.filter(|p| p.long).map(|p| p.anchor);
        [by_pointer, self.focus]
            .into_iter()
            .flatten()
            .any(|anchor| anchor.view == view && !anchor.closed)
    }
}

impl Scene {
    /// Finds out which hints have to be shown.
    pub(super) fn update_hints(&mut self, now: f64) {
        let pointer = self.anchor_of_pointed_hint();
        let pointer =
            pointer.or_else(|| self.anchor_in(&self.input.hover.chain, Interaction::Hovered));
        let focus = match self.input.focus.by_person {
            true => self.anchor_in(&self.input.focus.chain, Interaction::Focused),
            false => None,
        };
        let hint = &mut self.input.hint;
        let before = (
            hint.pointer.is_some_and(|p| p.long && !p.anchor.closed),
            hint.focus.map(|anchor| anchor.view),
        );
        match (pointer, &mut hint.pointer) {
            (Some(view), Some(at)) if at.anchor.view == view => {
                at.long |= now >= at.since + DELAY;
            }
            (view, at) => {
                *at = view.map(|view| Resting {
                    anchor: Anchor {
                        view,
                        closed: false,
                    },
                    since: now,
                    long: false,
                });
            }
        }
        if focus != hint.focus.map(|anchor| anchor.view) {
            hint.focus = focus.map(|view| Anchor {
                view,
                closed: false,
            });
        }
        let after = (
            hint.pointer.is_some_and(|p| p.long && !p.anchor.closed),
            hint.focus.map(|anchor| anchor.view),
        );
        self.layers_stale |= before != after;
    }

    /// The anchor of the layer that the pointer has made come and is on now, or in the gap on the way to it. Nobody can press the layer, so
    /// what is behind it is hit and hovered.
    fn anchor_of_pointed_hint(&self) -> Option<NodeId> {
        let at = self.input.hover.at?;
        let resting = self.input.hint.pointer?;
        let view = resting.anchor.view;
        if !resting.long || resting.anchor.closed {
            return None;
        }
        let (corner, size) = self.rect(view)?;
        let is_on = |layer: NodeId| {
            let gap = match self.prop(layer, PropId::Gap) {
                Value::F32(gap) => gap,
                _ => 0.0,
            };
            self.rect(layer).is_some_and(|(start, own)| {
                is_reached(at.x, (start.x, own.width), (corner.x, size.width), gap)
                    && is_reached(at.y, (start.y, own.height), (corner.y, size.height), gap)
            })
        };
        let mut layers = self.layers.iter().map(|&ix| self.nodes.id(ix));
        let is_pointed = layers.any(|layer| {
            self.parent(layer) == Some(view)
                && self.prop(layer, PropId::HoverOnly) == Value::Bool(true)
                && is_on(layer)
        });
        is_pointed.then_some(view)
    }

    /// Whether a hint is there only because the pointer is on it. For tests.
    #[cfg(test)]
    pub(crate) fn hint_stays(&self) -> bool {
        let anchor = self.anchor_of_pointed_hint();
        anchor.is_some_and(|view| !self.input.hover.chain.contains(&view))
    }

    /// The innermost view of a chain that has such a layer. All views of the chain have this state.
    fn anchor_in(&self, chain: &[NodeId], state: Interaction) -> Option<NodeId> {
        let hints = self.layers.iter().filter_map(|&ix| {
            let node = &self.nodes[ix];
            let parent = self.nodes.parent(ix)?;
            let hint = node.layer()?.hover_only && self.nodes[parent].is(state);
            let id = self.nodes.id(parent);
            hint.then(|| chain.iter().position(|&other| other == id))?
        });
        hints.min().map(|at| chain[at])
    }

    /// Something was pressed, or Escape closes them. True if one was shown.
    pub(super) fn close_hints(&mut self) -> bool {
        let hint = &mut self.input.hint;
        let pointer = hint.pointer.iter_mut().map(|p| (p.long, &mut p.anchor));
        let focus = hint.focus.iter_mut().map(|anchor| (true, anchor));
        let mut was_shown = false;
        for (has_come, anchor) in pointer.chain(focus) {
            was_shown |= has_come && !anchor.closed;
            anchor.closed = true;
        }
        self.layers_stale |= was_shown;
        was_shown
    }

    pub(super) fn next_hint(&self) -> Option<f64> {
        let at = self.input.hint.pointer?;
        (!at.long && !at.anchor.closed).then_some(at.since + DELAY)
    }
}

/// Whether a point is on a layer along one axis, or between the layer and its anchor if there is no more than the gap. The other sides of the
/// layer lead nowhere. Each is its start and its length.
fn is_reached(at: f32, layer: (f32, f32), anchor: (f32, f32), gap: f32) -> bool {
    /// A layer that comes may still be a little smaller, and so further away.
    const SLACK: f32 = 2.0;
    let (start, end) = (layer.0, layer.0 + layer.1);
    let is_near = |distance: f32| (0.0..=gap + SLACK).contains(&distance);
    let (before, after) = (anchor.0 + anchor.1, anchor.0);
    let from = if is_near(start - before) {
        before
    } else {
        start
    };
    let to = if is_near(after - end) { after } else { end };
    (from..=to).contains(&at)
}

/// Whether a layer is shown now. Only those with `hover_only` may not be.
pub(crate) fn layer_is_open(scene: &Scene, ix: u32) -> bool {
    if !scene.nodes[ix].layer().is_some_and(|l| l.hover_only) {
        return true;
    }
    let parent = scene.nodes.parent(ix);
    parent.is_some_and(|parent| scene.input.hint.shows(scene.nodes.id(parent)))
}
