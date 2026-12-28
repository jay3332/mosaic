//! Headings whose level is a property of their component.
//!
//! HTML has an element for each level, and an element can't become another one. `Heading(title, level: 3)` hands its level on to the view in it, so there is a
//! copy of `Heading` for each level that a call writes down or leaves to the default, and the same for components that hand theirs on to a `Heading`. A level
//! that only the running program knows stays with the component as it is, whose element says it with `aria-level`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_base::{BitSet, Idx, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, CompKind, CompUse, Component, Const, Expr, ExprKind, FuncId,
    Node, Pattern, Program, TyId,
};

use super::view::element::{bare, case, integer};

/// A component, its property for the level, and a level that somebody gives it.
type Given = (CompId, CellId, i64);

/// The program, in which calls that give a level use a component that is made for it.
pub(crate) fn one_for_each_level(mut program: Cow<'_, Program>) -> Cow<'_, Program> {
    let mut copies: HashMap<Given, CompId> = HashMap::new();
    loop {
        let levels = Levels::of(&program);
        let mut calls = Calls {
            program: &program,
            levels: &levels,
            found: Vec::new(),
        };
        if !levels.is_empty() {
            read::walk_program(&mut calls, &program);
        }
        let found = calls.found;
        if found.is_empty() {
            return program;
        }
        let program = program.to_mut();
        for given in found {
            copies.entry(given).or_insert_with(|| copy(program, given));
        }
        // The copies have calls of their own, which may give a level now.
        let defaults = levels
            .iter()
            .filter_map(|(comp, cell)| {
                let level = default_level(&program.comps[*comp], *cell)?;
                Some(((*comp, *cell), level))
            })
            .collect();
        let mut redirect = Redirect {
            copies: &copies,
            defaults,
        };
        write::walk_program(&mut redirect, program);
    }
}

/// The properties that decide the level of a heading.
struct Levels<'p> {
    program: &'p Program,
    comp: CompId,
    found: HashSet<(CompId, CellId)>,
}

impl<'p> Levels<'p> {
    fn of(program: &'p Program) -> HashSet<(CompId, CellId)> {
        let mut out = Self {
            program,
            comp: CompId(0),
            found: HashSet::new(),
        };
        loop {
            let before = out.found.len();
            for (id, comp) in program.comps.iter_enumerated() {
                if matches!(comp.kind, CompKind::View) {
                    out.comp = id;
                    out.component(comp);
                }
            }
            for func in &program.funcs {
                if let Some((owner, _)) = func.owner {
                    out.comp = owner;
                    out.func(func);
                }
            }
            if out.found.len() == before {
                return out.found;
            }
        }
    }

    fn add(&mut self, value: &Expr) {
        let of: &Component = &self.program.comps[self.comp];
        if let ExprKind::Cell(cell) = bare(value).kind
            && matches!(of.cells[cell].kind, CellKind::Prop)
        {
            self.found.insert((self.comp, cell));
        }
    }
}

impl Visitor for Levels<'_> {
    fn node(&mut self, block: BlockId, node: &Node) {
        let value = |prop| {
            let mut attrs = node.attrs.iter();
            attrs.find(|attr| attr.prop == prop).map(|a| &a.value.expr)
        };
        // Entries of a tree have a level, too.
        let role = value(PropId::Role).and_then(case);
        if (node.kind == NodeKind::Text || role == Some(Role::Heading as u32))
            && let Some(level) = value(PropId::Level)
        {
            self.add(level);
        }
        read::walk_node(self, block, node);
    }
    fn comp_use(&mut self, usage: &CompUse) {
        for (cell, value) in &usage.props {
            if self.found.contains(&(usage.comp, *cell)) {
                self.add(&value.expr);
            }
        }
        read::walk_comp_use(self, usage);
    }
}

/// The level that a call gives a property, if there is an element for it.
fn level(value: &Expr) -> Option<i64> {
    integer(value).filter(|level| (1..=6).contains(level))
}

/// The level of a call that gives none.
fn default_level(comp: &Component, cell: CellId) -> Option<i64> {
    let prop = comp.props.iter().find(|prop| prop.cell == cell)?;
    level(&prop.default.as_ref()?.expr)
}

