//! What is known about the cells of the component or service whose code is generated.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::{CellId, CompId, FuncId, ServiceId, TyId};

use crate::code::view::Size;
use crate::js::{self, Stmt, Var};

/// The cells that code can see. Copies are the same cells.
#[derive(Clone, Default)]
pub struct Cells(pub(super) Option<Rc<Scope>>);

pub(super) struct Scope {
    pub(super) comp: CompId,
    pub(super) owner: js::Expr,
    pub(super) cells: RefCell<Vec<Entry>>,
    pub(super) funcs: RefCell<HashMap<FuncId, Var>>,
    /// Functions that something uses and that aren't declared yet.
    pub(super) waiting: RefCell<Vec<FuncId>>,
    /// The functions that whoever uses the component listens to its events with.
    pub(super) events: RefCell<Vec<js::Expr>>,
    /// What whoever uses the component does with each element that becomes its root.
    pub(super) dress: Cell<Option<Var>>,
    /// Views as values that aren't in a view themselves, which are generated when all cells are known.
    pub(super) blocks: RefCell<Vec<(Var, mosaic_ir::BlockId)>>,
    /// Defaults of properties that have such views in them.
    pub(super) late: RefCell<Vec<Stmt>>,
    /// The size of the instance, if anything asks for it.
    pub(super) size: Cell<Option<Size>>,
    /// `watch`es that wait for the size.
    pub(super) watches: RefCell<Vec<Var>>,
    /// The bits that say that the theme is another one.
    pub(super) theme_bits: Cell<u32>,
    /// What follows the theme, and whether something needs it.
    pub(super) theme: Cell<Option<Var>>,
    pub(super) asks_theme: Cell<bool>,
    /// Services that the instance has asked for already.
    pub(super) services: RefCell<HashMap<ServiceId, Var>>,
    /// The bits that stand for them.
    pub(super) followed: RefCell<HashMap<ServiceId, u32>>,
    /// `let`s that are functions.
    pub(super) lazy: RefCell<BitSet>,
    /// See `take_seen`.
    pub(super) seen: RefCell<BTreeSet<CellId>>,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub(super) ty: TyId,
    /// How it is read.
    pub(super) read: js::Expr,
    /// How code reads it that runs at any time, if that is something else, and where to note that it does.
    pub(super) later: Option<(js::Expr, Rc<Cell<bool>>)>,
    /// How the instance is told that it has changed. 0 if nobody wants to know.
    pub(super) bits: u32,
}

impl Cells {
    /// The component whose cells these are.
    pub fn comp(&self) -> Option<CompId> {
        self.0.as_ref().map(|scope| scope.comp)
    }

    pub(super) fn scope(&self) -> &Scope {
        self.0
            .as_deref()
            .expect("only the code of an instance uses its cells")
    }

    /// The variable of a function that has been asked for.
    pub(super) fn func(&self, id: FuncId) -> Option<Var> {
        self.0.as_ref()?.funcs.borrow().get(&id).copied()
    }

    /// An expression for the value of a cell.
    pub fn read(&self, id: CellId) -> js::Expr {
        self.scope().cells.borrow()[id.index()].read.clone()
    }

    /// The same for code that runs at any time, if `is_later`.
    pub(in crate::code) fn read_at(&self, id: CellId, is_later: bool) -> js::Expr {
        if is_later && let Some((read, is_used)) = &self.scope().cells.borrow()[id.index()].later {
            is_used.set(true);
            return read.clone();
        }
        self.scope().seen.borrow_mut().insert(id);
        self.read(id)
    }

    /// The cells that code has read since this was asked last, except code that runs at any time.
    pub(in crate::code) fn take_seen(&self) -> BTreeSet<CellId> {
        self.scope().seen.take()
    }

    pub(in crate::code) fn add_seen(&self, seen: BTreeSet<CellId>) {
        self.scope().seen.borrow_mut().extend(seen);
    }

    /// Says how code reads a cell that runs at any time.
    pub(in crate::code) fn bind_later(&self, id: CellId, read: js::Expr, is_used: Rc<Cell<bool>>) {
        self.scope().cells.borrow_mut()[id.index()].later = Some((read, is_used));
    }

