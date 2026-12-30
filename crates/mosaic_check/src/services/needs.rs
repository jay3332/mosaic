//! What views need: the services and contexts that they use and that nothing around them provides.
//!
//! A view is a value. A `let`, a list, a function or a property can have it on its way to the place that shows it, and what
//! is provided counts there. So everything that can have views in it is looked at by itself, once: what it needs wherever it
//! is shown, and what it shows of what comes from outside, with what it provides around that.

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Component, ContextId, Expr, ExprKind,
    FuncBody, FuncId, GlobalId, Iter, LocalId, Pattern, PatternVar, Place, PlaceRoot, Program,
    Stmt, StmtKind, TraitId, Ty, TyId, View,
};

use super::{Missing, Need, Start};
use crate::checker::each_part;
use crate::comps::rules::walk::blocks_of;
use crate::hash::{Map, Set};

/// What the views in a value need.
#[derive(Clone, Default)]
struct Held {
    /// The first use of each service and context.
    needs: Vec<Missing>,
    /// What comes from outside, with what is provided around it wherever it is shown.
    given: Vec<(Given, Vec<Need>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    /// A property, or a parameter of a block.
    Cell(CompId, CellId),
    /// A parameter of a function. The copies that a function value has of variables come first.
    Local(FuncId, u32),
    /// A parameter of the function value that this is.
    Param(u32),
    /// What a function of a trait gives for a type parameter.
    Trait(TraitId, u32, u32),
    /// What comes from a context or a service. It isn't followed.
    Elsewhere,
}

impl Held {
    fn given(of: Given) -> Self {
        Self {
            needs: Vec::new(),
            given: vec![(of, Vec::new())],
        }
    }

    /// Adds something that is shown as well.
    fn and(&mut self, other: Self) {
        for need in other.needs {
            if self.needs.iter().all(|known| known.what != need.what) {
                self.needs.push(need);
            }
        }
        for (of, around) in other.given {
            match self.given.iter_mut().find(|(known, _)| *known == of) {
                Some((_, known)) => known.retain(|what| around.contains(what)),
                None => self.given.push((of, around)),
            }
        }
    }

    /// The same where this is provided too.
    fn inside(mut self, provided: &[Need]) -> Self {
        self.needs.retain(|need| !provided.contains(&need.what));
        for (_, around) in &mut self.given {
            around.extend(provided);
            around.sort_unstable();
            around.dedup();
        }
        self
    }

    /// The same with values for what comes from outside. `None` leaves it as it is.
    fn with(self, mut value: impl FnMut(Given) -> Option<Self>) -> Self {
        let mut all = Self {
            needs: self.needs,
            given: Vec::new(),
        };
        for (of, around) in self.given {
            all.and(value(of).unwrap_or_else(|| Self::given(of)).inside(&around));
        }
        all
    }

    /// Two looks at the same thing that differ have different sizes: the second one finds more uses, and more places.
    fn size(&self) -> (usize, usize, usize) {
        let around = self.given.iter().map(|(_, around)| around.len()).sum();
        (self.needs.len(), self.given.len(), around)
    }
}

/// Something that is looked at once for all places that use it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    Comp(CompId),
    Cell(CompId, CellId),
    Func(FuncId),
    Global(GlobalId),
    Local(*const Expr, LocalId),
    Value(*const Expr),
}

struct Known {
    held: Held,
    round: u32,
    /// It is being looked at.
    is_open: bool,
}

/// Where code stands.
#[derive(Clone, Copy, Default)]
struct At<'c> {
    /// The component whose cells it can use.
    comp: Option<CompId>,
    func: Option<FuncId>,
    /// The code whose locals it uses, if they aren't those of `func`.
    code: Option<&'c Expr>,
}

/// Finds what is missing for components, wherever they are shown.
pub(crate) struct Needs<'p> {
    program: &'p Program,
    /// The contexts without a value of their own.
    required: Vec<ContextId>,
    known: Map<Of, Known>,
    /// Whether values of a type can have views in them.
    holds: Map<TyId, bool>,
    // Something can lead to itself. It counts as far as it is known then, and there is another round until nothing new comes.
    round: u32,
    first_round: u32,
    is_circle: bool,
    is_new: bool,
}

