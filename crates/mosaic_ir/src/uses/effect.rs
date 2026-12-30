//! What calls change.

use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
};

use mosaic_base::{BitSet, Idx, IndexVec};

use super::{
    Changes,
    keep::{self, Keep},
};
use crate::{
    CellKind, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, Local, LocalId, Place, PlaceRoot,
    Program, ServiceId, Stmt, StmtKind, Ty, TyId,
    effects::{self, Effects, components},
    intrinsics,
    visit::{Visitor, read},
};

/// What some code changes itself and through everything it calls.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Effect {
    /// Every cell of every instance, but no property or item.
    pub everything: bool,
    /// Other turns may run meanwhile.
    pub waits: bool,
    /// Cells of the instance that the code runs in, without those that follow from them.
    pub cells: BitSet,
    /// Services with an instance whose cells it changes.
    pub services: BTreeSet<ServiceId>,
    /// Captures and parameters that hold function values that it calls. What those do isn't in the rest.
    pub calls: BitSet,
}

impl Effect {
    fn everything() -> Self {
        Self {
            everything: true,
            ..Self::default()
        }
    }
    fn unknown() -> Self {
        Self {
            everything: true,
            waits: true,
            ..Self::default()
        }
    }
}

/// Facts about one component that turn what is changed into all that changes.
struct Cells {
    /// Cells that only change between turns: properties, items and the like.
    steady: BitSet,
    /// `computed` and `let` cells with everything they read, directly or not.
    follow: Vec<(usize, BitSet)>,
    /// Cells of services that it consumes.
    services: Vec<(usize, ServiceId)>,
    /// Values of contexts.
    contexts: BitSet,
    /// The service that it implements.
    implements: Option<ServiceId>,
    count: usize,
}

type MadeBy = HashMap<ServiceId, Vec<CompId>>;

/// See [`super::Calls`], which is made of this.
pub(super) struct Table<'p> {
    pub program: &'p Program,
    /// The components that implement each service.
    pub made_by: MadeBy,
    effects: Vec<Effect>,
    cells: Vec<Cells>,
    /// What functions do with what they get. Filled in after the effects.
    pub keeps: Vec<Vec<Keep>>,
    /// Types whose values can hold function values or views.
    pub holds: Vec<bool>,
    /// Types whose values are numbers and the like: copies have nothing in common.
    plain: Vec<bool>,
}

impl<'p> Table<'p> {
    pub fn of(program: &'p Program) -> Self {
        let known = effects::analyze(program);
        let comps = program.comps.indices();
        let mut made_by = MadeBy::new();
        for (id, comp) in program.comps.iter_enumerated() {
            if let Some(of) = &comp.implements {
                made_by.entry(of.service).or_default().push(id);
            }
        }
        let mut table = Self {
            program,
            made_by,
            effects: vec![Effect::default(); program.funcs.len()],
            cells: comps.map(|id| cells(program, &known, id)).collect(),
            keeps: Vec::new(),
            holds: Vec::new(),
            plain: (program.types.iter())
                .map(|(_, ty)| is_plain(program, ty))
                .collect(),
        };
        let edges: Vec<Vec<usize>> = program
            .funcs
            .indices()
            .map(|f| called(program, &table.made_by, f))
            .collect();
        for group in components(&edges, |to| *to) {
            let is_circle = group.len() > 1 || edges[group[0]].contains(&group[0]);
            loop {
                let mut has_changed = false;
                for i in &group {
                    let effect = table.func(FuncId(*i as u32));
                    if effect != table.effects[*i] {
                        table.effects[*i] = effect;
                        has_changed = true;
                    }
                }
                if !is_circle || !has_changed {
                    break;
                }
            }
        }
        table.holds = keep::holding(program);
        keep::all(&mut table, &edges);
        table
    }

    pub fn effect(&self, func: FuncId) -> &Effect {
        &self.effects[func.index()]
    }

    pub fn is_plain(&self, ty: TyId) -> bool {
        self.plain.get(ty.index()).copied().unwrap_or(false)
    }

    fn func(&self, id: FuncId) -> Effect {
        let func = &self.program.funcs[id];
        let functions = || {
            let is_func = |ty| matches!(self.program.types.get(ty), Ty::Func { .. });
            let given = func.locals.raw.iter().take(func.params as usize);
            let found = given.enumerate().filter(|(_, local)| is_func(local.ty));
            found.map(|(i, _)| i).collect()
        };
        match &func.body {
            FuncBody::Expr(body) => {
                let comp = func.owner.map(|(comp, _)| comp);
                let given = (func.captures + func.params) as usize;
                let mut look = Look::new(self, comp, &func.locals, given);
                look.expr(body);
                look.effect
            }
            // Its reference does the same, and a kernel is pure.
            FuncBody::Kernel(_) => Effect::default(),
            FuncBody::Intrinsic(name) => Effect {
                calls: functions(),
                ..intrinsic(name.as_str())
            },
            FuncBody::Extern(..) => Effect {
                calls: functions(),
                everything: !func.is_pure,
                ..Effect::default()
            },
            // Interface functions: whoever calls one looks at the implementations.
            FuncBody::None => Effect::default(),
        }
    }

