//! What assistive technology sees.
//!
//! So far this only notes which nodes changed, once someone asked. There is no tree yet.

use crate::node::Flags;
use crate::{NodeId, Scene};

/// What changed for assistive technology.
#[derive(Default)]
pub(crate) struct AccessState {
    /// Nothing is noted until someone asks, which is most of the time.
    wanted: bool,
    changed: Vec<NodeId>,
}

/// Called when the meaning, the text, the box or the children of a node may have changed.
pub(crate) fn changed(scene: &mut Scene, ix: u32) {
    if scene.access.wanted {
        let id = scene.nodes.id(ix);
        if scene.access.changed.last() != Some(&id) {
            scene.access.changed.push(id);
        }
    }
}

/// Called when a node and everything in it leaves the tree.
pub(crate) fn removed(scene: &mut Scene, ix: u32) {
    if let Some(parent) = scene.nodes.parent(ix) {
        changed(scene, parent);
    }
}

impl Scene {
    /// Nodes in the tree whose meaning, text, box or children changed since the last call, in no particular order. The
    /// first call returns none and starts noting them.
    pub fn take_access_changes(&mut self) -> Vec<NodeId> {
        self.access.wanted = true;
        let mut all = std::mem::take(&mut self.access.changed);
        all.sort_unstable();
        all.dedup();
        all.retain(|id| {
            self.nodes
                .find(*id)
                .is_some_and(|ix| self.nodes[ix].has(Flags::ATTACHED))
        });
        all
    }
}
