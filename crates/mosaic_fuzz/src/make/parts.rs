//! Components, services and contexts: their members, and the functions that change them.

use super::expr::boxed;
use super::{Gen, Local};
use crate::ast::*;
use crate::program::{LOAD, RESULT, SELF};
use crate::ui::*;
use crate::value::Value;

/// The component or service that is being written.
#[derive(Clone, Debug, Default)]
pub(crate) struct Around {
    /// Values that code can read besides those with names: contexts, cells of services, results of
    /// tasks.
    pub given: Vec<Expr>,
    /// Functions of its own, with effects.
    pub funcs: Vec<usize>,
    /// Functions of its own and of services, that wait.
    pub asyncs: Vec<(Option<usize>, usize)>,
    /// Functions of services with effects.
    pub services: Vec<(usize, usize)>,
    pub events: Vec<Event>,
    /// `async computed` values.
    pub loads: Vec<(Id, Type)>,
    /// Slots.
    pub slots: Vec<Id>,
    /// Whether it consumes the clock.
    pub has_clock: bool,
    /// Whether the code may wait.
    pub is_async: bool,
    /// Whether `spawn` can start a task here: not in functions that aren't `async`.
    pub may_spawn: bool,
    /// Whether a call of an async function by itself can: not in code that waits.
    pub may_start: bool,
    /// Whether the code belongs to a component, and not to a service.
    pub is_component: bool,
    /// How many scopes there are directly in the `mount` that is being written. A `defer` there runs when the component is
    /// removed, and nobody hears its events.
    pub mount: Option<usize>,
}

impl Gen {
    pub(super) fn is_state_type(ty: &Type) -> bool {
        !ty.any(&|t| {
            matches!(
                t,
                Type::Func(..) | Type::View | Type::Param(_) | Type::Of(..)
            )
        })
    }

    /// A type for a property, state or event, often one that views like.
    fn cell_type(&mut self) -> Type {
        match self.rng.below(10) {
            0..3 => INT,
            3 => Type::Str,
            4 => Type::Bool,
            5 => {
                let ty = self.random_type(0);
                ty.list()
            }
            _ => self.random_type(2),
        }
    }

    fn member(&mut self, id: Id, ty: Type, is_var: bool) {
        self.scopes[0].push(Local {
            id,
            ty,
            is_var,
            is_member: true,
        });
    }

    /// A value for a type that has something in it to look at.
    fn first_value(&mut self, ty: &Type) -> Expr {
        self.expr(ty, 1)
    }

    // Statements of components.

