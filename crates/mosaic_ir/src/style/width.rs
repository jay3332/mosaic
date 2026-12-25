//! Which components use the size of their root node.

use mosaic_base::{BitSet, Idx};

use crate::{
    BlockId, CellKind, CompId, Component, Program, StyleCond, View,
    visit::{Visitor, read},
};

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
            let (width, height) = used(comp);
            if width {
                facts.width.insert(id.index());
            }
            if height {
                facts.height.insert(id.index());
            }
            let mut roots = Roots::default();
            if !comp.blocks.is_empty() {
                roots.block(comp, BlockId::new(0));
            }
            for called in roots.comps {
                callers[called.index()].push(id);
            }
            // The root of a `View` that is given can be anything.
            if width || height || roots.unknown {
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

    pub fn uses_size(&self, comp: CompId) -> bool {
        self.uses_width(comp) || self.uses_height(comp)
    }

    pub fn uses_width(&self, comp: CompId) -> bool {
        self.width.contains(comp.index())
    }

    pub fn uses_height(&self, comp: CompId) -> bool {
        self.height.contains(comp.index())
    }

    pub fn root_uses_size(&self, comp: CompId) -> bool {
        self.root.contains(comp.index())
    }
}

/// Whether instances use their width, and their height.
fn used(comp: &Component) -> (bool, bool) {
    struct Find(bool);
    impl Visitor for Find {
        fn style_cond(&mut self, cond: &StyleCond) {
            self.0 |= matches!(cond, StyleCond::SelfWidth(..));
            read::walk_style_cond(self, cond);
        }
    }
    let has = |is_it: fn(&CellKind) -> bool| comp.cells.iter().any(|c| is_it(&c.kind));
    let width = has(|kind| matches!(kind, CellKind::SelfWidth)) || {
        let mut find = Find(false);
        find.component(comp);
        find.0
    };
    (width, has(|kind| matches!(kind, CellKind::SelfHeight)))
}

/// The components whose instances can be the root view of a component.
#[derive(Default)]
struct Roots {
    comps: Vec<CompId>,
    unknown: bool,
}

impl Roots {
    fn block(&mut self, comp: &Component, id: BlockId) {
        for view in &comp.blocks[id].views {
            match view {
                View::Node(_) => {}
                View::Comp(usage) => self.comps.push(usage.comp),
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
                View::Slot { .. } => self.unknown = true,
            }
        }
    }
}
