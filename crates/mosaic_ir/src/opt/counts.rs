//! The most items that lists of a program can have, as far as its code says so: what a table has for many rows goes where there are never many.
//!
//! A list that is written down, or a constant one, has as many as it has. Sorting, choosing and changing its items doesn't make it longer. A
//! `state` has at most as many as the longest list that it is ever set to, unless something is put into it.

use mosaic_base::{Idx, IndexVec};

use super::cells::open_comps;
use super::facts::fingerprint;
use super::value::Value;
use crate::{
    BinaryOp, CellId, CellKind, CompId, CompUse, Component, Const, Expr, ExprKind, Func, FuncBody,
    Place, PlaceRoot, PlaceStep, Program, Provided, Stmt, StmtKind, Ty,
    visit::{Visitor, read},
};

/// Most times that cells are looked at again, because others that they are made of are known now.
const DEEPEST: usize = 6;

/// Functions of a list that give one with at most as many items, by their names without types.
const NOT_LONGER: [&str; 15] = [
    "List.compact_map",
    "List.drop",
    "List.drop_while",
    "List.enumerated",
    "List.filter",
    "List.map",
    "List.part",
    "List.reversed",
    "List.slice",
    "List.sorted",
    "List.sorted_with",
    "List.take",
    "List.take_while",
    "List.unique",
    "List.zip",
];

/// By component and [`CellId`]. `None` where nothing is known, and for all that aren't lists.
type Cells = IndexVec<CompId, Vec<Option<usize>>>;

pub(super) struct Counts(Cells);

impl Counts {
    pub fn of(program: &Program, globals: &[Option<Value>]) -> Self {
        let unknown = program.comps.iter().map(|c| vec![None; c.cells.len()]);
        let mut known = Self(unknown.collect());
        let is_list = |ty| matches!(program.types.get(ty), Ty::List(_));
        let mut comps = program.comps.iter();
        if !comps.any(|comp| comp.cells.iter().any(|cell| is_list(cell.ty))) {
            return known;
        }
        let open = open_comps(program);
        for _ in 0..DEEPEST {
            let mut given = Given {
                program,
                globals,
                known: &known,
                // As long as nobody gives it anything, it has none.
                most: (program.comps.iter())
                    .map(|comp| vec![Some(0); comp.cells.len()])
                    .collect(),
                inside: None,
                next: 0,
            };
            read::walk_program(&mut given, program);
            // What the program begins with, and services that nobody has replaced, get nothing. The same goes for what tests bring along.
            let windows = program.app.iter().flat_map(|app| &app.windows);
            let services = program.services.iter().filter_map(|s| s.default);
            let comps = program.comps.iter_enumerated();
            let stand_ins = comps.filter(|(_, comp)| comp.is_stand_in());
            let alone = windows.map(|w| w.comp).chain(services);
            for comp in alone.chain(stand_ins.map(|(id, _)| id)) {
                given.usage(comp, std::iter::empty());
            }
            let most = given.most;
            let next = program.comps.iter_enumerated().map(|(id, comp)| {
                let cells = comp.cells.iter_enumerated();
                let cells = cells.map(|(cell, decl)| {
                    let of = |e: &Expr| known.most(program, globals, Some(id), e);
                    match &decl.kind {
                        _ if !is_list(decl.ty) => None,
                        CellKind::State(code) => Some(of(&code.expr)?.max(most[id][cell.index()]?)),
                        CellKind::Computed(code) | CellKind::Let(code) => of(&code.expr),
                        CellKind::Prop if !open.contains(id.index()) => most[id][cell.index()],
                        _ => None,
                    }
                });
                cells.collect()
            });
            let next = Self(next.collect());
            let is_more = next.0 != known.0;
            known = next;
            if !is_more {
                break;
            }
        }
        known
    }

