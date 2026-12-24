//! Names for places in a program, which stay the same whatever is on the screen.

use std::collections::HashMap;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{BlockId, CompUse, Component, Func, Node, Program};

/// Names of all views that a program has code for: `Button#3` is the third `Button` in the source of its component.
///
/// It refers to the program that it was made for, which must not change or move afterwards.
#[derive(Debug, Default)]
pub struct Names {
    by_place: HashMap<usize, String>,
}

fn place<T>(part: &T) -> usize {
    std::ptr::from_ref(part) as usize
}

impl Names {
    /// Names everything in a program.
    pub fn new(program: &Program) -> Self {
        let mut names = Namer {
            program,
            prefix: String::new(),
            counts: HashMap::new(),
            names: Self::default(),
        };
        read::walk_program(&mut names, program);
        names.names
    }

    /// The name of a node or a call. `what` is the name of its kind.
    pub(crate) fn of<T>(&self, part: &T, what: &str) -> String {
        let known = self.by_place.get(&place(part));
        known.cloned().unwrap_or_else(|| what.into())
    }
}

struct Namer<'p> {
    program: &'p Program,
    /// The function outside of components that is walked.
    prefix: String,
    counts: HashMap<String, u32>,
    names: Names,
}

impl Namer<'_> {
    fn name<T>(&mut self, part: &T, what: &str) {
        let count = self.counts.entry(what.into()).or_default();
        *count += 1;
        let name = format!("{}{what}#{count}", self.prefix);
        self.names.by_place.insert(place(part), name);
    }
}

impl Visitor for Namer<'_> {
    fn component(&mut self, comp: &Component) {
        self.counts.clear();
        self.prefix.clear();
        read::walk_component(self, comp);
    }

    fn func(&mut self, func: &Func) {
        self.counts.clear();
        self.prefix = format!("{}.", func.name);
        read::walk_func(self, func);
        self.prefix.clear();
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        self.name(node, node.kind.name());
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        let program = self.program;
        self.name(usage, program.comps[usage.comp].name.as_str());
        read::walk_comp_use(self, usage);
    }
}
