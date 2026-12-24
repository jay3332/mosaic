//! Layers with `hover_only`, such as tooltips. Each is attached to a view, its anchor, and shown while that is the
//! innermost one around the pointer or the focus that has such a layer.

use mosaic_abi::Interaction;

use crate::{NodeId, Scene};

/// How long the pointer has to be there, in ms.
const DELAY: f64 = 400.0;

#[derive(Default)]
pub(super) struct Hint {
    pointer: Option<Resting>,
    /// The anchor around what got the focus by a key.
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
        let pointer = self.anchor_in(&self.input.hover.chain, Interaction::Hovered);
        let focus = match self.input.focus.visible {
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

    /// Something was pressed.
    pub(super) fn close_hints(&mut self) {
        let hint = &mut self.input.hint;
        for anchor in hint
            .pointer
            .iter_mut()
            .map(|p| &mut p.anchor)
            .chain(&mut hint.focus)
        {
            self.layers_stale |= !anchor.closed;
            anchor.closed = true;
        }
    }

    pub(super) fn next_hint(&self) -> Option<f64> {
        let at = self.input.hint.pointer?;
        (!at.long && !at.anchor.closed).then_some(at.since + DELAY)
    }
}

/// Whether a layer is shown now. Only those with `hover_only` may not be.
pub(crate) fn layer_is_open(scene: &Scene, ix: u32) -> bool {
    if !scene.nodes[ix].layer().is_some_and(|l| l.hover_only) {
        return true;
    }
    let parent = scene.nodes.parent(ix);
    parent.is_some_and(|parent| scene.input.hint.shows(scene.nodes.id(parent)))
}
