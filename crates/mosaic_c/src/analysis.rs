//! What is known about functions before any of them is written: which can call themselves, which can stop the program, how each takes its
//! parameters, and which are used as values.

use crate::maps::HashMap;

use crate::known::Known;
use crate::parallel::for_each;
use mosaic_base::{BitSet, Idx, IndexVec};
use mosaic_ir::stops::cell_can_stop;
use mosaic_ir::uses::{Body, Calls, Uses};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Arm, BinaryOp, CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, GlobalId, Iter,
    JsonOp, PlaceStep, Program, Stmt, StmtKind, Ty, TyId, UnaryOp, intrinsics,
};

use crate::context::{Cx, Param};
use crate::services::Services;
use crate::types::layout::{Layouts, Repr, values_in};

/// Facts about functions. See the [module](self).
pub struct Analysis {
    /// How each function takes its parameters, without captures.
    pub params: IndexVec<FuncId, Vec<Param>>,
    /// Can call itself, directly or through others.
    pub recursive: IndexVec<FuncId, bool>,
    /// Can stop the program, or never end.
    pub stops: IndexVec<FuncId, bool>,
    /// Leaves out checks because something before it was checked, perhaps in who calls it.
    pub relies: IndexVec<FuncId, bool>,
    /// The type of functions that are used as values.
    pub values: HashMap<FuncId, TyId>,
    /// Is called by its name somewhere.
    pub called: IndexVec<FuncId, bool>,
    /// What each function needs, each constant, and the values for the fields of each struct and the
    /// parts of each enum.
    by_func: Vec<Asks>,
    by_global: Vec<Asks>,
    by_struct: Vec<Asks>,
    by_enum: Vec<Asks>,
}

/// What a piece of code needs.
#[derive(Default)]
struct Asks {
    /// Functions that it names, as calls or values.
    funcs: Vec<FuncId>,
    globals: Vec<GlobalId>,
    /// Types of values that come from outside, so that they are checked and get what is missing.
    reads: Vec<TyId>,
}

/// What stands in one body.
#[derive(Default)]
struct Sites {
    calls: Vec<FuncId>,
    values: Vec<(FuncId, TyId)>,
    calls_values: Vec<TyId>,
    globals: Vec<GlobalId>,
    /// Types of values that come from outside.
    reads: Vec<TyId>,
    /// Cells of a component, which may have to be computed first.
    cells: Vec<CellId>,
    stops: bool,
    /// A check is left out.
    relies: bool,
}

struct Scan<'a, 'p> {
    program: &'p Program,
    proofs: &'a Known<'p>,
    layouts: &'a Layouts,
    services: &'a Services,
    sites: Sites,
}

impl Scan<'_, '_> {
    fn is_int(&self, ty: TyId) -> bool {
        matches!(self.layouts.get(ty).repr, Repr::Int(_))
    }

    /// There is something that the language checks.
    fn check(&mut self, is_safe: bool) {
        self.sites.stops |= !is_safe;
        self.sites.relies |= is_safe;
    }
}