    /// Something that only code of components and services does.
    pub(crate) fn part_stmt(&mut self, d: u32) -> Vec<Stmt> {
        let Some(around) = self.around.clone() else {
            return Vec::new();
        };
        let n = |b: bool, w: u32| u32::from(b) * w;
        let inner = d.saturating_sub(1).min(2);
        let is_async = around.is_async && self.lambdas == 0;
        let may_spawn = around.may_spawn && self.lambdas == 0;
        let may_start = around.may_start;
        let way = self.rng.weighted([
            1,
            n(!around.events.is_empty() && around.is_component, 6),
            n(!around.funcs.is_empty(), 5),
            n(!around.services.is_empty(), 6),
            n(is_async && around.has_clock, 8),
            n(is_async && !around.asyncs.is_empty(), 6),
            n(!around.asyncs.is_empty() && (may_spawn || may_start), 5),
            n(!around.loads.is_empty(), 4),
            n(is_async && self.has.works, 8),
        ]);
        match way {
            1 => {
                vec![self.emit(&around.events, inner)]
            }
            2 => {
                let func = *self.rng.pick(&around.funcs);
                let call = self.part_call(None, func, inner);
                self.used(call)
            }
            3 => {
                let (part, func) = *self.rng.pick(&around.services);
                let call = self.part_call(Some(part), func, inner);
                self.used(call)
            }
            4 => vec![self.sleep()],
            5 => {
                if self.chance(25) && around.asyncs.len() > 1 {
                    let calls: Vec<Expr> = (0..2)
                        .map(|_| {
                            let (part, func) = *self.rng.pick(&around.asyncs);
                            self.part_call(part, func, inner)
                        })
                        .filter(|c| c.ty != Type::Void)
                        .collect();
                    if calls.len() == 2 {
                        let types: Vec<Type> = calls.iter().map(|c| c.ty.clone()).collect();
                        let ids: Vec<Id> = types.iter().map(|_| self.name()).collect();
                        for (id, ty) in ids.iter().zip(&types) {
                            self.bind(*id, ty.clone(), false);
                        }
                        let ty = Type::Tuple(types);
                        let both = Expr::new(Kind::Tuple(calls), ty.clone());
                        let value = Expr::new(Kind::Await(boxed(both)), ty);
                        let pat = Pat::Tuple(ids.into_iter().map(Pat::Name).collect());
                        return vec![Stmt::Let {
                            mutable: false,
                            pat,
                            ty: None,
                            value,
                            other: None,
                        }];
                    }
                    return Vec::new();
                }
                let (part, func) = *self.rng.pick(&around.asyncs);
                let call = self.part_call(part, func, inner);
                let ty = call.ty.clone();
                self.used(Expr::new(Kind::Await(boxed(call)), ty))
            }
            6 => {
                let (part, func) = *self.rng.pick(&around.asyncs);
                let call = self.part_call(part, func, inner);
                let ty = call.ty.clone();
                if may_start && (!may_spawn || self.chance(30)) {
                    return vec![Stmt::Expr(Expr::new(Kind::Spawn(boxed(call)), Type::Void))];
                }
                let spawn = Expr::new(Kind::Spawn(boxed(call)), Type::Text("Task".into()));
                if self.chance(40) {
                    return vec![Stmt::Expr(spawn)];
                }
                let id = self.name();
                let mut all = vec![Stmt::Let {
                    mutable: false,
                    pat: Pat::Name(id),
                    ty: None,
                    value: spawn,
                    other: None,
                }];
                if is_async && self.chance(50) {
                    all.extend(self.stmt(inner));
                    let task = Expr::var(id, Type::Text("Task".into()));
                    all.extend(self.used(Expr::new(Kind::Await(boxed(task)), ty)));
                }
                all
            }
            7 => {
                let (id, ty) = self.rng.pick(&around.loads).clone();
                let load = Expr::new(Kind::Member(id), ty);
                vec![Stmt::Expr(self.lib(load, "reload", Vec::new(), Type::Void))]
            }
            8 => self.work(d).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    fn emit(&mut self, events: &[Event], d: u32) -> Stmt {
        let event = self.rng.pick(events).clone();
        let args = (event.params.iter())
            .map(|(_, ty)| self.expr(ty, d))
            .collect();
        Stmt::Expr(Expr::new(Kind::Emit(event.name, args), Type::Void))
    }

    /// The contexts that the component consumes, of types that fit.
    fn consumed(&self, fits: impl Fn(&Self, &Type) -> bool) -> Vec<Expr> {
        let given = self.around.iter().flat_map(|a| &a.given);
        given
            .filter(|e| matches!(e.kind, Kind::Consumed(_)) && fits(self, &e.ty))
            .cloned()
            .collect()
    }

    /// Tells the owner something, and prints a context behind it. What the owner provides may have changed by that, but the context has
    /// its value until the views are updated.
    fn read_too_early(&mut self) -> Vec<Stmt> {
        let events = (self.around.as_ref()).map_or_else(Vec::new, |a| a.events.clone());
        let contexts = self.consumed(|g, ty| g.is_describable(ty) || g.is_codable(ty));
        if events.is_empty() || contexts.is_empty() || !self.chance(40) {
            return Vec::new();
        }
        let event = self.emit(&events, 1);
        let context = self.rng.pick(&contexts).clone();
        vec![event, Stmt::Print(self.shown(context))]
    }

    fn sleep(&mut self) -> Stmt {
        let time = *self.rng.pick(&[0.0, 1.0, 10.0, 10.0, 20.0, 50.0, 100.0]);
        let time = Expr::lit(Value::Dim(Dim::Time, time), Type::Dim(Dim::Time));
        let sleep = Expr::new(Kind::Sleep(boxed(time)), Type::Void);
        Stmt::Expr(Expr::new(Kind::Await(boxed(sleep)), Type::Void))
    }

    /// `let x = await in_background(() => …)`
    fn work(&mut self, d: u32) -> Option<Stmt> {
        use crate::walk::Visit;
        /// Whether something is read that can't go to the background.
        struct Stays<'g>(&'g Gen, bool);
        impl Visit for Stays<'_> {
            fn expr(&mut self, e: &Expr) {
                let reads = matches!(
                    e.kind,
                    Kind::Var(_) | Kind::Member(_) | Kind::Shared(..) | Kind::Consumed(_)
                );
                self.1 |= reads && !self.0.can_leave(&e.ty);
            }
        }
        let ty = self.cell_type();
        let work = self.lambda(&[], &ty, d, false);
        let mut stays = Stays(self, !self.can_leave(&ty));
        stays.walk_expr(&work);
        if stays.1 {
            return None;
        }
        let call = Expr::new(Kind::Background(boxed(work)), ty.clone());
        let id = self.name();
        self.bind(id, ty.clone(), false);
        Some(Stmt::Let {
            mutable: false,
            pat: Pat::Name(id),
            // Not every expression says by itself which type it has.
            ty: Some(ty.clone()),
            value: Expr::new(Kind::Await(boxed(call)), ty),
            other: None,
        })
    }

