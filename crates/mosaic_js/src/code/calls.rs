//! What code reads through functions of services. A service that has changed makes everything out of date that its functions have given, as far as
//! they read what has changed.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, Code, CompKind, Component, Expr, ExprKind, FuncBody, FuncId, Program,
    ServiceId, StmtKind,
};

/// All bits of a service.
const ALL: u32 = u32::MAX;

/// Something that code uses of a service: a function or a cell, by its number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Used {
    Func(ServiceId, u32),
    Cell(ServiceId, u32),
}

/// Which services the code of a program depends on.
pub(in crate::code) struct Calls {
    /// What functions use, themselves or through others that they call.
    by_func: HashMap<FuncId, BTreeSet<Used>>,
    /// The bits of the cells that functions and cells of services depend on in the instance of the service. Those without any aren't there.
    bits: HashMap<Used, u32>,
    /// Services whose changes some instance follows.
    followed: BitSet,
    /// Services of which somebody can notice when an instance is made.
    noticed: BitSet,
}

impl Calls {
    /// Looks at all functions and services.
    pub fn of(program: &Program) -> Self {
        let by_func = by_func(program);
        let mut out = Self {
            noticed: noticed(program, &by_func),
            by_func,
            bits: HashMap::new(),
            followed: BitSet::new(),
        };
        let mut made_by: HashMap<ServiceId, Vec<&Component>> = HashMap::new();
        for comp in &program.comps {
            if let Some(of) = &comp.implements {
                made_by.entry(of.service).or_default().push(comp);
            }
        }
        // An implementation can use other services, and those others again.
        loop {
            let mut found = HashMap::new();
            for (service, of) in program.services.iter_enumerated() {
                let comps = made_by.get(&service).map_or(&[][..], Vec::as_slice);
                let methods = (0..of.methods.len() as u32).map(|i| Used::Func(service, i));
                let cells = (0..of.cells.len() as u32).map(|i| Used::Cell(service, i));
                for used in methods.chain(cells) {
                    let bits = out.bits_in_service(program, comps, used);
                    if bits != 0 {
                        found.insert(used, bits);
                    }
                }
            }
            if found == out.bits {
                break;
            }
            out.bits = found;
        }
        for comp in &program.comps {
            let cells = comp.cells.iter().filter_map(|cell| match cell.kind {
                CellKind::Service(id, _) => Some(id),
                _ => None,
            });
            for id in out.in_component(comp).into_keys().chain(cells) {
                out.followed.insert(id.index());
            }
        }
        out
    }

    /// Whether some instance follows the changes of a service.
    pub fn is_followed(&self, id: ServiceId) -> bool {
        self.followed.contains(id.index())
    }

    /// Whether somebody can notice when an instance of a service is made: it has effects, or its first values can be others at another time.
    pub fn is_noticed(&self, id: ServiceId) -> bool {
        self.noticed.contains(id.index())
    }

    /// The services that an expression depends on, each with the bits of what it reads there.
    pub fn in_expr(&self, e: &Expr) -> BTreeMap<ServiceId, u32> {
        let mut found = BTreeSet::new();
        self.add_expr(e, &mut found);
        self.with_bits(&found)
    }

    /// Those that a function depends on.
    pub fn in_func(&self, id: FuncId) -> BTreeMap<ServiceId, u32> {
        self.by_func
            .get(&id)
            .map(|found| self.with_bits(found))
            .unwrap_or_default()
    }

    /// Those that anything in a component depends on that is computed again: cells, views and what `watch` looks at. For a service also what its
    /// functions depend on, because it passes changes on.
    pub fn in_component(&self, comp: &Component) -> BTreeMap<ServiceId, u32> {
        let mut found = BTreeSet::new();
        mosaic_ir::visit::each_code(comp, &mut |_, code| self.add_expr(&code.expr, &mut found));
        if let CompKind::Layout(func) | CompKind::Draw(func) = comp.kind {
            found.extend(self.by_func.get(&func).into_iter().flatten());
        }
        for func in comp.implements.iter().flat_map(|of| &of.methods) {
            found.extend(self.by_func.get(func).into_iter().flatten());
        }
        // The optimizer may have found out that nothing needs what the text of an `async computed` names. It counts all the same.
        for cell in &comp.cells {
            if let CellKind::Async {
                text: Some(text), ..
            } = &cell.kind
            {
                found.extend(
                    text.inputs
                        .iter()
                        .filter_map(|id| match comp.cells[*id].kind {
                            CellKind::Service(service, n) => Some(Used::Cell(service, n)),
                            _ => None,
                        }),
                );
            }
        }
        self.with_bits(&found)
    }

    /// The bits of a cell of a service.
    pub fn cell(&self, service: ServiceId, cell: u32) -> u32 {
        self.bits
            .get(&Used::Cell(service, cell))
            .copied()
            .unwrap_or(0)
    }

