//! Loops over views that remember something, which need a `key`.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{
    Attr, BlockId, CellKind, CompId, CompUse, Component, Expr, ExprKind, FuncId, Node, Program,
    Rule, Ty,
};

use super::walk::{Look, inside, parts};
use crate::checker::Checker;
use crate::comps::Loop;
use crate::decl::Structural;
use crate::hash::{Map, Set};
use crate::members::Env;

/// What makes the place of a view matter.
type Memory = Option<String>;

/// Between a component and what is in it, after "which".
const HOLDS: &str = "holds ";

/// The first three components of a long way to what remembers something, and the last one.
fn shortened(memory: String) -> String {
    let between = format!(", which {HOLDS}");
    let way: Vec<&str> = memory.split(&between).collect();
    let [first, second, third, more @ .., last] = &way[..] else {
        return memory;
    };
    if more.len() < 2 {
        return memory;
    }
    let count = more.len();
    let begin = [*first, second, third].join(&between);
    format!("{begin}, and {count} components further in is {last}")
}

/// Which components remember something.
struct Memories<'p> {
    program: &'p Program,
    comps: Map<CompId, Memory>,
    /// The functions whose views were looked at for this loop or component. They can show each other.
    followed: Set<FuncId>,
}

/// Whether a value is a `Transition` that starts over again and again, as that of a spinner. It looks the same for every
/// item.
fn repeats_forever(program: &Program, value: &Expr) -> bool {
    let mut found = false;
    each_expr(value, &mut |e| {
        if let (ExprKind::Variant(case, _), Ty::Enum(id, _)) = (&e.kind, program.types.get(e.ty)) {
            let of = &program.enums[*id];
            found |= of.name == "Repeat" && of.cases[*case as usize].name == "forever";
        }
    });
    found
}

fn moves(program: &Program, attrs: &[Attr], rules: &[Rule]) -> Memory {
    let mut all = attrs.iter().chain(rules.iter().flat_map(|r| &r.attrs));
    let found = all.find(|a| match a.prop {
        PropId::Enter => !repeats_forever(program, &a.value.expr),
        PropId::Exit | PropId::Shared => true,
        _ => false,
    })?;
    Some(match found.prop {
        PropId::Shared => "a view with `shared`, which moves to its new place".to_string(),
        prop => format!(
            "a view with `{}`, which moves when it comes or goes",
            prop.name()
        ),
    })
}

impl Memories<'_> {
    fn node(&mut self, node: &Node) -> Memory {
        match node.kind {
            NodeKind::TextInput => Some("a `TextInput`, which has a cursor".into()),
            NodeKind::Scroll => Some("a `Scroll`, which has a position".into()),
            NodeKind::Layer => Some("a `Layer`, which can be open".into()),
            _ => moves(self.program, &node.attrs, &node.rules),
        }
    }

    fn comp_use(&mut self, usage: &CompUse) -> Memory {
        let name = self.program.comps[usage.comp].name;
        let of = self
            .comp(usage.comp)
            .map(|why| format!("`{name}`, which {why}"));
        of.or_else(|| moves(self.program, &usage.outer, &usage.outer_rules))
    }

    /// What a component remembers: `has the state x`.
    fn comp(&mut self, id: CompId) -> Memory {
        if let Some(known) = self.comps.get(&id) {
            return known.clone();
        }
        // One that shows itself remembers something if anything else in it does.
        self.comps.insert(id, None);
        let followed = std::mem::take(&mut self.followed);
        let comp = &self.program.comps[id];
        let own = comp.cells.iter().find_map(|cell| match cell.kind {
            CellKind::State(_) => Some(format!("has the state `{}`", cell.name)),
            CellKind::Async { .. } => Some(format!("loads `{}`", cell.name)),
            _ => None,
        });
        let own = own.or_else(|| (!comp.watches.is_empty()).then(|| "has a `watch`".into()));
        let own = own.or_else(|| (!comp.mounts.is_empty()).then(|| "has a `mount`".into()));
        let found = own.or_else(|| {
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            self.in_blocks(comp, &blocks, false)
                .map(|what| format!("{HOLDS}{what}"))
        });
        self.followed = followed;
        self.comps.insert(id, found.clone());
        found
    }

    /// What the views of some blocks remember. For the component with the loop, `is_here`, also what others give to it.
    fn in_blocks(&mut self, comp: &Component, blocks: &[BlockId], is_here: bool) -> Memory {
        let found = parts(comp, blocks);
        for node in &found.nodes {
            if let Some(memory) = self.node(node) {
                return Some(memory);
            }
        }
        for usage in &found.comps {
            if let Some(memory) = self.comp_use(usage) {
                return Some(memory);
            }
        }
        for slot in &found.slots {
            let look = Look::onward(self.program, &slot.expr, &mut self.followed);
            if is_here && look.passed {
                return Some("a view that can be anything, also one with a state".into());
            }
            for usage in &look.comps {
                if let Some(memory) = self.comp_use(usage) {
                    return Some(memory);
                }
            }
            // Functions of the component have blocks of their own.
            for block in look.blocks {
                if blocks.contains(&block) {
                    continue;
                }
                let more = inside(comp, block);
                let new: Vec<BlockId> = more.into_iter().filter(|b| !blocks.contains(b)).collect();
                if let Some(memory) = self.in_blocks(comp, &new, is_here) {
                    return Some(memory);
                }
            }
        }
        None
    }
}