    /// Whether values of a type can go to the background: no functions are in them.
    fn can_leave(&self, ty: &Type) -> bool {
        let is_known = |ty: &Type| {
            !matches!(
                ty,
                Type::Func(..) | Type::View | Type::Param(_) | Type::Of(..) | Type::Text(_)
            )
        };
        let mut seen: Vec<usize> = Vec::new();
        let mut all = vec![ty.clone()];
        while let Some(ty) = all.pop() {
            if ty.any(&|t| !is_known(t)) {
                return false;
            }
            let found = std::cell::RefCell::new(Vec::new());
            ty.any(&|t| {
                if let Type::Named(def, _) = t {
                    found.borrow_mut().push(*def);
                }
                false
            });
            for def in found.into_inner() {
                if !seen.contains(&def) {
                    seen.push(def);
                    // Type parameters in there are the arguments, which are looked at already.
                    let parts: Vec<Type> = match &self.p.types[def].shape {
                        Shape::Struct(fields) => fields.iter().map(|f| f.ty.clone()).collect(),
                        Shape::Enum(cases) => {
                            let fields = cases.iter().flat_map(|(_, fields)| fields);
                            fields.map(|f| f.ty.clone()).collect()
                        }
                        Shape::Refined(base, ..) => vec![base.clone()],
                    };
                    let is_param = |ty: &Type| matches!(ty, Type::Param(_));
                    all.extend(parts.into_iter().filter(|ty| !is_param(ty)));
                }
            }
        }
        true
    }

    /// A call of a function of the component or of a service.
    fn part_call(&mut self, service: Option<usize>, func: usize, d: u32) -> Expr {
        let params = self.p.funcs[func].params.clone();
        let mut args = self.args(&params, &[], false, d);
        self.arrange(&mut args, &params);
        let ty = self.p.funcs[func].result.clone();
        match service {
            Some(part) => {
                let on = boxed(Expr::new(Kind::Consumed(part), Type::Void));
                Expr::new(Kind::Method { on, func, args }, ty)
            }
            None => Expr::new(
                Kind::Call {
                    func,
                    types: Vec::new(),
                    written: false,
                    args,
                },
                ty,
            ),
        }
    }