    fn with_bits(&self, found: &BTreeSet<Used>) -> BTreeMap<ServiceId, u32> {
        let mut out = BTreeMap::new();
        for used in found {
            let (Used::Func(service, _) | Used::Cell(service, _)) = used;
            if let Some(bits) = self.bits.get(used) {
                *out.entry(*service).or_insert(0) |= bits;
            }
        }
        out
    }

    fn add_expr(&self, e: &Expr, into: &mut BTreeSet<Used>) {
        let mut direct = Direct::default();
        direct.expr(e);
        into.extend(direct.used);
        for id in direct.funcs {
            into.extend(self.by_func.get(&id).into_iter().flatten());
        }
    }

    /// `comps` are the implementations of the service.
    fn bits_in_service(&self, program: &Program, comps: &[&Component], used: Used) -> u32 {
        let mut out = 0;
        let mut count = 0;
        for comp in comps {
            let Some(of) = &comp.implements else {
                continue;
            };
            let bits = match used {
                Used::Func(_, i) => {
                    let func = of.methods[i as usize];
                    let cells = self.cells(program, comp, &program.funcs[func].reads);
                    if self.in_func(func).is_empty() {
                        cells
                    } else {
                        ALL
                    }
                }
                Used::Cell(_, i) => {
                    let mut read = BitSet::new();
                    read.insert(of.cells[i as usize].index());
                    self.cells(program, comp, &read)
                }
            };
            count += u32::from(bits != 0);
            out |= bits;
        }
        // Each implementation has bits of its own.
        if count > 1 { ALL } else { out }
    }

    /// The bits that cells depend on in the end.
    fn cells(&self, program: &Program, of: &Component, read: &BitSet) -> u32 {
        let bits = own_bits(of);
        let mut next: Vec<CellId> = read.iter().map(CellId::new).collect();
        let mut seen = BitSet::new();
        let mut out = 0;
        while let Some(id) = next.pop() {
            if !seen.insert(id.index()) {
                continue;
            }
            match &of.cells[id].kind {
                CellKind::Computed(code) | CellKind::Let(code) => {
                    if !self.in_expr(&code.expr).is_empty() {
                        return ALL;
                    }
                    next.extend(cells_of(program, code).iter().map(CellId::new));
                }
                CellKind::LastValue(of) => next.push(*of),
                // They share bits of others when the instance is made.
                CellKind::Service(..) | CellKind::Environment(_) => return ALL,
                _ => out |= bits[id.index()],
            }
        }
        out
    }
}

/// The cells that a code reads, also through functions of the instance, without going into computed ones.
pub(in crate::code) fn cells_of(program: &Program, code: &Code) -> BitSet {
    cells_of_expr(program, &code.expr)
}

/// The same for an expression.
pub(in crate::code) fn cells_of_expr(program: &Program, e: &Expr) -> BitSet {
    struct Reads<'a>(&'a Program, BitSet);
    impl Visitor for Reads<'_> {
        fn cell(&mut self, id: &CellId) {
            self.1.insert(id.index());
        }
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
            if self.0.funcs[*id].owner.is_some() {
                self.1.union_with(&self.0.funcs[*id].reads);
            }
        }
    }
    let mut reads = Reads(program, BitSet::new());
    reads.expr(e);
    reads.1
}

/// The bits of the cells of an instance without views.
pub(in crate::code) fn own_bits(of: &Component) -> Vec<u32> {
    let mut bit = 1_u32;
    let give = |cell: &mosaic_ir::Cell| {
        let is_derived = matches!(cell.kind, CellKind::Computed(_) | CellKind::LastValue(_));
        if cell.block.is_some() || is_derived {
            return 0;
        }
        let own = bit;
        // The last one is for all the rest.
        bit = if bit == 1 << 30 { bit } else { bit << 1 };
        own
    };
    of.cells.iter().map(give).collect()
}

/// Services of which somebody can notice when an instance is made.
fn noticed(program: &Program, by_func: &HashMap<FuncId, BTreeSet<Used>>) -> BitSet {
    let mut out = BitSet::new();
    let mut goes_on = true;
    // Those that it uses are made together with it.
    while goes_on {
        goes_on = false;
        for comp in &program.comps {
            let Some(of) = &comp.implements else { continue };
            let is_noticed = !comp.mounts.is_empty()
                || !comp.watches.is_empty()
                || comp.consumes.iter().any(|id| out.contains(id.index()))
                || comp.cells.iter().any(|cell| match &cell.kind {
                    CellKind::Async { .. } => true,
                    CellKind::State(code) => {
                        does_something(program, &code.expr)
                            || could_stop(program, &code.expr)
                            || starts_from_outside(program, by_func, comp, code)
                    }
                    _ => false,
                });
            goes_on |= is_noticed && out.insert(of.service.index());
        }
    }
    out
}