impl Checker<'_> {
    pub(super) fn keys(&mut self) {
        let mut found: Vec<(Loop, String)> = Vec::new();
        let mut memories = Memories {
            program: &self.program,
            comps: Map::default(),
            followed: Set::default(),
        };
        for (id, info) in self.comps.iter_enumerated() {
            let comp = &self.program.comps[id];
            for of in &info.loops {
                let blocks = inside(comp, of.body);
                memories.followed.clear();
                if let Some(memory) = memories.in_blocks(comp, &blocks, true) {
                    found.push((of.clone(), memory));
                }
            }
        }
        for (of, memory) in found {
            let memory = shortened(memory);
            let mut diagnostic = Diagnostic::error(
                "view.key",
                of.head,
                format!("this shows {memory}, and nothing says which item it belongs to"),
            );
            if let Some(key) = self.key_for(&of) {
                // With the key, something uses the name.
                let name = key.split('.').next().unwrap_or_default();
                let head = of.head;
                let sources = &self.project.sources;
                self.diagnostics.retain(|d| {
                    d.code != "name.unused"
                        || d.span.file != head.file
                        || !(head.start..head.end).contains(&d.span.start)
                        || sources.file(head.file).text[d.span.start as usize..d.span.end as usize]
                            != *name
                });
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{key}` to tell the items apart"),
                    of.head.at_end(),
                    format!(" key {key}"),
                );
            } else {
                diagnostic =
                    diagnostic.note("write `key` and something that is different for each item");
            }
            self.report(diagnostic);
        }
    }

    /// What tells items apart: their `id`, or the items themselves.
    fn key_for(&mut self, of: &Loop) -> Option<String> {
        let env = Env::module(of.module);
        let id = Symbol::new("id");
        for (name, ty) in of.names.iter().filter(|(n, _)| *n != Symbol::EMPTY) {
            if let mosaic_ir::Ty::Struct(of, args) = self.kind(*ty).clone() {
                let field = self.program.structs[of]
                    .fields
                    .iter()
                    .find(|f| f.name == id);
                if let Some(ty) = field.map(|f| f.ty) {
                    let ty = self.subst(ty, &args, None);
                    if self.has(ty, Structural::Equatable, &env) {
                        return Some(format!("{name}.id"));
                    }
                }
            }
        }
        // In `(i, item)`, the last one is the item.
        let (name, ty) = of
            .names
            .last()
            .copied()
            .filter(|(n, _)| *n != Symbol::EMPTY)?;
        self.has(ty, Structural::Equatable, &env)
            .then(|| name.to_string())
    }
}

#[test]
fn a_long_way_is_short_to_read() {
    let way = |count: usize| {
        let all: Vec<_> = (1..=count).map(|n| format!("`C{n}`")).collect();
        all.join(", which holds ") + ", which has the state `open`"
    };
    assert_eq!(shortened(way(5)), way(5));
    assert_eq!(
        shortened(way(40)),
        "`C1`, which holds `C2`, which holds `C3`, and 36 components further in is `C40`, which has the state `open`"
    );
}