    /// The statement for a call whose value is perhaps used. It is if the call has no effects,
    /// because it would do nothing otherwise.
    fn used(&mut self, call: Expr) -> Vec<Stmt> {
        let func = match &call.kind {
            Kind::Call { func, .. } | Kind::Method { func, .. } => Some(&self.p.funcs[*func]),
            _ => None,
        };
        let has_effects = func.is_none_or(|func| match &func.body {
            Some(Body::Block(block)) => block.iter().any(is_effect),
            _ => false,
        });
        if call.ty == Type::Void || has_effects && self.chance(30) {
            return vec![Stmt::Expr(call)];
        }
        let id = self.name();
        self.bind(id, call.ty.clone(), false);
        vec![Stmt::Let {
            mutable: false,
            pat: Pat::Name(id),
            ty: None,
            value: call,
            other: None,
        }]
    }

    /// A block that runs when something happens.
    pub(super) fn reaction(&mut self, most: usize, may_wait: bool) -> Block {
        let waits = may_wait && self.has.tasks && self.chance(30);
        let saved = self.around.clone();
        if let Some(around) = &mut self.around {
            around.is_async = waits && around.has_clock;
            around.may_spawn = may_wait;
            around.may_start = !around.is_async;
        }
        let effects = std::mem::replace(&mut self.effects, true);
        let result = self.result.take();
        let count = self.rng.below(most) + 1;
        let block = self.scoped(|g| {
            let mut block: Block = Vec::new();
            for _ in 0..count {
                let more = if g.chance(45) {
                    g.part_stmt(2)
                } else {
                    g.stmt(2)
                };
                block.extend(more);
            }
            if g.around.as_ref().is_some_and(|a| a.is_async) && g.chance(70) {
                let at = g.rng.below(block.len() + 1);
                // Names of later statements don't need those before it.
                let sleep = g.sleep();
                block.insert(at, sleep);
            }
            block.extend(g.read_too_early());
            if g.chance(50) || block.is_empty() {
                block.push(g.print_stmt(1));
            }
            block
        });
        self.effects = effects;
        self.result = result;
        self.around = saved;
        block
    }

    // Parts.

    fn new_part(&mut self, name: Id, kind: PartKind) -> usize {
        let consumes = self
            .trace
            .and_then(|t| t.part)
            .map(Used::Part)
            .into_iter()
            .collect();
        self.p.parts.push(Part {
            name,
            kind,
            props: Vec::new(),
            events: Vec::new(),
            consumes,
            members: Vec::new(),
            root: Vec::new(),
        });
        let part = self.p.parts.len() - 1;
        self.p.items.push(Item::Part(part));
        part
    }

    pub(super) fn add_context(&mut self) {
        let ty = loop {
            let ty = self.cell_type();
            if Self::is_state_type(&ty) {
                break ty;
            }
        };
        let value = self.pure_value(&ty);
        let name = self.name();
        self.p.parts.push(Part {
            name,
            kind: PartKind::Context(ty, value),
            props: Vec::new(),
            events: Vec::new(),
            consumes: Vec::new(),
            members: Vec::new(),
            root: Vec::new(),
        });
        let part = self.p.parts.len() - 1;
        self.p.items.push(Item::Part(part));
        self.contexts.push(part);
    }

    /// What a component or service consumes, and what it can read by that.
    fn consume(&mut self, part: usize, around: &mut Around) {
        let contexts = self.contexts.clone();
        for context in contexts {
            if around.is_component && self.chance(60) {
                self.p.parts[part].consumes.push(Used::Part(context));
                if let PartKind::Context(ty, _) = &self.p.parts[context].kind {
                    around
                        .given
                        .push(Expr::new(Kind::Consumed(context), ty.clone()));
                }
            }
        }
        let services = self.services.clone();
        for service in services {
            if self.chance(if around.is_component { 70 } else { 40 }) {
                self.p.parts[part].consumes.push(Used::Part(service));
                for member in self.p.parts[service].members.clone() {
                    match member {
                        Member::State(id, ..) | Member::Computed(id, ..) => {
                            let ty = self
                                .cell_types
                                .iter()
                                .find(|(x, _)| *x == id)
                                .expect("a known cell")
                                .1
                                .clone();
                            around.given.push(Expr::new(Kind::Shared(service, id), ty));
                        }
                        Member::Func(func) if self.p.funcs[func].mode == Mode::Async => {
                            around.asyncs.push((Some(service), func));
                        }
                        Member::Func(func) => around.services.push((service, func)),
                        _ => {}
                    }
                }
            }
        }
        if self.has.tasks && self.chance(65) {
            self.p.parts[part].consumes.push(Used::Clock);
            around.has_clock = true;
        }
    }