    /// What an effect of code in an instance of this component comes to, with all that follows from it.
    pub fn seen(&self, effect: &Effect, comp: Option<CompId>) -> Changes {
        let mut out = Changes {
            everything: effect.everything || !effect.calls.is_empty() || effect.waits,
            waits: effect.waits,
            cells: effect.cells.clone(),
            locals: BitSet::new(),
            services: effect.services.clone(),
            steady: BitSet::new(),
        };
        let Some(comp) = comp else {
            return out;
        };
        let cells = &self.cells[comp.index()];
        // One of its own functions may have run in this instance.
        out.everything |= cells.implements.is_some_and(|s| out.services.contains(&s));
        if out.everything {
            let is_changing = |i: &usize| out.waits || !cells.steady.contains(*i);
            out.cells = (0..cells.count).filter(is_changing).collect();
            if !out.waits {
                out.steady.clone_from(&cells.steady);
            }
            return out;
        }
        if !out.services.is_empty() {
            let service = cells
                .services
                .iter()
                .filter(|(_, s)| out.services.contains(s));
            out.cells.extend(service.map(|(cell, _)| *cell));
            out.cells.union_with(&cells.contexts);
        }
        if !out.cells.is_empty() {
            for (cell, reads) in &cells.follow {
                if reads.intersects(&out.cells) {
                    out.cells.insert(*cell);
                }
            }
        }
        out
    }

    /// Adds what a function does to what the code that calls it does.
    fn add(&self, to: &mut Effect, func: FuncId, comp: Option<CompId>, is_other: bool) {
        let effect = self.effect(func);
        let decl = &self.program.funcs[func];
        to.everything |= effect.everything;
        // Calling an async function runs it up to its first wait. Whoever awaits it waits.
        to.waits |= effect.waits && !decl.is_async;
        to.services.extend(&effect.services);
        if effect.cells.is_empty() {
            return;
        }
        match decl.owner {
            Some((owner, _)) if is_other || Some(owner) != comp => {
                match self.cells[owner.index()].implements {
                    Some(service) if Some(owner) != comp => {
                        to.services.insert(service);
                    }
                    _ => to.everything = true,
                }
            }
            _ => {
                to.cells.union_with(&effect.cells);
            }
        }
    }
}

trait Extend {
    fn extend(&mut self, bits: impl Iterator<Item = usize>);
}

impl Extend for BitSet {
    fn extend(&mut self, bits: impl Iterator<Item = usize>) {
        for bit in bits {
            self.insert(bit);
        }
    }
}

fn cells(program: &Program, known: &Effects, id: CompId) -> Cells {
    let comp = &program.comps[id];
    let mut out = Cells {
        steady: BitSet::new(),
        follow: Vec::new(),
        services: Vec::new(),
        contexts: BitSet::new(),
        implements: comp.implements.as_ref().map(|i| i.service),
        count: comp.cells.len(),
    };
    for (cell, decl) in comp.cells.iter_enumerated() {
        let i = cell.index();
        match &decl.kind {
            CellKind::Prop
            | CellKind::Item
            | CellKind::Bound
            | CellKind::SlotParam
            | CellKind::SelfWidth
            | CellKind::SelfHeight
            | CellKind::SelfIs(_)
            | CellKind::Environment(_) => {
                out.steady.insert(i);
            }
            CellKind::Computed(_) | CellKind::Let(_) => {
                out.follow.push((i, known.cell(id, cell).reads.clone()));
            }
            // A default follows other properties, and they are steady.
            CellKind::LastValue(of) => out.follow.push((i, [of.index()].into_iter().collect())),
            CellKind::Service(service, _) => out.services.push((i, *service)),
            CellKind::Context(_) => {
                out.contexts.insert(i);
            }
            CellKind::State(_) | CellKind::Async { .. } => {}
        }
    }
    // What was good comes first: other cells can follow from it.
    let is_last = |i: usize| matches!(comp.cells.raw[i].kind, CellKind::LastValue(_));
    out.follow.sort_by_key(|(i, _)| !is_last(*i));
    out
}