impl<'p> Needs<'p> {
    /// `required` are the contexts without a value of their own.
    pub fn new(program: &'p Program, required: Vec<ContextId>) -> Self {
        Self {
            program,
            required,
            known: Map::default(),
            holds: Map::default(),
            round: 0,
            first_round: 0,
            is_circle: false,
            is_new: false,
        }
    }

    /// What is missing where a component is shown or an implementation is made, and who needs each of it.
    pub fn missing(&mut self, start: &'p Start) -> Vec<Missing> {
        self.first_round = self.round + 1;
        let held = loop {
            self.round += 1;
            (self.is_circle, self.is_new) = (false, false);
            let held = self.instance(start.comp, &[], &mut |this, cell| {
                let (func, props) = start.props.as_ref()?;
                let (_, value) = props.iter().find(|(of, _)| *of == cell)?;
                let at = At {
                    func: Some(*func),
                    ..At::default()
                };
                Some(this.value(value, at))
            });
            if !(self.is_circle && self.is_new) {
                break held;
            }
        };
        let mut needs = held.needs;
        let mut missing = Vec::new();
        let mut next = 0;
        while let Some(need) = needs.get(next).copied() {
            next += 1;
            let is_own = start.own.map(Need::Service) == Some(need.what);
            let is_hidden = need.user == start.comp && is_own;
            if start.provided.contains(&need.what) && !is_hidden {
                continue;
            }
            let default = match need.what {
                Need::Service(service) => self.program.services[service].default,
                Need::Context(_) => None,
            };
            let Some(user) = default else {
                missing.push(need);
                continue;
            };
            // It sees only what the whole program provides.
            for need in self.own_needs(user) {
                if needs.iter().all(|known| known.what != need.what) {
                    needs.push(need);
                }
            }
        }
        missing
    }

    fn known(&mut self, of: Of, look: impl FnOnce(&mut Self) -> Held) -> Held {
        let round = self.round;
        let known = self.known.entry(of).or_insert_with(|| Known {
            held: Held::default(),
            round: 0,
            is_open: false,
        });
        if known.round == round || (1..self.first_round).contains(&known.round) {
            self.is_circle |= known.is_open;
            return known.held.clone();
        }
        (known.round, known.is_open) = (round, true);
        let before = known.held.size();
        let held = look(self);
        self.is_new |= held.size() != before;
        let known = Known {
            held: held.clone(),
            round,
            is_open: false,
        };
        self.known.insert(of, known);
        held
    }

    /// What the code of a component or an implementation uses.
    fn own_needs(&self, user: CompId) -> Vec<Missing> {
        let comp = &self.program.comps[user];
        let services = comp.consumes.iter().copied().map(Need::Service);
        let contexts = comp.cells.iter().filter_map(|cell| match cell.kind {
            CellKind::Context(id) if self.required.contains(&id) => Some(Need::Context(id)),
            _ => None,
        });
        let needs = services.chain(contexts);
        needs.map(|what| Missing { what, user }).collect()
    }

    // Views

    fn comp(&mut self, id: CompId) -> Held {
        self.known(Of::Comp(id), |this| {
            let comp = &this.program.comps[id];
            let mut held = Held {
                needs: this.own_needs(id),
                given: Vec::new(),
            };
            if !comp.blocks.is_empty() {
                held.and(this.block(id, BlockId(0)));
            }
            held
        })
    }

    /// An instance of a component with its type arguments and the values of its properties.
    fn instance(
        &mut self,
        id: CompId,
        types: &[TyId],
        given: &mut dyn FnMut(&mut Self, CellId) -> Option<Held>,
    ) -> Held {
        self.comp(id).with(|of| match of {
            Given::Cell(comp, cell) if comp == id => Some(given(self, cell).unwrap_or_else(|| {
                // A default can show other properties.
                self.default(id, cell).with(|of| match of {
                    Given::Cell(_, other) => given(self, other),
                    _ => None,
                })
            })),
            Given::Trait(of, method, param) => Some(self.of_trait(of, method, types, param)),
            _ => None,
        })
    }

    fn default(&mut self, id: CompId, cell: CellId) -> Held {
        let prop = (self.program.comps[id].props.iter()).find(|prop| prop.cell == cell);
        let default = prop.and_then(|prop| prop.default.as_ref());
        default.map_or_else(Held::default, |code| self.code(code, At::member(id)))
    }