    /// States, computed values and functions, for a component or a service.
    fn add_cells(&mut self, part: usize) {
        for _ in 0..self.rng.below(3) + 1 {
            let ty = self.cell_type();
            if !Self::is_state_type(&ty) {
                continue;
            }
            let value = self.first_value(&ty);
            let id = self.name();
            let written = (super::own::own(&value) != super::own::Own::Fixed || self.chance(30))
                .then(|| ty.clone());
            self.p.parts[part]
                .members
                .push(Member::State(id, written, value));
            self.cell_types.push((id, ty.clone()));
            self.member(id, ty, true);
        }
        for _ in 0..self.rng.below(3) {
            let ty = self.cell_type();
            if !Self::is_state_type(&ty) {
                continue;
            }
            let value = self.expr(&ty, 2);
            let id = self.name();
            let written = (super::own::own(&value) != super::own::Own::Fixed || self.chance(30))
                .then(|| ty.clone());
            self.p.parts[part]
                .members
                .push(Member::Computed(id, written, value));
            self.cell_types.push((id, ty.clone()));
            self.member(id, ty, false);
        }
    }

    /// Adds a function of a component or service, with at most so many statements.
    fn add_part_func(
        &mut self,
        part: usize,
        mode: Mode,
        result: Type,
        most: u32,
        effects: bool,
    ) -> usize {
        let count = self.rng.below(3);
        let params: Vec<Field> = (0..count)
            .map(|_| {
                let ty = self.random_type(1);
                self.field(ty)
            })
            .collect();
        let name = self.name();
        let members = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        self.scopes[0].clone_from(&members[0]);
        if !effects {
            // States can only be read.
            self.scopes[0].iter_mut().for_each(|l| l.is_var = false);
        }
        self.scopes.push(Vec::new());
        for param in &params {
            self.bind(param.name.expect("a name"), param.ty.clone(), false);
        }
        let saved = (
            std::mem::replace(&mut self.effects, effects),
            self.result.replace(result.clone()),
            self.loops,
        );
        self.loops = 0;
        let around = self.around.clone();
        if let Some(around) = &mut self.around {
            around.is_async = mode == Mode::Async;
            around.may_spawn = around.is_async;
            around.may_start = !around.is_async;
        }
        let mut block = Block::new();
        if effects
            && mode == Mode::Async
            && self.around.as_ref().is_some_and(|a| a.has_clock)
            && self.chance(80)
        {
            if self.chance(40) {
                block.extend(self.stmt(2));
            }
            block.push(self.sleep());
        }
        for _ in 0..self.rng.below(most as usize) + 1 {
            let more = if effects && self.chance(35) {
                self.part_stmt(2)
            } else {
                self.stmt(2)
            };
            block.extend(more);
        }
        if result != Type::Void {
            let value = self.expr(&result, 2);
            block.push(Stmt::Return(Some(value)));
        } else if block.is_empty() {
            block.push(self.print_stmt(1));
        }
        self.around = around;
        (self.effects, self.result, self.loops) = saved;
        self.scopes = members;
        let func = self.add_func(Func {
            name,
            owner: Owner::Part(part),
            mode,
            generics: Vec::new(),
            params,
            result,
            needs: None,
            this: SELF,
            body: Some(Body::Block(block)),
        });
        self.p.parts[part].members.push(Member::Func(func));
        func
    }