/// Whether the first value of a state comes from something outside of the service, which can be another one later: what other services have or give, a
/// property, a context, or something of the window.
fn starts_from_outside(
    program: &Program,
    by_func: &HashMap<FuncId, BTreeSet<Used>>,
    comp: &Component,
    code: &Code,
) -> bool {
    let mut direct = Direct::default();
    direct.expr(&code.expr);
    let mut funcs = direct.funcs.iter();
    let mut cells = cells_of(program, code);
    // What a computed cell reads counts, too.
    let mut waiting: Vec<usize> = cells.iter().collect();
    while let Some(id) = waiting.pop() {
        if let CellKind::Computed(code) = &comp.cells[CellId::new(id)].kind {
            let more = cells_of(program, code);
            waiting.extend(more.iter().filter(|id| cells.insert(*id)));
        }
    }
    let is_outside = |id: usize| {
        !matches!(
            comp.cells[CellId::new(id)].kind,
            CellKind::State(_) | CellKind::Computed(_)
        )
    };
    !direct.used.is_empty()
        || funcs.any(|id| by_func.contains_key(id))
        || cells.iter().any(is_outside)
}

/// Whether evaluating a value could stop the program. Numbers that are known are computed already, so what is left of arithmetic with integers can.
fn could_stop(program: &Program, e: &Expr) -> bool {
    struct Search<'p> {
        program: &'p Program,
        found: bool,
        seen: HashSet<FuncId>,
    }
    impl Visitor for Search<'_> {
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
            if !self.found && self.seen.insert(*id) {
                match &self.program.funcs[*id].body {
                    FuncBody::Expr(body) => self.expr(body),
                    FuncBody::Intrinsic(name) => {
                        self.found |= mosaic_ir::intrinsics::info(name.as_str()).stops;
                    }
                    _ => self.found = true,
                }
            }
        }
        fn expr(&mut self, e: &Expr) {
            use mosaic_ir::BinaryOp as B;
            self.found |= match &e.kind {
                ExprKind::Binary(B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge, ..) => false,
                ExprKind::Binary(_, a, _) | ExprKind::Unary(_, a) => {
                    matches!(self.program.types.get(a.ty), mosaic_ir::Ty::Int(_))
                }
                ExprKind::CallValue(..) | ExprKind::Panic(_) => true,
                _ => false,
            };
            walk::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &mosaic_ir::Stmt) {
            self.found |= matches!(s.kind, StmtKind::While(..));
            walk::walk_stmt(self, s);
        }
    }
    let mut search = Search {
        program,
        found: false,
        seen: HashSet::new(),
    };
    search.expr(e);
    search.found
}

/// Whether evaluating a value can change something outside of it, or uses a service.
pub(in crate::code) fn does_something(program: &Program, e: &Expr) -> bool {
    struct Search<'p> {
        program: &'p Program,
        found: bool,
        seen: HashSet<FuncId>,
    }
    impl Visitor for Search<'_> {
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
            if !self.found && self.seen.insert(*id) {
                match &self.program.funcs[*id].body {
                    FuncBody::Expr(body) => self.expr(body),
                    FuncBody::Intrinsic(name) => {
                        self.found |= !mosaic_ir::intrinsics::info(name.as_str()).pure;
                    }
                    _ => self.found = true,
                }
            }
        }
        fn expr(&mut self, e: &Expr) {
            self.found |= matches!(
                e.kind,
                ExprKind::CallService(..) | ExprKind::Emit(..) | ExprKind::Spawn(_)
            );
            walk::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &mosaic_ir::Stmt) {
            self.found |= matches!(s.kind, StmtKind::Defer(_));
            walk::walk_stmt(self, s);
        }
    }
    let mut search = Search {
        program,
        found: false,
        seen: HashSet::new(),
    };
    search.expr(e);
    search.found
}

/// What stands in some code itself.
#[derive(Default)]
struct Direct {
    used: BTreeSet<Used>,
    funcs: Vec<FuncId>,
}

impl Visitor for Direct {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::CallService(service, i, _) => {
                self.used.insert(Used::Func(*service, *i));
            }
            ExprKind::ServiceCell(service, i) => {
                self.used.insert(Used::Cell(*service, *i));
            }
            _ => {}
        }
        walk::walk_expr(self, e);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
        self.funcs.push(*id);
    }
}

fn by_func(program: &Program) -> HashMap<FuncId, BTreeSet<Used>> {
    let mut out: HashMap<FuncId, BTreeSet<Used>> = HashMap::new();
    let mut callers: HashMap<FuncId, Vec<FuncId>> = HashMap::new();
    for (id, func) in program.funcs.iter_enumerated() {
        let mut direct = Direct::default();
        match &func.body {
            FuncBody::Expr(body) => direct.expr(body),
            FuncBody::Kernel(kernel) => direct.funcs.push(program.kernels[*kernel].reference),
            _ => {}
        }
        for called in direct.funcs {
            callers.entry(called).or_default().push(id);
        }
        if !direct.used.is_empty() {
            out.insert(id, direct.used);
        }
    }
    let mut waiting: Vec<FuncId> = out.keys().copied().collect();
    while let Some(id) = waiting.pop() {
        let used = out[&id].clone();
        for caller in callers.get(&id).into_iter().flatten() {
            let all = out.entry(*caller).or_default();
            let count = all.len();
            all.extend(used.iter().copied());
            if all.len() > count {
                waiting.push(*caller);
            }
        }
    }
    out
}