fn is_plain(program: &Program, ty: &Ty) -> bool {
    match ty {
        Ty::Never
        | Ty::Void
        | Ty::Bool
        | Ty::Char
        | Ty::Color
        | Ty::Int(_)
        | Ty::Float32
        | Ty::Float
        | Ty::Dim(_) => true,
        Ty::Enum(id, _) => (program.enums[*id].cases.iter()).all(|case| case.payload.is_empty()),
        Ty::Refined(id) => {
            let base = crate::types_util::underlying(program, program.refined[*id].base);
            !matches!(program.types.get(base), Ty::Refined(_))
                && is_plain(program, program.types.get(base))
        }
        _ => false,
    }
}

/// What an intrinsic does besides calling the function values that it gets.
fn intrinsic(name: &str) -> Effect {
    // The platform tells what happened in later turns, and none of these has cells.
    const QUIET: &[&str] = &[
        "advise",
        "canvas.",
        "child.",
        "cli.",
        "clipboard.",
        "clock.",
        "files.",
        "focus.",
        "haptics.",
        "http.",
        "location.",
        "log.",
        "notifications.",
        "print",
        "random.",
        "share.",
        "speech.",
        "storage.",
        "system.",
        "testrandom.",
        "window.",
    ];
    if intrinsics::info(name).pure {
        return Effect::default();
    }
    let name = intrinsics::normalized(name);
    if matches!(&*name, "first_of" | "list.map_async" | "until_holds")
        || QUIET.iter().any(|start| name.starts_with(start))
    {
        return Effect::default();
    }
    if name == "claim" {
        // Other gestures are told that they lost.
        return Effect::everything();
    }
    Effect::unknown()
}

/// The functions whose effects are among those of a function.
fn called(program: &Program, made_by: &MadeBy, func: FuncId) -> Vec<usize> {
    struct Called<'p>(&'p Program, &'p MadeBy, Vec<usize>);
    impl Visitor for Called<'_> {
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            self.2.push(id.index());
        }
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::CallService(service, method, _) = &e.kind {
                let found = implementations(self.0, self.1, *service, *method);
                self.2.extend(found.map(Idx::index));
            }
            read::walk_expr(self, e);
        }
    }
    let FuncBody::Expr(body) = &program.funcs[func].body else {
        return Vec::new();
    };
    let mut called = Called(program, made_by, Vec::new());
    called.expr(body);
    called.2.sort_unstable();
    called.2.dedup();
    called.2
}

/// What can run when a function of a service is called.
pub(super) fn implementations<'p>(
    program: &'p Program,
    made_by: &'p MadeBy,
    service: ServiceId,
    method: u32,
) -> impl Iterator<Item = FuncId> + 'p {
    let method = method as usize;
    let interface = program.services[service].methods.get(method).copied();
    let itself = interface.filter(|f| !matches!(program.funcs[*f].body, FuncBody::None));
    let comps = made_by.get(&service).into_iter().flatten();
    let others = comps.filter_map(move |comp| {
        let implements = program.comps[*comp].implements.as_ref()?;
        implements.methods.get(method).copied()
    });
    itself.into_iter().chain(others)
}

/// Finds what evaluating something changes, in the order of its evaluation.
pub(super) struct Look<'a, 'p> {
    table: &'a Table<'p>,
    /// The instance that the code runs in.
    comp: Option<CompId>,
    locals: &'a IndexVec<LocalId, Local>,
    /// This many locals are captures and parameters.
    given: usize,
    /// What calling the function values does that have names which never change.
    names: Cow<'a, HashMap<LocalId, Effect>>,
    pub effect: Effect,
    /// Locals that are changed.
    pub changed: BitSet,
}

impl<'a, 'p> Look<'a, 'p> {
    pub fn new(
        table: &'a Table<'p>,
        comp: Option<CompId>,
        locals: &'a IndexVec<LocalId, Local>,
        given: usize,
    ) -> Self {
        Self {
            table,
            comp,
            locals,
            given,
            names: Cow::Owned(HashMap::new()),
            effect: Effect::default(),
            changed: BitSet::new(),
        }
    }

    /// Starts from the names of the code around.
    pub fn with_names(self, names: &'a HashMap<LocalId, Effect>) -> Self {
        Self {
            names: Cow::Borrowed(names),
            ..self
        }
    }

    pub fn into_names(self) -> HashMap<LocalId, Effect> {
        self.names.into_owned()
    }