    fn usage(&mut self, usage: &CompUse, at: At<'_>) -> Held {
        let mut held = self.instance(usage.comp, &usage.type_args, &mut |this, cell| {
            let (_, code) = usage.props.iter().find(|(of, _)| *of == cell)?;
            Some(this.code(code, at))
        });
        for gesture in &usage.outer_gestures {
            held.and(self.usage(gesture, at));
        }
        held
    }

    fn block(&mut self, comp: CompId, block: BlockId) -> Held {
        let mut held = Held::default();
        for view in &self.program.comps[comp].blocks[block].views {
            held.and(self.view(comp, view));
        }
        held
    }

    fn view(&mut self, comp: CompId, view: &View) -> Held {
        let at = At::member(comp);
        let mut held = Held::default();
        match view {
            View::Node(node) => {
                for child in &node.children {
                    held.and(self.view(comp, child));
                }
                for usage in node.comp.as_deref().into_iter().chain(&node.gestures) {
                    held.and(self.usage(usage, at));
                }
            }
            View::Comp(usage) => held = self.usage(usage, at),
            View::Slot { value, .. } => held = self.code(value, at),
            View::ProvideService {
                service,
                value,
                body,
            } => {
                // An implementation that uses its own service gets the one around it.
                held = self.comp(value.comp);
                held.and(self.block(comp, *body).inside(&[Need::Service(*service)]));
            }
            View::ProvideContext { context, body, .. } if self.required.contains(context) => {
                held = self.block(comp, *body).inside(&[Need::Context(*context)]);
            }
            _ => blocks_of(view, &mut |block, _| held.and(self.block(comp, block))),
        }
        held
    }

    // Values

    fn code(&mut self, code: &Code, at: At<'_>) -> Held {
        // Without locals of its own, it can use those of the function around it.
        let own = (!code.locals.is_empty()).then_some(&code.expr);
        let code_of = own.or(at.code);
        self.value(
            &code.expr,
            At {
                code: code_of,
                ..at
            },
        )
    }

    fn all(&mut self, values: &[Expr], at: At<'_>) -> Held {
        let mut held = Held::default();
        values.iter().for_each(|e| held.and(self.value(e, at)));
        held
    }

    fn value(&mut self, e: &Expr, at: At<'_>) -> Held {
        if !self.holds(e.ty) {
            return Held::default();
        }
        self.known(Of::Value(e), |this| this.parts(e, at))
    }