impl Visitor for Scan<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => {
                match &self.program.funcs[*func].body {
                    FuncBody::Intrinsic(name) if intrinsics::info(name.as_str()).stops => {
                        self.check(self.proofs.is_safe(e))
                    }
                    FuncBody::Intrinsic(_) => {}
                    FuncBody::Expr(_) | FuncBody::Kernel(_) => {}
                    _ => self.sites.stops = true,
                }
                self.sites.calls.push(*func);
            }
            ExprKind::CallValue(callee, _) => {
                self.sites.calls_values.push(self.layouts.base(callee.ty));
                self.sites.stops = true;
            }
            ExprKind::Closure(func, _) => self.sites.values.push((*func, e.ty)),
            ExprKind::Global(id) => self.sites.globals.push(*id),
            ExprKind::Cell(id) => self.sites.cells.push(*id),
            ExprKind::Unary(UnaryOp::Neg, _) if self.is_int(e.ty) => {
                self.check(self.proofs.is_safe(e))
            }
            ExprKind::Binary(op, a, _) if self.is_int(a.ty) => {
                let can_stop = !matches!(
                    op,
                    BinaryOp::Eq
                        | BinaryOp::Ne
                        | BinaryOp::Lt
                        | BinaryOp::Le
                        | BinaryOp::Gt
                        | BinaryOp::Ge
                        | BinaryOp::BitAnd
                        | BinaryOp::BitOr
                        | BinaryOp::BitXor
                );
                if can_stop {
                    self.check(self.proofs.is_safe(e));
                }
            }
            ExprKind::CallService(service, method, _) => {
                self.sites.stops = true;
                self.sites
                    .calls
                    .extend(self.services.function(self.program, *service, *method));
            }
            ExprKind::CheckRefined(id, _) => {
                self.sites.calls.push(self.program.refined[*id].condition)
            }
            ExprKind::Json(JsonOp::Decode, _) => {
                self.sites.reads.push(e.ty);
                self.sites.stops = true;
            }
            ExprKind::Json(JsonOp::Encode, _)
            | ExprKind::Panic(_)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::Emit(..)
            | ExprKind::MakeView(_)
            | ExprKind::MakeService(..)
            | ExprKind::ViewBlock(_) => self.sites.stops = true,
            _ => {}
        }
        read::walk_expr(self, e);
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::AssignOp(_, place, _) if self.is_int(place.ty) => {
                self.check(self.proofs.is_update_safe(s))
            }
            StmtKind::While(..) => self.sites.stops = true, // it may never end
            _ => {}
        }
        read::walk_stmt(self, s);
    }
    fn place(&mut self, place: &mosaic_ir::Place) {
        for step in &place.path {
            if let PlaceStep::Index(e) = step {
                self.check(self.proofs.is_index_safe(e));
            }
        }
        read::walk_place(self, place);
    }
}

/// The function whose body a call of `func` runs: for a kernel, its definition.
pub fn target(program: &Program, func: FuncId) -> FuncId {
    match program.funcs[func].body {
        FuncBody::Kernel(kernel) => program.kernels[kernel].reference,
        _ => func,
    }
}

