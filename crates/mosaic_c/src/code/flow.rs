//! Which expressions can leave the code around them, or wait.

use crate::maps::HashMap;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Expr, ExprKind, FuncId, Iter, LocalId, Pattern, Place, PlaceRoot, PlaceStep, Program, Stmt,
    StmtKind, TyId,
};

/// Returns from the function, also with `?`.
pub const RETURNS: u8 = 1;
/// Leaves a loop around it, or starts its next round.
pub const BREAKS: u8 = 2;
/// Waits.
pub const AWAITS: u8 = 4;
/// Has something that runs at the end of a block.
pub const DEFERS: u8 = 8;

/// The expressions that do one of these, by address, and what happens to each local.
pub struct Flow<'p> {
    program: &'p Program,
    at: HashMap<*const Expr, u8>,
    now: u8,
    /// How often each local is read, and what for.
    pub uses: Reads,
}

/// What a body does with its locals.
#[derive(Default)]
pub struct Reads {
    reads: Vec<u32>,
    /// How many of these reads only look at the items of a list.
    looks: Vec<u32>,
    /// Locals that get another value after their first one.
    changed: BitSet,
    /// Something runs at the end of a block.
    pub has_defer: bool,
    /// Locals of which a whole or a part goes to a parameter.
    pub passes: Vec<(LocalId, (FuncId, u32))>,
    /// Parameters that get a part of something.
    pub cuts: Vec<(FuncId, u32)>,
    /// Parameters that get a field, with the type that has it.
    pub fields: Vec<((FuncId, u32), TyId, u32)>,
    /// `let part = list.slice(a, b)`: both locals.
    pub lets: Vec<(LocalId, LocalId)>,
}

impl Reads {
    /// How often a local is read.
    pub fn count(&self, id: LocalId) -> u32 {
        self.reads.get(id.index()).copied().unwrap_or(0)
    }
    /// How many of these reads only look at the items of a list: in a loop, or as [`super::parts::looked_at`] says.
    fn looks(&self, id: LocalId) -> u32 {
        self.looks.get(id.index()).copied().unwrap_or(0)
    }
    fn look(&mut self, id: LocalId) {
        if id.index() >= self.looks.len() {
            self.looks.resize(id.index() + 1, 0);
        }
        self.looks[id.index()] += 1;
    }
    /// Whether nothing is done with a list than to look at its items, also through its parts. `is_part` says which parameters do no more either.
    pub fn only_looks(&self, id: LocalId, is_part: &dyn Fn(FuncId, u32) -> bool) -> bool {
        if self.changed.contains(id.index()) {
            return false;
        }
        let passes =
            (self.passes.iter()).filter(|(local, (func, p))| *local == id && is_part(*func, *p));
        let lets = (self.lets.iter())
            .filter(|(from, part)| *from == id && self.only_looks(*part, is_part));
        self.count(id) as usize == self.looks(id) as usize + passes.count() + lets.count()
    }
}

/// The local that a list is, or is a part of, and whether it is a part.
fn base(program: &Program, e: &Expr) -> (Option<LocalId>, bool) {
    let cut = crate::lent::cut(program, e);
    let id = match super::held::plain(cut.as_ref().map_or(e, |cut| cut[0])).kind {
        ExprKind::Local(id) => Some(id),
        _ => None,
    };
    (id, cut.is_some())
}