    fn parts(&mut self, e: &Expr, at: At<'_>) -> Held {
        let program = self.program;
        match &e.kind {
            ExprKind::Local(local) => self.local(*local, at),
            ExprKind::Cell(cell) => at
                .comp
                .map_or_else(Held::default, |comp| self.cell(comp, *cell)),
            ExprKind::Global(id) => self.known(Of::Global(*id), |this| {
                let value = &program.globals[*id].value;
                this.code(value, At::default())
            }),
            ExprKind::ViewBlock(block) => {
                let Some(comp) = at.comp else {
                    return Held::default();
                };
                let params = &program.comps[comp].blocks[*block].params;
                self.block(comp, *block).with(|of| match of {
                    Given::Cell(of, cell) if of == comp => {
                        let i = params.iter().position(|param| *param == cell)?;
                        Some(Held::given(Given::Param(i as u32)))
                    }
                    _ => None,
                })
            }
            ExprKind::MakeView(usage) => self.usage(usage, at),
            ExprKind::Closure(func, copies) | ExprKind::Background(func, copies) => {
                self.func(*func).with(|of| match of {
                    Given::Local(of, i) if of == *func => Some(match copies.get(i as usize) {
                        Some(copy) => self.value(copy, at),
                        None => Held::given(Given::Param(i - copies.len() as u32)),
                    }),
                    _ => None,
                })
            }
            ExprKind::Call(func, types, values) => self.call(*func, types, values, at),
            ExprKind::CallValue(callee, values) => {
                let mut is_known = true;
                let mut held = self.value(callee, at).with(|of| match of {
                    Given::Param(i) => values.get(i as usize).map(|value| self.value(value, at)),
                    _ => {
                        is_known = false;
                        None
                    }
                });
                // A function from outside can show whatever it is given.
                if !is_known {
                    held.and(self.all(values, at));
                }
                held
            }
            ExprKind::CallTrait {
                of,
                method,
                self_ty,
                values,
                ..
            } => match program.types.get(*self_ty) {
                Ty::Param(i, _) => {
                    let mut held = Held::given(Given::Trait(*of, *method, *i));
                    held.and(self.all(values, at));
                    held
                }
                _ => {
                    let mut held = Held::default();
                    for func in implementations(program, *of, *method, *self_ty) {
                        held.and(self.call(func, &[], values, at));
                    }
                    held
                }
            },
            ExprKind::CallService(_, _, values) => {
                let mut held = Held::given(Given::Elsewhere);
                held.and(self.all(values, at));
                held
            }
            ExprKind::ServiceCell(..) => Held::given(Given::Elsewhere),
            // It gives something that was in there, as `list.pop` does.
            ExprKind::CallMut(_, _, place, values) => {
                let mut held = match (place.root, at.comp) {
                    (PlaceRoot::Local(local), _) => self.local(local, at),
                    (PlaceRoot::Cell(cell), Some(comp)) => self.cell(comp, cell),
                    (PlaceRoot::Cell(_), None) => Held::default(),
                };
                held.and(self.all(values, at));
                held
            }
            // Only the result goes on, and not what was read to choose it.
            ExprKind::If(_, then, or_else) => {
                let mut held = self.value(then, at);
                if let Some(or_else) = or_else {
                    held.and(self.value(or_else, at));
                }
                held
            }
            ExprKind::Match(_, arms) => {
                let mut held = Held::default();
                for arm in arms {
                    held.and(self.value(&arm.body, at));
                }
                held
            }
            ExprKind::Block(_, value) => value
                .as_ref()
                .map_or_else(Held::default, |value| self.value(value, at)),
            // Everything in it counts, such as all items of a list and all fields of a struct.
            _ => {
                let mut held = Held::default();
                each_inside(e, &mut |part| held.and(self.value(part, at)));
                held
            }
        }
    }

    /// What a function gives, with what it has from outside.
    fn func(&mut self, id: FuncId) -> Held {
        let func = &self.program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            return Held::default();
        };
        let at = At {
            comp: func.owner.map(|(comp, _)| comp),
            func: Some(id),
            code: None,
        };
        self.known(Of::Func(id), |this| {
            let mut held = this.value(body, at);
            returned(body, &mut |e| held.and(this.value(e, at)));
            held
        })
    }

    fn call(&mut self, id: FuncId, types: &[TyId], values: &[Expr], at: At<'_>) -> Held {
        let program = self.program;
        match &program.funcs[id].body {
            FuncBody::Expr(_) => self.func(id).with(|of| match of {
                Given::Local(of, i) if of == id => {
                    values.get(i as usize).map(|value| self.value(value, at))
                }
                Given::Trait(of, method, param) => Some(self.of_trait(of, method, types, param)),
                _ => None,
            }),
            FuncBody::Intrinsic(name) if *name == "router.view" => {
                let mut held = Held::default();
                for route in program.app.iter().flat_map(|app| &app.routes) {
                    held.and(self.instance(route.comp, &[], &mut |_, _| None));
                }
                held
            }
            // Functions of the runtime can give whatever they get, as `list.map` does.
            _ => self.all(values, at),
        }
    }

    /// What a function of a trait gives for one of the type arguments.
    fn of_trait(&mut self, of: TraitId, method: u32, types: &[TyId], param: u32) -> Held {
        let program = self.program;
        let Some(ty) = types.get(param as usize) else {
            return Held::default();
        };
        if let Ty::Param(i, _) = program.types.get(*ty) {
            return Held::given(Given::Trait(of, method, *i));
        }
        let mut held = Held::default();
        for func in implementations(program, of, method, *ty) {
            held.and(self.func(func));
        }
        held
    }

    /// What is in a variable.
    fn local(&mut self, local: LocalId, at: At<'_>) -> Held {
        let code = match (at.code, at.func) {
            (Some(code), _) => code,
            (None, Some(id)) => {
                let func = &self.program.funcs[id];
                if local.0 < func.captures + func.params {
                    return Held::given(Given::Local(id, local.0));
                }
                let FuncBody::Expr(body) = &func.body else {
                    return Held::default();
                };
                body
            }
            (None, None) => return Held::default(),
        };
        self.known(Of::Local(code, local), |this| {
            let mut held = Held::default();
            each_value_of(PatternVar::Local(local), code, &mut |e| {
                held.and(this.value(e, at));
            });
            held
        })
    }

    /// What is in a cell.
    fn cell(&mut self, id: CompId, cell: CellId) -> Held {
        let program = self.program;
        let comp = &program.comps[id];
        let at = At::member(id);
        self.known(Of::Cell(id, cell), |this| match &comp.cells[cell].kind {
            CellKind::Prop | CellKind::SlotParam => Held::given(Given::Cell(id, cell)),
            CellKind::Computed(code) | CellKind::Let(code) | CellKind::Async { call: code, .. } => {
                this.code(code, at)
            }
            CellKind::LastValue(of) => this.cell(id, *of),
            CellKind::State(code) => {
                let mut held = this.code(code, at);
                for (func, of) in program.funcs.iter_enumerated() {
                    if let FuncBody::Expr(body) = &of.body
                        && of.owner.is_some_and(|(comp, _)| comp == id)
                    {
                        let at = At {
                            func: Some(func),
                            ..at
                        };
                        each_value_of(PatternVar::Cell(cell), body, &mut |e| {
                            held.and(this.value(e, at));
                        });
                    }
                }
                held
            }
            CellKind::Item | CellKind::Bound => {
                let mut held = Held::default();
                each_named_in_view(comp, cell, &mut |e, code| {
                    let own = (!code.locals.is_empty()).then_some(&code.expr);
                    held.and(this.value(e, At { code: own, ..at }));
                });
                held
            }
            // A context or a service. The others hold no views.
            _ => Held::given(Given::Elsewhere),
        })
    }

    fn holds(&mut self, ty: TyId) -> bool {
        let program = self.program;
        *(self.holds.entry(ty)).or_insert_with(|| holds(program, ty, false, &mut Set::default()))
    }
}