struct Calls<'l> {
    program: &'l Program,
    levels: &'l HashSet<(CompId, CellId)>,
    found: Vec<Given>,
}

impl Visitor for Calls<'_> {
    fn comp_use(&mut self, usage: &CompUse) {
        let comp = &self.program.comps[usage.comp];
        for prop in &comp.props {
            if !self.levels.contains(&(usage.comp, prop.cell)) {
                continue;
            }
            let given = usage.props.iter().find(|(cell, _)| *cell == prop.cell);
            let level = match given {
                Some((_, value)) => level(&value.expr),
                None => default_level(comp, prop.cell),
            };
            self.found
                .extend(level.map(|level| (usage.comp, prop.cell, level)));
        }
        read::walk_comp_use(self, usage);
    }
}

struct Redirect<'c> {
    copies: &'c HashMap<Given, CompId>,
    defaults: HashMap<(CompId, CellId), i64>,
}

impl VisitorMut for Redirect<'_> {
    fn comp_use(&mut self, usage: &mut CompUse) {
        let given = usage.props.iter().find_map(|(cell, value)| {
            let given = (usage.comp, *cell, level(&value.expr)?);
            self.copies.get(&given)
        });
        let is_given = |cell: CellId| usage.props.iter().any(|(other, _)| *other == cell);
        let left_out = || {
            let mut defaults = self.defaults.iter();
            defaults.find_map(|((comp, cell), level)| {
                let is_it = *comp == usage.comp && !is_given(*cell);
                is_it.then(|| self.copies.get(&(*comp, *cell, *level)))?
            })
        };
        if let Some(copy) = given.or_else(left_out) {
            usage.comp = *copy;
        }
        write::walk_comp_use(self, usage);
    }
}

/// Makes a component with everything that runs in it once more, for one level.
fn copy(program: &mut Program, (of, cell, level): Given) -> CompId {
    let mut comp = program.comps[of].clone();
    comp.path = Symbol::new(&format!("{}.{level}", comp.path));
    let own: Vec<FuncId> = (program.funcs.iter_enumerated())
        .filter(|(_, func)| func.owner.is_some_and(|(owner, _)| owner == of))
        .map(|(id, _)| id)
        .collect();
    let new = CompId::new(program.comps.len());
    let mut make = Copy {
        funcs: HashMap::new(),
        cell,
        level,
    };
    for (id, next) in own.iter().zip(program.funcs.len()..) {
        make.funcs.insert(*id, FuncId::new(next));
    }
    for id in own {
        let mut func = program.funcs[id].clone();
        make.func(&mut func);
        if let Some((owner, _)) = &mut func.owner {
            *owner = new;
        }
        program.funcs.push(func);
    }
    make.component(&mut comp);
    program.comps.push(comp)
}

struct Copy {
    /// What stands for the functions of the component in its copy.
    funcs: HashMap<FuncId, FuncId>,
    cell: CellId,
    level: i64,
}

impl VisitorMut for Copy {
    fn func_id(&mut self, id: &mut FuncId, _: Option<&mut Vec<TyId>>) {
        if let Some(new) = self.funcs.get(id) {
            *id = *new;
        }
    }
    fn cells(&mut self, set: &mut BitSet) {
        set.remove(self.cell.index());
    }
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        match &mut e.kind {
            ExprKind::Cell(cell) if *cell == self.cell => {
                e.kind = ExprKind::Const(Const::Int(self.level.into()));
            }
            // `match level { case 1 => font.title, … }`
            ExprKind::Match(value, arms) => {
                let ExprKind::Const(value) = &value.kind else {
                    return;
                };
                let at = arms.iter().position(|arm| match &arm.pattern {
                    Pattern::Const(one) => one == value,
                    _ => true,
                });
                let Some(at) = at else { return };
                let is_plain = arms[..=at].iter().all(|arm| arm.guard.is_none());
                if is_plain && matches!(arms[at].pattern, Pattern::Any | Pattern::Const(_)) {
                    let body = arms.swap_remove(at).body;
                    *e = body;
                }
            }
            _ => {}
        }
    }
}