impl<'p> Flow<'p> {
    /// Looks at a body.
    pub fn of(program: &'p Program, body: &Expr) -> Self {
        let mut flow = Self {
            program,
            at: HashMap::default(),
            now: 0,
            uses: Reads::default(),
        };
        flow.expr(body);
        flow.uses.has_defer = flow.now & DEFERS != 0;
        flow
    }
    fn call(&mut self, func: FuncId, args: &[Expr], first: usize) {
        for (at, arg) in crate::lent::given(self.program, func, args, first) {
            let (local, is_cut) = base(self.program, arg);
            self.uses.passes.extend(local.map(|id| (id, at)));
            if is_cut {
                self.uses.cuts.push(at);
            } else if let ExprKind::Field(of, field) = &super::held::plain(arg).kind {
                self.uses.fields.push((at, of.ty, *field));
            }
        }
    }
    /// How often a local is read.
    pub fn reads(&self, id: LocalId) -> u32 {
        self.uses.count(id)
    }
    /// Whether a local, or a part of it, changes after it was set.
    pub fn is_changed(&self, id: LocalId) -> bool {
        self.uses.changed.contains(id.index())
    }
    /// What evaluating `e` can do.
    pub fn get(&self, e: &Expr) -> u8 {
        if self.at.is_empty() {
            0
        } else {
            self.at.get(&std::ptr::from_ref(e)).copied().unwrap_or(0)
        }
    }
    /// Whether what comes after `e` may never run, or later.
    pub fn leaves(&self, e: &Expr) -> bool {
        self.get(e) & (RETURNS | BREAKS | AWAITS) != 0
    }
    /// Whether `e` waits.
    pub fn awaits(&self, e: &Expr) -> bool {
        self.get(e) & AWAITS != 0
    }
}

impl Visitor for Flow<'_> {
    fn local(&mut self, id: &LocalId) {
        if id.index() >= self.uses.reads.len() {
            self.uses.reads.resize(id.index() + 1, 0);
        }
        self.uses.reads[id.index()] += 1;
    }
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.uses.changed.insert(id.index());
        }
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                self.expr(e);
            }
        }
    }
    fn pattern(&mut self, _: &Pattern) {}
    fn expr(&mut self, e: &Expr) {
        let before = std::mem::take(&mut self.now);
        if let Some(id) = super::parts::looked_at(self.program, e) {
            self.uses.look(id);
        }
        match &e.kind {
            ExprKind::Call(func, _, args) => self.call(*func, args, 0),
            ExprKind::CallMut(func, _, _, args) => self.call(*func, args, 1),
            _ => {}
        }
        read::walk_expr(self, e);
        self.now |= match e.kind {
            ExprKind::Try { .. } => RETURNS,
            ExprKind::Await(_) => AWAITS,
            _ => 0,
        };
        if self.now != 0 {
            self.at.insert(e, self.now);
        }
        self.now |= before;
    }
    fn stmt(&mut self, s: &Stmt) {
        let before = std::mem::take(&mut self.now);
        if let StmtKind::For {
            iter: Iter::Value(of),
            ..
        } = &s.kind
            && let Some(id) = base(self.program, of).0
        {
            self.uses.look(id);
        }
        if let StmtKind::Let(id, e) = &s.kind {
            if let (Some(from), true) = base(self.program, e) {
                self.uses.lets.push((from, *id));
            }
            self.expr(e);
        } else {
            read::walk_stmt(self, s);
        }
        match s.kind {
            StmtKind::Return(_) => self.now |= RETURNS,
            StmtKind::Break | StmtKind::Continue => self.now |= BREAKS,
            StmtKind::While(..) | StmtKind::For { .. } => self.now &= !BREAKS,
            StmtKind::Defer(_) => self.now |= DEFERS,
            _ => {}
        }
        self.now |= before;
    }
}

/// Whether the body of a loop has a `break` for it.
pub fn breaks(body: &Expr) -> bool {
    jumps(body, |kind| matches!(kind, StmtKind::Break))
}

/// Whether a loop with this body has a `continue` of its own.
pub fn continues(body: &Expr) -> bool {
    jumps(body, |kind| matches!(kind, StmtKind::Continue))
}

fn jumps(body: &Expr, is_it: fn(&StmtKind) -> bool) -> bool {
    struct Breaks(bool, fn(&StmtKind) -> bool);
    impl Visitor for Breaks {
        fn expr(&mut self, e: &Expr) {
            if !self.0 {
                read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &Stmt) {
            match s.kind {
                _ if (self.1)(&s.kind) => self.0 = true,
                StmtKind::While(..) | StmtKind::For { .. } => {}
                _ => read::walk_stmt(self, s),
            }
        }
    }
    let mut found = Breaks(false, is_it);
    found.expr(body);
    found.0
}
