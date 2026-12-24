//! Which expressions can leave the code around them, or wait.

use std::collections::HashMap;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Expr, ExprKind, LocalId, Pattern, Place, PlaceRoot, PlaceStep, Stmt, StmtKind};

/// Returns from the function, also with `?`.
pub const RETURNS: u8 = 1;
/// Leaves a loop around it, or starts its next round.
pub const BREAKS: u8 = 2;
/// Waits.
pub const AWAITS: u8 = 4;
/// Has something that runs at the end of a block.
pub const DEFERS: u8 = 8;

/// The expressions that do one of these, by address, and how often each local is read.
#[derive(Default)]
pub struct Flow {
    at: HashMap<*const Expr, u8>,
    now: u8,
    reads: Vec<u32>,
    /// Locals that get another value after their first one.
    changed: BitSet,
}

impl Flow {
    /// Looks at a body.
    pub fn of(body: &Expr) -> Self {
        let mut flow = Self::default();
        flow.expr(body);
        flow
    }
    /// How often a local is read.
    pub fn reads(&self, id: LocalId) -> u32 {
        self.reads.get(id.index()).copied().unwrap_or(0)
    }
    /// Whether a local, or a part of it, changes after it was set.
    pub fn is_changed(&self, id: LocalId) -> bool {
        self.changed.contains(id.index())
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

impl Visitor for Flow {
    fn local(&mut self, id: &LocalId) {
        if id.index() >= self.reads.len() {
            self.reads.resize(id.index() + 1, 0);
        }
        self.reads[id.index()] += 1;
    }
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.changed.insert(id.index());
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
        if let StmtKind::Let(_, e) = &s.kind {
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
    struct Breaks(bool);
    impl Visitor for Breaks {
        fn expr(&mut self, e: &Expr) {
            if !self.0 {
                read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &Stmt) {
            match s.kind {
                StmtKind::Break => self.0 = true,
                StmtKind::While(..) | StmtKind::For { .. } => {}
                _ => read::walk_stmt(self, s),
            }
        }
    }
    let mut found = Breaks(false);
    found.expr(body);
    found.0
}