impl At<'_> {
    /// In a component, but not in one of its functions.
    fn member(comp: CompId) -> Self {
        Self {
            comp: Some(comp),
            ..Self::default()
        }
    }
}

/// Whether values of a type can have a view in them, or a function that gives one. `is_inside` says that the type stands in
/// the declaration of another one, whose type arguments are looked at by themselves.
fn holds(program: &Program, ty: TyId, is_inside: bool, seen: &mut Set<(TyId, bool)>) -> bool {
    if !seen.insert((ty, is_inside)) {
        return false;
    }
    let of = program.types.get(ty);
    let mut inside = |ty: TyId| holds(program, ty, true, seen);
    let has_view = match of {
        Ty::View | Ty::ScenePart => true,
        Ty::Param(..) | Ty::SelfTy => !is_inside,
        Ty::Struct(id, _) => (program.structs[*id].fields.iter()).any(|field| inside(field.ty)),
        Ty::Enum(id, _) => {
            let mut parts = (program.enums[*id].cases.iter()).flat_map(|case| &case.payload);
            parts.any(|(_, ty)| inside(*ty))
        }
        Ty::Func { ret, .. } => return holds(program, *ret, is_inside, seen),
        _ => false,
    };
    let mut parts = Vec::new();
    each_part(of, &mut |part| parts.push(part));
    has_view || (parts.into_iter()).any(|part| holds(program, part, is_inside, seen))
}

/// The functions with which a type implements one of a trait. If no implementation is for exactly this type, they are those
/// for the same kind of type, whatever its type arguments are.
fn implementations(
    program: &Program,
    of: TraitId,
    method: u32,
    ty: TyId,
) -> impl Iterator<Item = FuncId> + '_ {
    let all = move || program.impls.iter().filter(move |i| i.of == of);
    let is_exact = all().any(|i| i.ty == ty);
    let is_alike = move |other: TyId| match (program.types.get(ty), program.types.get(other)) {
        (Ty::Struct(a, _), Ty::Struct(b, _)) => a == b,
        (Ty::Enum(a, _), Ty::Enum(b, _)) => a == b,
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
    };
    let of_type = all().filter(move |i| if is_exact { i.ty == ty } else { is_alike(i.ty) });
    of_type.filter_map(move |i| i.methods.get(method as usize).copied())
}

