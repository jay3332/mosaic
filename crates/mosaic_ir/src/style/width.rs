//! Which components use the size of their root node.

use mosaic_base::{BitSet, Idx};

use crate::{BlockId, CompId, CompUse, Component, Node, Program, View};

/// Facts about all components of a program, by [`CompId`].
#[derive(Debug)]
pub(super) struct Facts {
    /// Instances use their width.
    width: BitSet,
    /// Instances use their height.
    height: BitSet,
    /// The root node can be one whose size is used by the component or one that it calls as its root view.
    root: BitSet,
}

impl Facts {
    pub fn new(program: &Program) -> Self {
        let mut facts = Self {
            width: BitSet::new(),
            height: BitSet::new(),
            root: BitSet::new(),
        };
        let mut callers: Vec<Vec<CompId>> = vec![Vec::new(); program.comps.len()];
        let mut work = Vec::new();
        for (id, comp) in program.comps.iter_enumerated() {
            let sides = comp.uses_size.unwrap_or_default();
            if sides.width {
                facts.width.insert(id.index());
            }
            if sides.height {
                facts.height.insert(id.index());
            }
        }
        for (id, comp) in program.comps.iter_enumerated() {
            let mut roots = Roots {
                facts: &facts,
                comps: Vec::new(),
                watched: facts.uses_size(id),
            };
            if !comp.blocks.is_empty() {
                roots.block(comp, BlockId::new(0));
            }
            for called in roots.comps {
                callers[called.index()].push(id);
            }
            if roots.watched {
                work.push(id);
            }
        }
        while let Some(id) = work.pop() {
            if facts.root.insert(id.index()) {
                work.extend(&callers[id.index()]);
            }
        }
        facts
    }

    pub fn uses_width(&self, comp: CompId) -> bool {
        self.width.contains(comp.index())
    }

    pub fn uses_height(&self, comp: CompId) -> bool {
        self.height.contains(comp.index())
    }

    pub fn uses_size(&self, comp: CompId) -> bool {
        self.uses_width(comp) || self.uses_height(comp)
    }

    /// Whether what draws a node, places its children or recognizes gestures on it uses the size of the node.
    pub fn watches_node(&self, node: &Node) -> bool {
        node.comp
            .as_ref()
            .is_some_and(|usage| self.uses_size(usage.comp))
            || self.any_uses_size(&node.gestures)
    }

    /// Whether one of these gestures uses the size of the node that has them.
    pub fn any_uses_size(&self, gestures: &[CompUse]) -> bool {
        gestures.iter().any(|gesture| self.uses_size(gesture.comp))
    }

    pub fn root_uses_size(&self, comp: CompId) -> bool {
        self.root.contains(comp.index())
    }
}

/// The components whose instances can be the root view of a component.
struct Roots<'f> {
    facts: &'f Facts,
    comps: Vec<CompId>,
    /// The size of a root node can be watched, whatever these components do.
    watched: bool,
}

impl Roots<'_> {
    fn block(&mut self, comp: &Component, id: BlockId) {
        for view in &comp.blocks[id].views {
            match view {
                View::Node(node) => self.watched |= self.facts.watches_node(node),
                View::Comp(usage) => {
                    self.watched |= self.facts.any_uses_size(&usage.outer_gestures);
                    self.comps.push(usage.comp);
                }
                View::If { then, or_else, .. } => {
                    self.block(comp, *then);
                    if let Some(id) = or_else {
                        self.block(comp, *id);
                    }
                }
                View::Match { arms, .. } => arms.iter().for_each(|arm| self.block(comp, arm.body)),
                View::For { body, .. }
                | View::ProvideContext { body, .. }
                | View::ProvideService { body, .. } => self.block(comp, *body),
                // The root of a `View` that is given can be anything.
                View::Slot { .. } => self.watched = true,
            }
        }
    }
}