    /// The functions of a component or service: first those that others can use.
    fn add_part_funcs(&mut self, part: usize, count: usize) {
        for _ in 0..count {
            let result = if self.chance(50) {
                Type::Void
            } else {
                self.random_type(1)
            };
            let has_clock = self.around.as_ref().is_some_and(|a| a.has_clock);
            if self.has.tasks && has_clock && self.chance(45) {
                let result = match result {
                    Type::Void if self.chance(60) => Type::Void,
                    Type::Void => INT,
                    ty if self.has.results && self.chance(40) => {
                        crate::program::result(ty, Type::Str)
                    }
                    ty => ty,
                };
                let func = self.add_part_func(part, Mode::Async, result, 3, true);
                self.around
                    .as_mut()
                    .expect("a part")
                    .asyncs
                    .push((None, func));
            } else {
                let func = self.add_part_func(part, Mode::Plain, result, 3, true);
                self.around.as_mut().expect("a part").funcs.push(func);
            }
        }
    }

    pub(super) fn add_service(&mut self) {
        let name = self.name();
        let part = self.new_part(name, PartKind::Service(None));
        let mut around = Around {
            ..Around::default()
        };
        self.consume(part, &mut around);
        self.start_part(around);
        self.add_cells(part);
        let count = self.rng.below(3) + 1;
        self.add_part_funcs(part, count);
        self.end_part();
        self.services.push(part);
        if self.chance(40) {
            self.add_implementation(part);
        }
    }

    /// A service that stands in for another one, with other functions.
    fn add_implementation(&mut self, of: usize) {
        let name = self.upper_name();
        let part = self.new_part(name, PartKind::Service(Some(of)));
        let mut around = Around {
            ..Around::default()
        };
        // It has what the service consumes, like its other members.
        self.p.parts[part].consumes = Vec::new();
        around.has_clock = self.p.parts[of].consumes.contains(&Used::Clock);
        self.start_part(around);
        if self.chance(50) {
            let ty = self.plain_type();
            let prop = Field {
                lent: false,
                default: self.chance(50).then(|| self.pure_value(&ty)),
                ..self.field(ty.clone())
            };
            self.member(prop.name.expect("a name"), ty, false);
            self.p.parts[part].props.push(prop);
        }
        for member in self.p.parts[of].members.clone() {
            match member {
                // Everything of the service that has no function here stays as it is. The state
                // gets another first value.
                Member::State(id, _, _) => {
                    let ty = self
                        .cell_types
                        .iter()
                        .find(|(x, _)| *x == id)
                        .expect("a known cell")
                        .1
                        .clone();
                    let value = self.first_value(&ty);
                    let text = self.p.name(id).to_string();
                    let own = self.p.add_name(&text);
                    self.p.parts[part]
                        .members
                        .push(Member::State(own, Some(ty.clone()), value));
                    self.cell_types.push((own, ty.clone()));
                    self.member(own, ty, true);
                }
                Member::Func(func) => {
                    let like = self.p.funcs[func].clone();
                    // It can have effects only if that of the service has.
                    let effects = matches!(&like.body, Some(Body::Block(block)) if block
                        .iter()
                        .any(|s| is_effect(s) && !matches!(s, Stmt::Print(_))));
                    let own = self.add_part_func(part, like.mode, like.result.clone(), 2, effects);
                    let text = self.p.name(like.name).to_string();
                    self.p.funcs[own].name = self.p.add_name(&text);
                    // The same parameters, without the names in use: the body only has what it made
                    // itself.
                    self.same_params(own, &like);
                }
                _ => {}
            }
        }
        self.end_part();
        self.implementations.push((of, part));
    }