// Looking for something in code

/// Calls `f` for the expressions that an expression consists of.
fn each_inside(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    struct Inside<'f>(&'f mut dyn FnMut(&Expr));
    impl Visitor for Inside<'_> {
        fn expr(&mut self, e: &Expr) {
            (self.0)(e);
        }
    }
    read::walk_expr(&mut Inside(f), e);
}

/// Calls `f` for what a function gives with `return`.
fn returned(body: &Expr, f: &mut dyn FnMut(&Expr)) {
    struct Returned<'f>(&'f mut dyn FnMut(&Expr));
    impl Visitor for Returned<'_> {
        fn stmt(&mut self, stmt: &Stmt) {
            if let StmtKind::Return(Some(value)) = &stmt.kind {
                (self.0)(value);
            }
            read::walk_stmt(self, stmt);
        }
    }
    Returned(f).expr(body);
}

/// Calls `f` for what a variable or a state gets in some code: its values, those that have it in them, and what a function
/// puts there, as `list.push` does.
fn each_value_of(var: PatternVar, code: &Expr, f: &mut dyn FnMut(&Expr)) {
    struct Values<'f>(PatternVar, &'f mut dyn FnMut(&Expr));
    impl Values<'_> {
        fn is_in(&self, place: &Place) -> bool {
            self.0
                == match place.root {
                    PlaceRoot::Local(local) => PatternVar::Local(local),
                    PlaceRoot::Cell(cell) => PatternVar::Cell(cell),
                }
        }
    }
    impl Visitor for Values<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Is(value, pattern) if names(pattern, self.0) => (self.1)(value),
                ExprKind::Match(value, arms) if arms.iter().any(|a| names(&a.pattern, self.0)) => {
                    (self.1)(value);
                }
                ExprKind::CallMut(_, _, place, values) if self.is_in(place) => {
                    values.iter().for_each(&mut *self.1);
                }
                _ => {}
            }
            read::walk_expr(self, e);
        }
        fn stmt(&mut self, stmt: &Stmt) {
            match &stmt.kind {
                StmtKind::Let(local, e) if self.0 == PatternVar::Local(*local) => (self.1)(e),
                StmtKind::LetPattern(pattern, e, _)
                | StmtKind::For {
                    pattern,
                    iter: Iter::Value(e),
                    ..
                } if names(pattern, self.0) => (self.1)(e),
                StmtKind::Assign(place, e) | StmtKind::AssignOp(_, place, e)
                    if self.is_in(place) =>
                {
                    (self.1)(e);
                }
                _ => {}
            }
            read::walk_stmt(self, stmt);
        }
    }
    Values(var, f).expr(code);
}

/// Calls `f` for what a `for`, `match` or `if let` among the views gives a name, with the code that it stands in.
fn each_named_in_view(comp: &Component, cell: CellId, f: &mut dyn FnMut(&Expr, &Code)) {
    let var = PatternVar::Cell(cell);
    let around = (comp.cells[cell].block).and_then(|block| comp.blocks[block].parent);
    let mut open: Vec<&View> = Vec::new();
    open.extend(
        around
            .into_iter()
            .flat_map(|block| &comp.blocks[block].views),
    );
    while let Some(view) = open.pop() {
        match view {
            View::Node(node) => open.extend(&node.children),
            View::For { iter, pattern, .. } if names(pattern, var) => f(&iter.expr, iter),
            View::Match { value, arms, .. } if arms.iter().any(|a| names(&a.pattern, var)) => {
                f(&value.expr, value);
            }
            View::If { cond, .. } => each_value_of(var, &cond.expr, &mut |e| f(e, cond)),
            _ => {}
        }
    }
}

/// Whether a pattern gives something this name.
fn names(pattern: &Pattern, var: PatternVar) -> bool {
    struct Names(PatternVar, bool);
    impl Visitor for Names {
        fn local(&mut self, id: &LocalId) {
            self.1 |= self.0 == PatternVar::Local(*id);
        }
        fn cell(&mut self, id: &CellId) {
            self.1 |= self.0 == PatternVar::Cell(*id);
        }
    }
    let mut names = Names(var, false);
    names.pattern(pattern);
    names.1
}
