//! Loops over views that remember something, which need a `key`.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Symbol};
use mosaic_ir::{
    Attr, BlockId, CellKind, CompId, CompKind, CompUse, Component, Expr, ExprKind, FuncId, Node,
    Program, Rule, Ty, TyId,
};

use super::walk::{Look, inside, parts};
use crate::Project;
use crate::checker::Checker;
use crate::comps::Loop;
use crate::decl::Structural;
use crate::hash::{Map, Set};
use crate::members::Env;

/// What makes the place of a view matter.
type Memory = Option<String>;

/// Which components remember something.
struct Memories<'p> {
    program: &'p Program,
    /// For loops of the library, which nobody can give a key because of what a theme adds to their views: only what the library writes counts.
    only_in: Option<&'p Project>,
    comps: Map<CompId, Memory>,
    /// Those that are looked at now, from the outside in.
    open: Vec<CompId>,
    /// Those that remember nothing, unless one that was open at that time does.
    unsure: Vec<CompId>,
    /// The functions whose views were looked at for this loop or component. They can show each other.
    followed: Set<FuncId>,
}

/// Whether a value is a `Transition` that starts over again and again whatever happens, as that of a spinner. It looks the same for
/// every item.
fn repeats_forever(program: &Program, value: &Expr) -> bool {
    let forever = |e: &Expr| repeats_forever(program, e);
    match &value.kind {
        ExprKind::Variant(case, _) => match program.types.get(value.ty) {
            Ty::Enum(id, _) => {
                let of = &program.enums[*id];
                of.name == "Repeat" && of.cases[*case as usize].name == "forever"
            }
            _ => false,
        },
        ExprKind::Struct(fields) => fields.iter().any(forever),
        ExprKind::Some(value) | ExprKind::Convert(_, value) | ExprKind::Block(_, Some(value)) => {
            forever(value)
        }
        ExprKind::If(_, then, Some(or_else)) => forever(then) && forever(or_else),
        ExprKind::Match(_, arms) => arms.iter().all(|arm| forever(&arm.body)),
        _ => false,
    }
}