    /// Gives a function the parameters of another one. Those that its body uses become names in the
    /// body.
    fn same_params(&mut self, func: usize, like: &Func) {
        let own = std::mem::take(&mut self.p.funcs[func].params);
        let params = like
            .params
            .iter()
            .map(|p| {
                let name = self.p.name(p.name.expect("a name")).to_string();
                Field {
                    lent: false,
                    name: Some(self.p.add_name(&name)),
                    ty: p.ty.clone(),
                    default: None,
                }
            })
            .collect();
        self.p.funcs[func].params = params;
        let mut block = Block::new();
        for param in own {
            let value = self.simple(&param.ty, 1).expect("a plain type");
            let pat = Pat::Name(param.name.expect("a name"));
            block.push(Stmt::Let {
                mutable: false,
                pat,
                ty: Some(param.ty),
                value,
                other: None,
            });
        }
        if let Some(Body::Block(body)) = &mut self.p.funcs[func].body {
            body.splice(0..0, block);
        }
        self.learn();
    }

    fn start_part(&mut self, around: Around) {
        self.scopes = vec![Vec::new()];
        self.effects = false;
        self.result = None;
        self.around = Some(around);
    }

    fn end_part(&mut self) {
        self.scopes = vec![Vec::new()];
        self.around = None;
    }

    /// An async function whose result a component shows.
    fn add_load(&mut self, part: usize) {
        let result = {
            // The component shows it.
            let ty = self.matching_type(|g, t| g.is_describable(t) || g.is_codable(t));
            if self.chance(50) {
                crate::program::result(ty, Type::Str)
            } else {
                ty
            }
        };
        if result.any(&|t| matches!(t, Type::Named(LOAD, _))) {
            return;
        }
        let func = self.add_part_func(part, Mode::Async, result.clone(), 2, true);
        let call = self.part_call(None, func, 1);
        let id = self.name();
        let (ok, error) = match &result {
            Type::Named(RESULT, args) => (args[0].clone(), args[1].clone()),
            ty => (ty.clone(), Type::Text("never".into())),
        };
        self.p.parts[part]
            .members
            .push(Member::Load(id, None, call));
        let ty = Type::Named(LOAD, vec![ok.clone(), error]);
        let around = self.around.as_mut().expect("a part");
        around.loads.push((id, ty.clone()));
        let load = Expr::new(Kind::Member(id), ty);
        let last = self.lib_value(load, "value", ok.optional());
        self.around.as_mut().expect("a part").given.push(last);
    }

    pub(super) fn add_component(&mut self, name: Id, is_app: bool) -> usize {
        let part = self.new_part(name, PartKind::Component);
        let mut around = Around {
            is_component: true,
            ..Around::default()
        };
        self.consume(part, &mut around);
        self.start_part(around);
        if !is_app {
            self.add_props(part);
        }
        self.add_cells(part);
        let count = self.rng.below(3);
        self.add_part_funcs(part, count);
        if self.has.tasks && self.around.as_ref().is_some_and(|a| a.has_clock) && self.chance(45) {
            self.add_load(part);
        }
        if self.has.watches {
            for _ in 0..self.rng.below(3) {
                let contexts = self.consumed(|g, ty| g.is_equatable(ty));
                let value = if !contexts.is_empty() && self.chance(40) {
                    self.rng.pick(&contexts).clone()
                } else {
                    let ty = self.matching_type(|g, t| g.is_equatable(t));
                    self.alone_of(&ty, 1)
                };
                let body = self.reaction(2, true);
                self.p.parts[part].members.push(Member::Watch(value, body));
            }
        }
        for _ in 0..self.rng.below(if is_app { 3 } else { 2 }) {
            self.around.as_mut().expect("a part").mount = Some(self.scopes.len() + 1);
            let body = self.reaction(2, true);
            self.around.as_mut().expect("a part").mount = None;
            self.p.parts[part].members.push(Member::Mount(body));
        }
        let count = self.rng.below(3) + if is_app { 3 } else { 1 };
        let mut views = self.scoped(|g| g.views(count, 2));
        if is_app {
            let children = Some(views);
            views = vec![View::Node(Node {
                name: "Column",
                // Room for the bar that lies over the end of a scroll, where a click would take hold of it.
                args: vec![(Some("pad_bottom"), NodeArg::Raw("space.xl".into()))],
                handlers: Vec::new(),
                children,
            })];
        }
        let name = if is_app { "Scroll" } else { "Column" };
        let mut args = self.look_args(!is_app);
        if is_app {
            // Whatever is in a row can be reached, however long it is.
            args.push((Some("axis"), NodeArg::Raw(".both".into())));
        }
        let handlers = match is_app && self.has.keys {
            true => self.key_handlers(),
            false => Vec::new(),
        };
        let is_plain = !is_app && self.chance(15);
        self.p.parts[part].root = if is_plain {
            let mut root = self.scoped(|g| vec![g.branches(1)]);
            one_root(&mut root);
            root
        } else {
            vec![View::Node(Node {
                name,
                args,
                handlers,
                children: Some(views),
            })]
        };
        self.end_part();
        part
    }