impl Analysis {
    /// Looks at every function. `exports` are called from outside.
    pub fn of(
        program: &Program,
        calls: &Calls,
        proofs: &Known,
        layouts: &Layouts,
        services: &Services,
        exports: &[FuncId],
        is_develop: bool,
    ) -> Self {
        let scan = |body: Option<&Expr>| {
            let mut scan = Scan {
                program,
                proofs,
                layouts,
                services,
                sites: Sites::default(),
            };
            if let Some(body) = body {
                scan.expr(body);
            }
            scan.sites
        };
        let funcs: IndexVec<FuncId, Sites> = for_each(program.funcs.len(), 512, |i| {
            scan(match &program.funcs[FuncId::new(i)].body {
                FuncBody::Expr(e) => Some(e),
                _ => None,
            })
        })
        .into_iter()
        .collect();
        let globals: IndexVec<GlobalId, Sites> = program
            .globals
            .iter()
            .map(|g| scan(Some(&g.value.expr)))
            .collect();

        let mut values = HashMap::default();
        let mut called: IndexVec<FuncId, bool> = program.funcs.iter().map(|_| false).collect();
        let mut others = Sites::default();
        let mut rest = Scan {
            program,
            proofs,
            layouts,
            services,
            sites: Sites::default(),
        };
        let structs: Vec<Sites> = (program.structs.iter())
            .map(|s| {
                let codes = s.fields.iter().filter_map(|f| f.default.as_ref());
                codes.for_each(|code| rest.expr(&code.expr));
                std::mem::take(&mut rest.sites)
            })
            .collect();
        let enums: Vec<Sites> = (program.enums.iter())
            .map(|e| {
                let codes = e.cases.iter().flat_map(|c| c.defaults.iter().flatten());
                codes.for_each(|code| rest.expr(&code.expr));
                std::mem::take(&mut rest.sites)
            })
            .collect();
        program
            .contexts
            .iter()
            .for_each(|context| rest.expr(&context.default.expr));
        program.comps.iter().for_each(|comp| rest.component(comp));
        others.calls.append(&mut rest.sites.calls);
        others.values.append(&mut rest.sites.values);
        for sites in (funcs.iter().chain(globals.iter()))
            .chain(&structs)
            .chain(&enums)
            .chain([&others])
        {
            values.extend(sites.values.iter().copied());
            sites.calls.iter().for_each(|f| called[*f] = true);
        }
        for refined in &program.refined {
            called[refined.condition] = true;
        }
        exports.iter().for_each(|f| called[*f] = true);

        let edges = edges(program, layouts, &funcs, &globals, &values);
        let recursive: IndexVec<FuncId, bool> = crate::types::circles::circles(edges.clone())
            .into_iter()
            .map(|g| g != 0)
            .collect();
        let stops = stops(program, &funcs, &globals, &recursive, &edges);
        let relies = funcs
            .iter()
            .map(|sites| sites.relies || sites.globals.iter().any(|g| globals[*g].relies))
            .collect();
        let relies = spread(program, relies, &edges);
        let parts = if is_develop {
            // Files are made one by one there, and a change in one could change how a function in another one is called.
            Vec::new()
        } else {
            crate::lent::parts(program, layouts, |func| {
                values.contains_key(&func)
                    || exports.contains(&func)
                    || program.refined.iter().any(|r| r.condition == func)
            })
        };
        let params = params(program, calls, layouts, &values, &called, &parts);
        let asks = |sites: Sites| Asks {
            funcs: (sites.calls.iter())
                .chain(sites.values.iter().map(|(f, _)| f))
                .map(|f| target(program, *f))
                .collect(),
            globals: sites.globals,
            reads: sites.reads,
        };
        let by_func = (program.funcs.iter().zip(funcs.raw))
            .map(|(f, mut sites)| {
                if matches!(f.body, FuncBody::Extern(..)) {
                    let params = f.locals.raw.iter().take(f.params as usize);
                    sites.reads.extend(params.map(|l| l.ty));
                    sites.reads.push(f.ret);
                }
                asks(sites)
            })
            .collect();
        Self {
            params,
            recursive,
            stops,
            relies,
            values,
            called,
            by_func,
            by_global: globals.raw.into_iter().map(asks).collect(),
            by_struct: structs.into_iter().map(asks).collect(),
            by_enum: enums.into_iter().map(asks).collect(),
        }
    }

    /// Every function that `roots` may need, in the order of the program.
    pub fn reachable(
        &self,
        program: &Program,
        roots: impl IntoIterator<Item = FuncId>,
    ) -> Vec<FuncId> {
        let (mut funcs, mut globals, mut types) = (BitSet::new(), BitSet::new(), BitSet::new());
        let mut waiting = Asks {
            funcs: roots.into_iter().collect(),
            ..Asks::default()
        };
        loop {
            let found = if let Some(func) = waiting.funcs.pop() {
                (funcs.insert(func.index())).then(|| &self.by_func[func.index()])
            } else if let Some(global) = waiting.globals.pop() {
                (globals.insert(global.index())).then(|| &self.by_global[global.index()])
            } else if let Some(ty) = waiting.reads.pop() {
                if !types.insert(ty.index()) {
                    continue;
                }
                waiting.reads.extend(values_in(program, ty));
                match program.types.get(ty) {
                    Ty::Refined(id) => {
                        let refined = &program.refined[*id];
                        waiting.funcs.push(target(program, refined.condition));
                        None
                    }
                    Ty::Struct(id, _) => Some(&self.by_struct[id.index()]),
                    Ty::Enum(id, _) => Some(&self.by_enum[id.index()]),
                    _ => None,
                }
            } else {
                return funcs.iter().map(FuncId::new).collect();
            };
            if let Some(asks) = found {
                waiting.funcs.extend(&asks.funcs);
                waiting.globals.extend(&asks.globals);
                waiting.reads.extend(&asks.reads);
            }
        }
    }

    /// Whether a function is only ever used as a value, so that it needs no form for calls by name.
    pub fn is_lambda(&self, program: &Program, func: FuncId) -> bool {
        self.values.contains_key(&func) && (!self.called[func] || program.funcs[func].captures > 0)
    }
}

