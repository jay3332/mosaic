//! Views that scroll sideways together, as the titles and the rows of a long `Table` do.
//!
//! Each has `position: bind side`, and nothing else in the program looks at the state. Then no value has to go through it: whichever is scrolled moves the
//! others. That takes a tenth of what a `position` needs, which can also lead to an end or to a view, and wait for it.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{Axis, EventId, NodeKind, PropId};
use mosaic_base::Idx;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, Component, Const, Expr, ExprKind, Func, FuncBody, FuncId,
    HandlerEvent, LocalId, Node, Place, PlaceRoot, Program, Stmt, StmtKind, Ty,
};

/// What a `position` is made of.
const PARTS: [PropId; 5] = [
    PropId::ScrollGoal,
    PropId::ScrollX,
    PropId::ScrollY,
    PropId::ScrollName,
    PropId::ScrollAlign,
];

type Id = (CompId, CellId);

/// The states that only keep views in step. All of them begin at the start.
pub(super) fn found(program: &Program) -> HashSet<Id> {
    let mut all = HashSet::new();
    for (id, comp) in program.comps.iter_enumerated() {
        for (cell, decl) in comp.cells.iter_enumerated() {
            if let CellKind::State(code) = &decl.kind
                && decl.block.is_none()
                && is_start(program, &code.expr)
            {
                all.insert((id, cell));
            }
        }
    }
    if all.is_empty() {
        return all;
    }
    let mut looks = Looks {
        program,
        all: &all,
        mentioned: HashMap::new(),
        expected: HashMap::new(),
        inside: None,
        next: 0,
    };
    read::walk_program(&mut looks, program);
    let Looks {
        mentioned,
        expected,
        ..
    } = looks;
    all.retain(|id| expected.contains_key(id) && expected.get(id) == mentioned.get(id));
    all
}

/// `.start`: nobody has scrolled yet.
fn is_start(program: &Program, e: &Expr) -> bool {
    if let ExprKind::Global(id) = e.kind {
        return is_start(program, &program.globals[id].value.expr);
    }
    let (Ty::Struct(of, _), ExprKind::Struct(parts)) = (program.types.get(e.ty), &e.kind) else {
        return false;
    };
    let decl = &program.structs[*of];
    if decl.name.as_str() != "ScrollPosition" {
        return false;
    }
    let goal = decl.fields.iter().zip(parts);
    let goal = goal.filter(|(field, _)| field.name.as_str() == "goal");
    goal.into_iter().any(|(field, value)| {
        let (Ty::Enum(of, _), ExprKind::Variant(case, _)) =
            (program.types.get(field.ty), &value.kind)
        else {
            return false;
        };
        program.enums[*of].cases[*case as usize].name.as_str() == "start"
    })
}

/// The state in a `Scroll` that only goes sideways, if its `position` is bound to one, and how often that names it.
pub(super) fn bound(program: &Program, node: &Node) -> Option<(CellId, usize)> {
    if node.kind != NodeKind::Scroll {
        return None;
    }
    let is_sideways = |e: &Expr| match e.kind {
        ExprKind::Variant(n, _) => n == Axis::Horizontal as u32,
        ExprKind::Const(Const::Int(n)) => n == Axis::Horizontal as i128,
        _ => false,
    };
    let mut found = None;
    let mut count = 0;
    let mut goes_sideways = false;
    for attr in &node.attrs {
        if attr.prop == PropId::Axis {
            goes_sideways = is_sideways(&attr.value.expr);
        }
        if PARTS.contains(&attr.prop) {
            let cell = part_of(&attr.value.expr)?;
            if *found.get_or_insert(cell) != cell {
                return None;
            }
            count += 1;
        }
    }
    let cell = found.filter(|_| goes_sideways && count == PARTS.len())?;
    let mut handlers = node.handlers.iter();
    let handler = handlers.find(|h| h.event == HandlerEvent::Scene(EventId::Scroll))?;
    sets_only(program, handler.func, cell).then_some((cell, count + 1))
}

/// The cell that this is a field of, or a field of a field.
fn part_of(e: &Expr) -> Option<CellId> {
    match &e.kind {
        ExprKind::Field(of, _) => match of.kind {
            ExprKind::Cell(cell) => Some(cell),
            _ => part_of(of),
        },
        _ => None,
    }
}

/// `place => side = place`
fn sets_only(program: &Program, func: FuncId, cell: CellId) -> bool {
    let func = &program.funcs[func];
    let FuncBody::Expr(body) = &func.body else {
        return false;
    };
    let ExprKind::Block(stmts, last) = &body.kind else {
        return false;
    };
    let is_param = |e: &Expr| matches!(e.kind, ExprKind::Local(id) if id == LocalId(func.captures));
    last.is_none()
        && matches!(
            &stmts[..],
            [Stmt { kind: StmtKind::Assign(Place { root: PlaceRoot::Cell(to), path, .. }, value), .. }]
                if *to == cell && path.is_empty() && is_param(value)
        )
}

/// Counts how often each state is named, and how often it would be if views in step were all that does.
struct Looks<'a> {
    program: &'a Program,
    all: &'a HashSet<Id>,
    mentioned: HashMap<Id, usize>,
    expected: HashMap<Id, usize>,
    inside: Option<CompId>,
    next: usize,
}

impl Looks<'_> {
    fn mention(&mut self, cell: CellId) {
        if let Some(comp) = self.inside
            && self.all.contains(&(comp, cell))
        {
            *self.mentioned.entry((comp, cell)).or_default() += 1;
        }
    }
}

impl Visitor for Looks<'_> {
    fn node(&mut self, block: BlockId, node: &Node) {
        if let (Some(comp), Some((cell, count))) = (self.inside, bound(self.program, node)) {
            *self.expected.entry((comp, cell)).or_default() += count;
        }
        read::walk_node(self, block, node);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Cell(cell) | ExprKind::Reload(cell) | ExprKind::Known(cell) = e.kind {
            self.mention(cell);
        }
        read::walk_expr(self, e);
    }

    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Cell(cell) = place.root {
            self.mention(cell);
        }
        read::walk_place(self, place);
    }

    fn component(&mut self, comp: &Component) {
        self.inside = Some(CompId::new(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.inside = None;
    }

    fn func(&mut self, func: &Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.inside = None;
    }
}