    fn add_props(&mut self, part: usize) {
        let bindable = self.has.bindings && self.chance(40);
        for i in 0..self.rng.below(4) {
            let ty = self.cell_type();
            let mut prop = self.field(ty.clone());
            let id = prop.name.expect("a name");
            if self.chance(30) {
                prop.default = Some(self.pure_value(&ty));
            }
            if bindable && i == 0 && Self::is_state_type(&ty) {
                let name = if self.chance(50) {
                    "change".to_string()
                } else {
                    format!("{}_change", self.p.name(id))
                };
                let name = self.p.add_name(&name);
                let value = self.name();
                self.p.parts[part].events.push(Event {
                    name,
                    is_optional: false,
                    params: vec![(value, ty.clone())],
                });
            }
            self.p.parts[part].props.push(prop);
            self.member(id, ty, false);
        }
        if self.has.slots && self.chance(35) {
            let name = self.p.add_name("children");
            self.p.parts[part].props.push(Field {
                lent: false,
                name: Some(name),
                ty: Type::View,
                default: None,
            });
            self.around.as_mut().expect("a part").slots.push(name);
        }
        for _ in 0..self.rng.below(3) {
            let params = (0..self.rng.below(3))
                .map(|_| {
                    let ty = self.random_type(1);
                    (self.name(), ty)
                })
                .collect();
            let event = Event {
                name: self.name(),
                is_optional: self.chance(40),
                params,
            };
            self.p.parts[part].events.push(event);
        }
        self.around.as_mut().expect("a part").events = self.p.parts[part].events.clone();
    }
}

/// Makes a block of views right for the root of a component: it shows one thing at most, which
/// isn't a `for` or a slot.
fn one_root(views: &mut Vec<View>) {
    let is_let = |view: &View| matches!(view, View::Let(..));
    let shown = views.iter().filter(|view| !is_let(view)).count();
    if shown != 1
        || views
            .iter()
            .any(|view| matches!(view, View::For(..) | View::Slot(_)))
    {
        let all = std::mem::take(views);
        let (lets, children): (Vec<View>, Vec<View>) = all.into_iter().partition(is_let);
        *views = lets;
        if !children.is_empty() {
            views.push(View::Node(Node {
                name: "Column",
                args: Vec::new(),
                handlers: Vec::new(),
                children: Some(children),
            }));
        }
        return;
    }
    for view in views {
        match view {
            View::If(_, then, other) => {
                one_root(then);
                other.iter_mut().for_each(one_root);
            }
            View::Match(_, arms) => arms.iter_mut().for_each(|(_, _, views)| one_root(views)),
            View::Provide(_, _, views) => one_root(views),
            _ => {}
        }
    }
}

/// Whether a statement surely has an effect. Only some are known here.
fn is_effect(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Print(_) => true,
        Stmt::Assign(place, ..) => matches!(place.root, Root::State(_)),
        Stmt::Expr(e) => matches!(e.kind, Kind::Emit(..) | Kind::Await(_) | Kind::Spawn(_)),
        _ => false,
    }
}