/// Who may run whom.
fn edges(
    program: &Program,
    layouts: &Layouts,
    funcs: &IndexVec<FuncId, Sites>,
    globals: &IndexVec<GlobalId, Sites>,
    values: &HashMap<FuncId, TyId>,
) -> Vec<Vec<usize>> {
    let mut of_type: HashMap<TyId, Vec<usize>> = HashMap::default();
    for (func, ty) in values {
        of_type
            .entry(layouts.base(*ty))
            .or_default()
            .push(target(program, *func).index());
    }
    // Constants are computed where they are used first.
    let mut by_global: Vec<Vec<usize>> = Vec::new();
    let mut later = Vec::new();
    for sites in globals.iter() {
        let mut list: Vec<usize> = sites
            .calls
            .iter()
            .map(|f| target(program, *f).index())
            .collect();
        sites
            .calls_values
            .iter()
            .filter_map(|ty| of_type.get(ty))
            .for_each(|all| list.extend(all));
        by_global.push(list);
        later.push(sites.globals.clone());
    }
    let all = |sites: &Sites| {
        let mut list: Vec<usize> = sites
            .calls
            .iter()
            .map(|f| target(program, *f).index())
            .collect();
        sites
            .calls_values
            .iter()
            .filter_map(|ty| of_type.get(ty))
            .for_each(|all| list.extend(all));
        let mut seen = BitSet::new();
        let mut waiting = sites.globals.clone();
        while let Some(global) = waiting.pop() {
            if !seen.contains(global.index()) {
                seen.insert(global.index());
                list.extend(&by_global[global.index()]);
                waiting.extend(&later[global.index()]);
            }
        }
        list.sort_unstable();
        list.dedup();
        list
    };
    funcs.iter().map(all).collect()
}

/// Whether code of a component can stop, also in a value that it has computed first.
pub(crate) fn can_stop(cx: &Cx, comp: CompId, expr: &Expr) -> bool {
    let program = cx.program;
    let mut cells = Vec::new();
    let mut globals = Vec::new();
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        let mut scan = Scan {
            program,
            proofs: &cx.proofs,
            layouts: &cx.layouts,
            services: &cx.services,
            sites: Sites::default(),
        };
        scan.expr(expr);
        let sites = scan.sites;
        if sites.stops || sites.calls.iter().any(|func| cx.analysis.stops[*func]) {
            return true;
        }
        for id in sites.globals {
            if !globals.contains(&id) {
                globals.push(id);
                left.push(&program.globals[id].value.expr);
            }
        }
        for id in sites.cells {
            if !cells.contains(&id) {
                cells.push(id);
                match &program.comps[comp].cells[id].kind {
                    CellKind::Computed(code) | CellKind::Let(code) => left.push(&code.expr),
                    CellKind::Prop | CellKind::Service(..)
                        if cell_can_stop(program, comp, id, &|e| cx.proofs.is_safe(e)) =>
                    {
                        return true;
                    }
                    _ => {}
                }
            }
        }
    }
    false
}

/// Which functions can stop, by themselves or in what they call.
fn stops(
    program: &Program,
    funcs: &IndexVec<FuncId, Sites>,
    globals: &IndexVec<GlobalId, Sites>,
    recursive: &IndexVec<FuncId, bool>,
    edges: &[Vec<usize>],
) -> IndexVec<FuncId, bool> {
    let by_global = |sites: &Sites| {
        sites
            .globals
            .iter()
            .any(|g| globals[*g].stops || !globals[*g].calls.is_empty())
    };
    let stops = program
        .funcs
        .iter_enumerated()
        .map(|(id, f)| match &f.body {
            FuncBody::Expr(_) => {
                funcs[id].stops
                    || !funcs[id].cells.is_empty()
                    || recursive[id]
                    || f.is_async
                    || by_global(&funcs[id])
            }
            FuncBody::Kernel(_) => false,
            FuncBody::Intrinsic(name) => intrinsics::info(name.as_str()).stops,
            _ => true,
        })
        .collect();
    spread(program, stops, edges)
}