    /// What this node does itself, without its parts.
    pub fn node(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) => {
                let is_other = args.len() > self.table.program.funcs[*func].params as usize;
                self.call(*func, is_other, 0, &args[usize::from(is_other)..]);
            }
            ExprKind::CallMut(func, _, place, args) => {
                self.call(*func, false, 1, args);
                self.root(place);
            }
            ExprKind::CallValue(callee, args) => {
                let effect = self.value(callee);
                self.merge(&effect);
                self.functions(args);
            }
            ExprKind::CallService(service, method, args) => {
                let mut is_known = false;
                let table = self.table;
                for func in implementations(table.program, &table.made_by, *service, *method) {
                    is_known = true;
                    self.table.add(&mut self.effect, func, self.comp, true);
                }
                self.effect.everything |= !is_known;
                self.functions(args);
            }
            ExprKind::Await(_) => self.effect.waits = true,
            ExprKind::Reload(cell) => {
                self.effect.cells.insert(cell.index());
            }
            // Whoever gets the event can call anything, and what a new service starts with can ask others.
            ExprKind::Emit(..) | ExprKind::MakeService(..) | ExprKind::CallTrait { .. } => {
                self.effect.everything = true;
            }
            ExprKind::Render(_) => self.merge(&Effect::unknown()),
            _ => {}
        }
    }

    fn root(&mut self, place: &Place) {
        match place.root {
            PlaceRoot::Local(id) => self.changed.insert(id.index()),
            PlaceRoot::Cell(id) => self.effect.cells.insert(id.index()),
        };
    }

    fn merge(&mut self, other: &Effect) {
        self.effect.everything |= other.everything;
        self.effect.waits |= other.waits;
        self.effect.cells.union_with(&other.cells);
        self.effect.services.extend(&other.services);
        self.effect.calls.union_with(&other.calls);
    }

    /// `first`: the parameter that gets the first of `args`.
    fn call(&mut self, func: FuncId, is_other: bool, first: usize, args: &[Expr]) {
        self.table.add(&mut self.effect, func, self.comp, is_other);
        for i in self.table.effect(func).calls.iter() {
            match i.checked_sub(first).and_then(|i| args.get(i)) {
                Some(arg) => {
                    let effect = self.value(arg);
                    self.merge(&effect);
                }
                None => self.effect.everything = true,
            }
        }
    }

    /// Function values that are given to something that may call them.
    fn functions(&mut self, args: &[Expr]) {
        for arg in args {
            if self.is_function(arg.ty) {
                let effect = self.value(arg);
                self.merge(&effect);
            }
        }
    }

    fn is_function(&self, ty: TyId) -> bool {
        matches!(self.table.program.types.get(ty), Ty::Func { .. })
    }

    /// What calling a function value does.
    fn value(&self, e: &Expr) -> Effect {
        match &e.kind {
            ExprKind::Closure(func, captures) => {
                let mut effect = Effect::default();
                self.table.add(&mut effect, *func, self.comp, false);
                for i in self.table.effect(*func).calls.iter() {
                    match captures.get(i) {
                        Some(capture) => {
                            let inner = self.value(capture);
                            effect.everything |= inner.everything;
                            effect.waits |= inner.waits;
                            effect.cells.union_with(&inner.cells);
                            effect.services.extend(&inner.services);
                            effect.calls.union_with(&inner.calls);
                        }
                        // A function value that it gets from whoever calls it.
                        None => effect.everything = true,
                    }
                }
                effect
            }
            ExprKind::Local(id) if id.index() < self.given && !self.locals[*id].mutable => Effect {
                calls: [id.index()].into_iter().collect(),
                ..Effect::default()
            },
            // Only parameters can be function values of a type that promises no effects, and still have some: a lambda that was
            // written where a pure function is called.
            ExprKind::Local(id) => (self.names.get(id).cloned()).unwrap_or_else(Effect::everything),
            _ if effects::acts(self.table.program, e.ty) => Effect::everything(),
            ExprKind::Cell(_)
            | ExprKind::Global(_)
            | ExprKind::Field(..)
            | ExprKind::Call(..)
            | ExprKind::CallValue(..)
            | ExprKind::ServiceCell(..)
            | ExprKind::ViewBlock(_) => Effect::default(),
            _ => Effect::everything(),
        }
    }
}

impl Visitor for Look<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        read::walk_expr(self, e);
        self.node(e);
    }

    fn stmt(&mut self, s: &Stmt) {
        read::walk_stmt(self, s);
        match &s.kind {
            StmtKind::Let(id, e) if self.is_function(e.ty) && !self.locals[*id].mutable => {
                if !self.names.contains_key(id) {
                    let effect = self.value(e);
                    self.names.to_mut().insert(*id, effect);
                }
            }
            StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) => self.root(place),
            _ => {}
        }
    }

    // What the views of a new instance do happens later, and is pure.
    fn comp_use(&mut self, _: &CompUse) {}
}
