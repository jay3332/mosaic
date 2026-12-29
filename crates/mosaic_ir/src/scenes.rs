//! Where a program shows things in space, for backends that can't paint them.

use mosaic_abi::NodeKind;
use mosaic_base::Span;

use crate::visit::{Visitor, read};
use crate::{BlockId, CompId, CompUse, Node, Program};

/// The first place where a program shows a scene, or `None` if it never does. That is where it calls a component that has
/// one, which is always of the library. Every program has that component until [`mono`](crate::mono) takes out what isn't
/// reached, and after [`opt`](crate::opt) it may be a part of what called it: ask between both.
pub fn first_scene(program: &Program) -> Option<Span> {
    let mut found = Found::default();
    for (id, comp) in program.comps.iter_enumerated() {
        found.at = Some(id);
        found.component(comp);
    }
    // Functions can give views too.
    found.at = None;
    for func in &program.funcs {
        found.func(func);
    }
    let shown = found.uses.iter();
    let shown = shown.filter(|(comp, _)| found.scenes.contains(comp));
    shown.map(|(_, span)| *span).min()
}

#[derive(Default)]
struct Found {
    /// The component that is looked at.
    at: Option<CompId>,
    /// Those with a scene of their own.
    scenes: Vec<CompId>,
    uses: Vec<(CompId, Span)>,
}

impl Visitor for Found {
    fn node(&mut self, block: BlockId, node: &Node) {
        if node.kind == NodeKind::SceneView {
            self.scenes.extend(self.at);
        }
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.uses.push((usage.comp, usage.span));
        read::walk_comp_use(self, usage);
    }
}