/// What is true for a function is true for everyone who calls it.
fn spread(
    program: &Program,
    mut found: IndexVec<FuncId, bool>,
    edges: &[Vec<usize>],
) -> IndexVec<FuncId, bool> {
    let mut from: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    for (caller, callees) in edges.iter().enumerate() {
        // Whether a call of a library function can stop is known for each call.
        callees
            .iter()
            .filter(|c| matches!(program.funcs[FuncId(**c as u32)].body, FuncBody::Expr(_)))
            .for_each(|c| from[*c].push(caller));
    }
    let mut waiting: Vec<usize> = found
        .iter()
        .enumerate()
        .filter(|(_, s)| **s)
        .map(|(i, _)| i)
        .collect();
    while let Some(callee) = waiting.pop() {
        for caller in &from[callee] {
            let caller_id = FuncId(*caller as u32);
            if !found[caller_id] {
                found[caller_id] = true;
                waiting.push(*caller);
            }
        }
    }
    for (id, f) in program.funcs.iter_enumerated() {
        if let FuncBody::Kernel(kernel) = f.body {
            found[id] = found[program.kernels[kernel].reference];
        }
    }
    found
}

/// Whether a function of the library takes over the owner of this argument, counted from `self`.
pub fn takes_over(intrinsic: &str, arg: usize) -> bool {
    match intrinsic {
        "list.slice" | "list.concat" | crate::sorts::SORT => arg == 0,
        "list.push" | "list.insert" => arg == 1,
        _ => false,
    }
}

/// Decides which parameters are given: those with an owner that some path through the function puts somewhere at their last use.
fn params(
    program: &Program,
    calls: &Calls,
    layouts: &Layouts,
    values: &HashMap<FuncId, TyId>,
    called: &IndexVec<FuncId, bool>,
    parts: &[(FuncId, u32)],
) -> IndexVec<FuncId, Vec<Param>> {
    let mut params: IndexVec<FuncId, Vec<Param>> = program
        .funcs
        .iter()
        .map(|f| vec![Param::Lent; f.params as usize])
        .collect();
    for (func, p) in parts {
        params[*func][*p as usize] = Param::Part;
    }
    let mut open = Vec::new();
    for (id, f) in program.funcs.iter_enumerated() {
        let is_lambda = values.contains_key(&id) && (!called[id] || f.captures > 0);
        let is_written = matches!(f.body, FuncBody::Expr(_));
        let mut has_open = false;
        for (p, how) in params[id].iter_mut().enumerate() {
            let local = &f.locals[mosaic_ir::LocalId(f.captures + p as u32)];
            if p == 0 && f.inout_self {
                *how = Param::Changed;
            } else if is_written
                && !is_lambda
                && *how == Param::Lent
                && layouts.get(local.ty).counted
            {
                if f.is_async {
                    *how = Param::Given;
                } else {
                    has_open = true;
                }
            }
        }
        if has_open {
            open.push(id);
        }
    }
    let uses: Vec<Uses> = open
        .iter()
        .map(|id| Uses::of(calls, Body::Func(*id)))
        .collect();
    loop {
        let mut found = Vec::new();
        for (id, uses) in open.iter().zip(&uses) {
            let f = &program.funcs[*id];
            let FuncBody::Expr(body) = &f.body else {
                continue;
            };
            let mut owners = Owners {
                program,
                uses,
                params: &params,
                captures: f.captures,
                count: f.params,
                given: BitSet::new(),
            };
            owners.go(body, true);
            for p in owners.given.iter() {
                if params[*id][p] == Param::Lent
                    && layouts
                        .get(f.locals[mosaic_ir::LocalId(f.captures + p as u32)].ty)
                        .counted
                {
                    found.push((*id, p));
                }
            }
        }
        if found.is_empty() {
            return params;
        }
        for (id, p) in found {
            params[id][p] = Param::Given;
        }
    }
}

/// Looks for last uses of parameters in places that want an owner.
struct Owners<'a, 'c> {
    program: &'a Program,
    uses: &'a Uses<'c>,
    params: &'a IndexVec<FuncId, Vec<Param>>,
    captures: u32,
    count: u32,
    given: BitSet,
}