    /// The function that somebody listens to an event of the component with.
    pub(in crate::code) fn event(&self, event: u32) -> js::Expr {
        self.scope().events.borrow()[event as usize].clone()
    }

    pub(in crate::code) fn add_event(&self, f: js::Expr) {
        self.scope().events.borrow_mut().push(f);
    }

    pub(in crate::code) fn dress(&self) -> Option<Var> {
        self.0.as_ref()?.dress.get()
    }

    pub(in crate::code) fn set_dress(&self, var: Var) {
        self.scope().dress.set(Some(var));
    }

    /// Notes a block that has to be generated with the views.
    pub(in crate::code) fn wait_for(&self, var: Var, block: mosaic_ir::BlockId) {
        self.scope().blocks.borrow_mut().push((var, block));
    }

    pub(in crate::code) fn waiting_blocks(&self) -> Vec<(Var, mosaic_ir::BlockId)> {
        std::mem::take(&mut self.scope().blocks.borrow_mut())
    }

    pub(in crate::code) fn set_size(&self, size: Size) {
        self.scope().size.set(Some(size));
    }

    pub(in crate::code) fn size(&self) -> Option<Size> {
        self.0.as_ref()?.size.get()
    }

    /// Notes a `watch` that takes the first size as the value to compare with.
    pub(in crate::code) fn add_watch(&self, var: Var) {
        self.scope().watches.borrow_mut().push(var);
    }

    pub(in crate::code) fn watches(&self) -> Vec<Var> {
        self.scope().watches.borrow().clone()
    }

    /// `var` follows the theme, and `bits` stand for it.
    pub(in crate::code) fn set_theme(&self, var: Var, bits: u32) {
        self.scope().theme.set(Some(var));
        self.scope().theme_bits.set(bits);
    }

    /// Notes that something depends on the theme.
    pub(in crate::code) fn ask_theme(&self) {
        if let Some(scope) = &self.0 {
            scope.asks_theme.set(true);
        }
    }

    /// The variable that follows the theme, and whether anybody wants to know.
    pub(in crate::code) fn theme(&self) -> Option<(Var, bool)> {
        let scope = self.scope();
        Some((scope.theme.get()?, scope.asks_theme.get()))
    }

    pub(in crate::code) fn add_late(&self, stmt: Stmt) {
        self.scope().late.borrow_mut().push(stmt);
    }

    pub(in crate::code) fn late(&self) -> Vec<Stmt> {
        std::mem::take(&mut self.scope().late.borrow_mut())
    }

    /// 0 if the theme can't change, or nobody wants to know.
    pub(in crate::code) fn theme_bits(&self) -> u32 {
        self.0.as_ref().map_or(0, |scope| scope.theme_bits.get())
    }

    /// Says how a cell is read from now on.
    pub fn bind(&self, id: CellId, read: js::Expr) {
        self.scope().cells.borrow_mut()[id.index()].read = read;
    }

    /// The same for a `let` that is computed when it is read.
    pub(in crate::code) fn bind_lazy(&self, id: CellId, read: js::Expr) {
        self.scope().lazy.borrow_mut().insert(id.index());
        self.bind(id, read);
    }

    /// Whether a `let` is computed when it is read.
    pub(in crate::code) fn is_lazy(&self, id: CellId) -> bool {
        self.scope().lazy.borrow().contains(id.index())
    }

    /// Says which bits stand for a cell.
    pub fn set_bits(&self, id: CellId, bits: u32) {
        self.scope().cells.borrow_mut()[id.index()].bits = bits;
    }

    pub(in crate::code) fn ty(&self, id: CellId) -> TyId {
        self.scope().cells.borrow()[id.index()].ty
    }

    /// The instance, and what stands for a cell in it, if somebody wants to know about its changes.
    pub(in crate::code) fn bits(&self, id: CellId) -> Option<(js::Expr, u32)> {
        let scope = self.scope();
        let bits = scope.cells.borrow()[id.index()].bits;
        (bits != 0).then(|| (scope.owner.clone(), bits))
    }
}