    /// The most items that a list can have, in this component or in none.
    pub fn most(
        &self,
        program: &Program,
        globals: &[Option<Value>],
        comp: Option<CompId>,
        e: &Expr,
    ) -> Option<usize> {
        let of = |e: &Expr| self.most(program, globals, comp, e);
        match &e.kind {
            ExprKind::List(items) if matches!(program.types.get(e.ty), Ty::List(_)) => {
                Some(items.len())
            }
            ExprKind::Cell(id) => *self.0.get(comp?)?.get(id.index())?,
            ExprKind::Global(id) => match globals.get(id.index())?.as_ref()? {
                Value::List(items) => Some(items.len()),
                _ => None,
            },
            ExprKind::If(_, a, Some(b)) => Some(of(a)?.max(of(b)?)),
            ExprKind::Match(_, arms) => arms
                .iter()
                .try_fold(0_usize, |most, arm| Some(most.max(of(&arm.body)?))),
            ExprKind::Block(_, Some(last)) => of(last),
            ExprKind::Call(func, _, values) => {
                let name = program.funcs[*func].name.as_str();
                let name = name.split('<').next().unwrap_or(name);
                let first = values.first()?;
                if NOT_LONGER.contains(&name) {
                    let part = part_of(name, values, globals);
                    of(first).into_iter().chain(part).min()
                } else if name == "List.concat" {
                    of(first)?.checked_add(of(values.get(1)?)?)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// How many items a part of a list has at most: 20 in `rows.take(20)` and `rows.slice(at, at + 20)`.
fn part_of(name: &str, values: &[Expr], globals: &[Option<Value>]) -> Option<usize> {
    let number = |e: &Expr| match &e.kind {
        ExprKind::Const(Const::Int(n)) => usize::try_from(*n).ok(),
        ExprKind::Global(id) => match globals.get(id.index())?.as_ref()? {
            Value::Int(n) => usize::try_from(*n).ok(),
            _ => None,
        },
        _ => None,
    };
    match (name, values) {
        ("List.take", [_, count]) => number(count),
        ("List.slice", [_, from, to]) => match &to.kind {
            ExprKind::Binary(BinaryOp::Add, start, count)
                if fingerprint(start) == fingerprint(from) =>
            {
                number(count)
            }
            _ => number(to),
        },
        _ => None,
    }
}

/// Goes through all uses of components, and all places that change a cell.
struct Given<'a> {
    program: &'a Program,
    globals: &'a [Option<Value>],
    known: &'a Counts,
    most: Cells,
    /// The component whose code this is.
    inside: Option<CompId>,
    next: u32,
}

impl Given<'_> {
    fn add(&mut self, comp: CompId, cell: CellId, value: Option<&Expr>, inside: Option<CompId>) {
        let value = value.and_then(|e| (self.known).most(self.program, self.globals, inside, e));
        let most = &mut self.most[comp][cell.index()];
        *most = most.zip(value).map(|(a, b)| a.max(b));
    }

    fn usage<'e>(&mut self, comp: CompId, values: impl Iterator<Item = (CellId, &'e Expr)>) {
        let values: Vec<_> = values.collect();
        for prop in &self.program.comps[comp].props {
            match values.iter().find(|(cell, _)| *cell == prop.cell) {
                Some((_, e)) => self.add(comp, prop.cell, Some(e), self.inside),
                None => {
                    let default = prop.default.as_ref().map(|code| &code.expr);
                    self.add(comp, prop.cell, default, Some(comp));
                }
            }
        }
    }
}

impl Visitor for Given<'_> {
    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::Assign(place, value) = &s.kind
            && let (PlaceRoot::Cell(cell), Some(comp), []) =
                (place.root, self.inside, &place.path[..])
        {
            self.add(comp, cell, Some(value), self.inside);
            self.expr(value);
            return;
        }
        read::walk_stmt(self, s);
    }

    fn place(&mut self, place: &Place) {
        // Another item in the place of one, or a change inside of it, leaves the count.
        if let (PlaceRoot::Cell(cell), Some(comp)) = (place.root, self.inside)
            && !matches!(place.path.first(), Some(PlaceStep::Index(_)))
        {
            self.add(comp, cell, None, None);
        }
        read::walk_place(self, place);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        let props = usage.props.iter();
        self.usage(usage.comp, props.map(|(cell, code)| (*cell, &code.expr)));
        read::walk_comp_use(self, usage);
    }

    fn provided(&mut self, provided: &Provided) {
        let props = provided.props.iter();
        self.usage(provided.comp, props.map(|(cell, code)| (*cell, &code.expr)));
        read::walk_provided(self, provided);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::MakeService(comp, props) => {
                self.usage(*comp, props.iter().map(|(cell, e)| (*cell, e)));
            }
            ExprKind::Render(render) => {
                self.usage(render.comp, render.props.iter().map(|(cell, e)| (*cell, e)));
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn component(&mut self, comp: &Component) {
        self.inside = Some(CompId(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.inside = None;
    }

    fn func(&mut self, func: &Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        if let FuncBody::Expr(_) = &func.body {
            read::walk_func(self, func);
        }
        self.inside = None;
    }
}