impl Owners<'_, '_> {
    fn all<'e>(&mut self, parts: impl IntoIterator<Item = &'e Expr>, own: bool) {
        parts.into_iter().for_each(|e| self.go(e, own));
    }

    fn call(&mut self, func: FuncId, args: &[Expr], first: usize) {
        for (i, arg) in args.iter().enumerate() {
            let own = match &self.program.funcs[func].body {
                FuncBody::Intrinsic(name) => {
                    takes_over(&intrinsics::normalized(name.as_str()), i + first)
                }
                _ => match self.params[func].get(i + first) {
                    // The list that a part comes from stays where it is.
                    Some(Param::Part) => {
                        let all = crate::lent::cut(self.program, arg);
                        self.all(all.unwrap_or_else(|| vec![arg]), false);
                        continue;
                    }
                    how => how == Some(&Param::Given),
                },
            };
            self.go(arg, own);
        }
    }

    /// `own`: whoever gets the value of `e` needs an owner of it.
    fn go(&mut self, e: &Expr, own: bool) {
        match &e.kind {
            ExprKind::Local(id) => {
                if own
                    && id.0 >= self.captures
                    && id.0 < self.captures + self.count
                    && self.uses.is_last(e)
                {
                    self.given.insert((id.0 - self.captures) as usize);
                }
            }
            ExprKind::Block(stmts, value) => {
                stmts.iter().for_each(|s| self.stmt(s));
                self.all(value.as_deref(), own);
            }
            ExprKind::If(c, a, b) => {
                self.go(c, false);
                self.go(a, own);
                self.all(b.as_deref(), own);
            }
            ExprKind::Match(value, arms) => {
                self.go(value, false);
                for Arm { guard, body, .. } in arms {
                    self.all(guard.as_ref(), false);
                    self.go(body, own);
                }
            }
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts) => self.all(parts, true),
            ExprKind::Map(entries) => entries.iter().for_each(|(k, v)| {
                self.go(k, false);
                self.go(v, true);
            }),
            ExprKind::Some(of) => self.go(of, own),
            ExprKind::Convert(how, of) => {
                self.go(of, own || *how == mosaic_ir::Conversion::TextView)
            }
            ExprKind::Try { value, .. } => self.go(value, own),
            ExprKind::CheckRefined(_, of) => self.go(of, true),
            ExprKind::Call(func, _, args) => self.call(*func, args, 0),
            ExprKind::CallMut(func, _, place, args) => {
                self.place(place);
                self.call(*func, args, 1);
            }
            ExprKind::Closure(_, captures) => self.all(captures, self.uses.outlives(e)),
            _ => {
                struct Parts<'x, 'a, 'c>(&'x mut Owners<'a, 'c>);
                impl Visitor for Parts<'_, '_, '_> {
                    fn expr(&mut self, e: &Expr) {
                        self.0.go(e, false);
                    }
                    fn stmt(&mut self, s: &Stmt) {
                        self.0.stmt(s);
                    }
                }
                read::walk_expr(&mut Parts(self), e);
            }
        }
    }

    fn place(&mut self, place: &mosaic_ir::Place) {
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                self.go(e, false);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(id, e) => self.go(e, !self.uses.local(*id).borrows),
            StmtKind::LetPattern(_, e, or_else) => {
                self.go(e, false);
                self.all(or_else.as_ref(), false);
            }
            StmtKind::Assign(place, e) => {
                self.place(place);
                self.go(e, true);
            }
            StmtKind::AssignOp(_, place, e) => {
                self.place(place);
                self.go(e, false);
            }
            StmtKind::Return(value) => self.all(value.as_ref(), true),
            StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => self.go(e, false),
            StmtKind::While(c, body) => {
                self.go(c, false);
                self.go(body, false);
            }
            StmtKind::For { iter, body, .. } => {
                match iter {
                    Iter::Value(of) => self.go(of, false),
                    Iter::Range { start, end, .. } => self.all([start, end], false),
                }
                self.go(body, false);
            }
            StmtKind::Break | StmtKind::Continue => {}
        }
    }
}