fn moves(program: &Program, only_in: Option<&Project>, attrs: &[Attr], rules: &[Rule]) -> Memory {
    let all = attrs.iter().chain(rules.iter().flat_map(|r| &r.attrs));
    let mut all = all.filter(|a| only_in.is_none_or(|p| p.is_std(a.value.expr.span.file)));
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

/// Names only the first and the last component of a long way to what remembers something.
fn without_middle(what: String) -> String {
    let Some((first, rest)) = what.split_once(HOLDS) else {
        return what;
    };
    let last = rest.rsplit_once(HOLDS).or(rest.rsplit_once(AND_SO_ON));
    match last {
        Some((_, last)) => format!("{first}{AND_SO_ON}{last}"),
        None => what,
    }
}

const HOLDS: &str = ", which holds ";
const AND_SO_ON: &str = ", and so on to ";

/// What a `let` stands for.
fn behind<'c>(comp: &'c Component, mut value: &'c Expr) -> &'c Expr {
    while let ExprKind::Cell(cell) = value.kind
        && let CellKind::Let(code) = &comp.cells[cell].kind
    {
        value = &code.expr;
    }
    value
}

impl Memories<'_> {
    fn node(&mut self, node: &Node) -> Memory {
        match node.kind {
            NodeKind::TextInput => Some("a `TextInput`, which has a cursor".into()),
            NodeKind::Scroll => Some("a `Scroll`, which has a position".into()),
            NodeKind::Layer => Some("a `Layer`, which can be open".into()),
            _ => moves(self.program, self.only_in, &node.attrs, &node.rules)
                .or_else(|| node.gestures.iter().find_map(|of| self.named(of))),
        }
    }

    fn comp_use(&mut self, usage: &CompUse) -> Memory {
        self.named(usage)
            .or_else(|| moves(self.program, self.only_in, &usage.outer, &usage.outer_rules))
            .or_else(|| usage.outer_gestures.iter().find_map(|of| self.named(of)))
    }

    /// What a component, gesture or service remembers, with its name.
    fn named(&mut self, usage: &CompUse) -> Memory {
        let name = self.program.comps[usage.comp].name;
        self.comp(usage.comp)
            .map(|why| format!("`{name}`, which {why}"))
    }

    /// What a component remembers: `has the state x`.
    fn comp(&mut self, id: CompId) -> Memory {
        if let Some(known) = self.comps.get(&id) {
            return known.clone();
        }
        // One that shows itself remembers something if anything else in it does.
        self.comps.insert(id, None);
        self.open.push(id);
        let followed = std::mem::take(&mut self.followed);
        let comp = &self.program.comps[id];
        let phase = match comp.kind {
            CompKind::Gesture { phase, .. } => Some(phase),
            _ => None,
        };
        let cells = comp.cells.iter_enumerated();
        let mut cells = cells.filter(|(cell, _)| Some(*cell) != phase);
        let own = cells.find_map(|(_, cell)| match cell.kind {
            CellKind::State(_) => Some(format!("has the state `{}`", cell.name)),
            CellKind::Async { .. } => Some(format!("loads `{}`", cell.name)),
            _ => None,
        });
        let own = own.or_else(|| (!comp.watches.is_empty()).then(|| "has a `watch`".into()));
        let own = own.or_else(|| (!comp.mounts.is_empty()).then(|| "has a `mount`".into()));
        let found = own.or_else(|| {
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            self.in_blocks(comp, &blocks, false)
                .map(|what| format!("holds {}", without_middle(what)))
        });
        self.followed = followed;
        self.open.pop();
        self.comps.insert(id, found.clone());
        if found.is_none() && !self.open.is_empty() {
            self.unsure.push(id);
        }
        if self.open.is_empty() {
            // With the answer for the outermost one, theirs can be another one.
            for other in std::mem::take(&mut self.unsure) {
                if found.is_some() {
                    self.comps.remove(&other);
                }
            }
        }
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
        for service in &found.services {
            let name = self.program.comps[service.comp].name;
            if let Some(why) = self.comp(service.comp) {
                return Some(format!("the service `{name}`, which {why}"));
            }
        }
        let slots = found.slots.iter().map(|slot| (&slot.expr, false));
        let given = found.comps.iter().flat_map(|usage| &usage.props);
        let given = given.map(|(_, code)| (&code.expr, true));
        for (value, is_argument) in slots.chain(given) {
            let value = behind(comp, value);
            let look = if is_argument {
                Look::argument(self.program, value, &mut self.followed)
            } else {
                Look::onward(self.program, value, &mut self.followed)
            };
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
        let memories = |only_in| Memories {
            program: &self.program,
            only_in,
            comps: Map::default(),
            open: Vec::new(),
            unsure: Vec::new(),
            followed: Set::default(),
        };
        let mut own = memories(None);
        let mut library = memories(Some(self.project));
        for (id, info) in self.comps.iter_enumerated() {
            let comp = &self.program.comps[id];
            for of in &info.loops {
                let blocks = inside(comp, of.body);
                let memories = if self.project.is_std(of.head.file) {
                    &mut library
                } else {
                    &mut own
                };
                memories.followed.clear();
                if let Some(memory) = memories.in_blocks(comp, &blocks, true) {
                    found.push((of.clone(), memory));
                }
            }
        }
        for (of, memory) in found {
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
                diagnostic = diagnostic.note(self.no_key(&of));
            }
            self.report(diagnostic);
        }
    }

    /// What tells items apart: their `id`, that of the only part that has one, or simple items themselves. A whole struct would be
    /// another key after every change.
    fn key_for(&mut self, of: &Loop) -> Option<String> {
        let env = Env::module(of.module);
        let names = of.names.iter().filter(|(n, _)| *n != Symbol::EMPTY);
        let names: Vec<(Symbol, TyId)> = names.copied().collect();
        for is_deep in [false, true] {
            for (name, ty) in &names {
                if let Some(way) = self.way_to_id(*ty, is_deep, &env) {
                    return Some(format!("{name}{way}"));
                }
            }
        }
        // In `(i, item)`, the last one is the item.
        let (name, ty) = of.names.last().copied()?;
        (name != Symbol::EMPTY && self.is_simple(ty)).then(|| name.to_string())
    }

    /// `.id` for a struct with one that can be compared. If `is_deep`, `.song.id` for one in which only `song` is such a struct.
    fn way_to_id(&mut self, ty: TyId, is_deep: bool, env: &Env) -> Option<String> {
        let parts: Vec<(String, TyId)> = match self.kind(ty).clone() {
            Ty::Struct(of, args) => {
                let fields = self.program.structs[of].fields.iter();
                let fields = fields.filter(|f| !f.is_private);
                let fields: Vec<_> = fields.map(|f| (f.name.to_string(), f.ty)).collect();
                let fields = fields.into_iter();
                fields
                    .map(|(name, ty)| (name, self.subst(ty, &args, None)))
                    .collect()
            }
            Ty::Tuple(parts) if is_deep => {
                let parts = parts.into_iter().enumerate();
                parts.map(|(i, ty)| (i.to_string(), ty)).collect()
            }
            _ => return None,
        };
        if !is_deep {
            let (_, id) = parts.into_iter().find(|(name, _)| name == "id")?;
            return self
                .has(id, Structural::Equatable, env)
                .then(|| ".id".into());
        }
        let mut ways = Vec::new();
        for (name, ty) in parts {
            let way = self.way_to_id(ty, false, env);
            ways.extend(way.map(|way| format!(".{name}{way}")));
        }
        (ways.len() == 1).then(|| ways.remove(0))
    }

    /// Whether a value is only a number, a text, a day or a time, or one of a few names.
    fn is_simple(&self, ty: TyId) -> bool {
        match self.kind(self.underlying(ty)) {
            Ty::Int(_) | Ty::Str | Ty::Char => true,
            Ty::Struct(of, _) => {
                let of = &self.program.structs[*of];
                self.project.is_std(of.span.file) && matches!(of.name.as_str(), "Date" | "Time")
            }
            Ty::Enum(of, _) => self.is_plain_enum(*of),
            _ => false,
        }
    }

    /// What to do where nothing in the items can be the key.
    fn no_key(&self, of: &Loop) -> String {
        if let Some((name, ty)) = of.names.last()
            && *name != Symbol::EMPTY
            && let Ty::Struct(id, _) = self.kind(*ty)
            && !self.project.is_std(self.program.structs[*id].span.file)
        {
            let shown = self.program.structs[*id].name;
            return format!(
                "give `{shown}` an `id` that stays the same when the rest changes, and write `key {name}.id`"
            );
        }
        "write `key` and something that is different for each item".into()
    }
}
