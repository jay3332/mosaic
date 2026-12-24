//! Programs with an interface: components, services, contexts, tasks, and a script of what somebody does with them.

use super::expr::boxed;
use super::{Case, Gen, Local, prediction};
use crate::ast::*;
use crate::eval::Eval;
use crate::program::{ERROR, LOAD, LOADING, OK, READY, RESULT, SELF};
use crate::ui::*;
use crate::value::Value;

/// The component or service that is being written.
#[derive(Clone, Debug, Default)]
pub(crate) struct Around {
    /// Values that code can read besides those with names: contexts, cells of services, results of tasks.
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
    /// Whether the code belongs to a component, and not to a service.
    pub is_component: bool,
}

/// Names of keys that do nothing here but move the focus.
const TEXTS: &[&str] = &["", "a", "hi", "x1", "one two", "é", "12", "\"", "ä🙂"];

impl Gen {
    fn is_state_type(ty: &Type) -> bool {
        !ty.any(&|t| matches!(t, Type::Func(..) | Type::View | Type::Param(_)))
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
        self.scopes[0].push(Local { id, ty, is_var, is_member: true });
    }

    /// A value for a type that has something in it to look at.
    fn first_value(&mut self, ty: &Type) -> Expr {
        self.expr(ty, 1)
    }

    // Statements of components.

    /// Something that only code of components and services does.
    pub(crate) fn part_stmt(&mut self, d: u32) -> Vec<Stmt> {
        let Some(around) = self.around.clone() else { return Vec::new() };
        let n = |b: bool, w: u32| u32::from(b) * w;
        let inner = d.saturating_sub(1).min(2);
        let is_async = around.is_async && self.lambdas == 0;
        let way = self.rng.weighted([
            1,
            n(!around.events.is_empty() && around.is_component, 6),
            n(!around.funcs.is_empty(), 5),
            n(!around.services.is_empty(), 6),
            n(is_async && around.has_clock, 8),
            n(is_async && !around.asyncs.is_empty(), 6),
            n(!around.asyncs.is_empty(), 5),
            n(!around.loads.is_empty(), 4),
        ]);
        match way {
            1 => {
                let event = self.rng.pick(&around.events).clone();
                let args = event.params.iter().map(|(_, ty)| self.expr(ty, inner)).collect();
                vec![Stmt::Expr(Expr::new(Kind::Emit(event.name, args), Type::Void))]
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
                        return vec![Stmt::Let { mutable: false, pat, ty: None, value, other: None }];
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
                let spawn = Expr::new(Kind::Spawn(boxed(call)), Type::Text("Task".into()));
                if self.chance(40) {
                    return vec![Stmt::Expr(spawn)];
                }
                let id = self.name();
                let mut all = vec![Stmt::Let { mutable: false, pat: Pat::Name(id), ty: None, value: spawn, other: None }];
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
            _ => Vec::new(),
        }
    }

    fn sleep(&mut self) -> Stmt {
        let time = *self.rng.pick(&[0.0, 1.0, 10.0, 10.0, 20.0, 50.0, 100.0]);
        let time = Expr::lit(Value::Dim(Dim::Time, time), Type::Dim(Dim::Time));
        let sleep = Expr::new(Kind::Sleep(boxed(time)), Type::Void);
        Stmt::Expr(Expr::new(Kind::Await(boxed(sleep)), Type::Void))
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
            None => Expr::new(Kind::Call { func, types: Vec::new(), written: false, args }, ty),
        }
    }

    /// The statement for a call with effects, whose value is perhaps used.
    fn used(&mut self, call: Expr) -> Vec<Stmt> {
        if call.ty == Type::Void || self.chance(30) {
            return vec![Stmt::Expr(call)];
        }
        let id = self.name();
        self.bind(id, call.ty.clone(), false);
        vec![Stmt::Let { mutable: false, pat: Pat::Name(id), ty: None, value: call, other: None }]
    }

    /// A block that runs when something happens.
    fn reaction(&mut self, most: usize, may_wait: bool) -> Block {
        let may_wait = may_wait && self.has.tasks && self.chance(30);
        let saved = self.around.clone();
        if let Some(around) = &mut self.around {
            around.is_async = may_wait && around.has_clock;
        }
        let effects = std::mem::replace(&mut self.effects, true);
        let result = self.result.take();
        let count = self.rng.below(most) + 1;
        let block = self.scoped(|g| {
            let mut block: Block = Vec::new();
            for _ in 0..count {
                let more = if g.chance(45) { g.part_stmt(2) } else { g.stmt(2) };
                block.extend(more);
            }
            if g.around.as_ref().is_some_and(|a| a.is_async) && g.chance(70) {
                let at = g.rng.below(block.len() + 1);
                // Names of later statements don't need those before it.
                let sleep = g.sleep();
                block.insert(at, sleep);
            }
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
        let consumes = self.trace.and_then(|t| t.part).map(Used::Part).into_iter().collect();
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

    fn add_context(&mut self) {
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
                    around.given.push(Expr::new(Kind::Consumed(context), ty.clone()));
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
                            let ty = self.cell_types.iter().find(|(x, _)| *x == id).expect("a known cell").1.clone();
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
            let written = (super::own::own(&value) != super::own::Own::Fixed || self.chance(30)).then(|| ty.clone());
            self.p.parts[part].members.push(Member::State(id, written, value));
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
            let written = (super::own::own(&value) != super::own::Own::Fixed || self.chance(30)).then(|| ty.clone());
            self.p.parts[part].members.push(Member::Computed(id, written, value));
            self.cell_types.push((id, ty.clone()));
            self.member(id, ty, false);
        }
    }

    fn add_part_func(&mut self, part: usize, mode: Mode, result: Type, most: u32) -> usize {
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
        self.scopes.push(Vec::new());
        for param in &params {
            self.bind(param.name.expect("a name"), param.ty.clone(), false);
        }
        let saved = (std::mem::replace(&mut self.effects, true), self.result.replace(result.clone()), self.loops);
        self.loops = 0;
        let around = self.around.clone();
        if let Some(around) = &mut self.around {
            around.is_async = mode == Mode::Async;
        }
        let mut block = Block::new();
        if mode == Mode::Async && self.around.as_ref().is_some_and(|a| a.has_clock) && self.chance(80) {
            if self.chance(40) {
                block.extend(self.stmt(2));
            }
            block.push(self.sleep());
        }
        for _ in 0..self.rng.below(most as usize) + 1 {
            let more = if self.chance(35) { self.part_stmt(2) } else { self.stmt(2) };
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
            let result = if self.chance(50) { Type::Void } else { self.random_type(1) };
            let has_clock = self.around.as_ref().is_some_and(|a| a.has_clock);
            if self.has.tasks && has_clock && self.chance(45) {
                let result = match result {
                    Type::Void if self.chance(60) => Type::Void,
                    Type::Void => INT,
                    ty if self.has.results && self.chance(40) => crate::program::result(ty, Type::Str),
                    ty => ty,
                };
                let func = self.add_part_func(part, Mode::Async, result, 3);
                self.around.as_mut().expect("a part").asyncs.push((None, func));
            } else {
                let func = self.add_part_func(part, Mode::Plain, result, 3);
                self.around.as_mut().expect("a part").funcs.push(func);
            }
        }
    }

    fn add_service(&mut self) {
        let name = self.name();
        let part = self.new_part(name, PartKind::Service(None));
        let mut around = Around { ..Around::default() };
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
        let mut around = Around { ..Around::default() };
        around.has_clock = self.p.parts[of].consumes.contains(&Used::Clock);
        if around.has_clock {
            self.p.parts[part].consumes.push(Used::Clock);
        }
        self.start_part(around);
        if self.chance(50) {
            let ty = self.plain_type();
            let prop = Field { default: self.chance(50).then(|| self.pure_value(&ty)), ..self.field(ty.clone()) };
            self.member(prop.name.expect("a name"), ty, false);
            self.p.parts[part].props.push(prop);
        }
        for member in self.p.parts[of].members.clone() {
            match member {
                // Everything of the service that has no function here stays as it is. The state gets another first value.
                Member::State(id, _, _) => {
                    let ty = self.cell_types.iter().find(|(x, _)| *x == id).expect("a known cell").1.clone();
                    let value = self.first_value(&ty);
                    let text = self.p.name(id).to_string();
                    let own = self.p.add_name(&text);
                    self.p.parts[part].members.push(Member::State(own, Some(ty.clone()), value));
                    self.cell_types.push((own, ty.clone()));
                    self.member(own, ty, true);
                }
                Member::Func(func) => {
                    let like = self.p.funcs[func].clone();
                    let own = self.add_part_func(part, like.mode, like.result.clone(), 2);
                    let text = self.p.name(like.name).to_string();
                    self.p.funcs[own].name = self.p.add_name(&text);
                    // The same parameters, without the names in use: the body only has what it made itself.
                    self.same_params(own, &like);
                }
                _ => {}
            }
        }
        self.end_part();
        self.implementations.push((of, part));
    }

    /// Gives a function the parameters of another one. Those that its body uses become names in the body.
    fn same_params(&mut self, func: usize, like: &Func) {
        let own = std::mem::take(&mut self.p.funcs[func].params);
        let params = like.params.iter().map(|p| Field { name: Some(self.name()), ty: p.ty.clone(), default: None }).collect();
        self.p.funcs[func].params = params;
        let mut block = Block::new();
        for param in own {
            let value = self.simple(&param.ty, 1).expect("a plain type");
            let pat = Pat::Name(param.name.expect("a name"));
            block.push(Stmt::Let { mutable: false, pat, ty: Some(param.ty), value, other: None });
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
            let ty = self.random_type(1);
            if self.chance(50) { crate::program::result(ty, Type::Str) } else { ty }
        };
        if result.any(&|t| matches!(t, Type::Named(LOAD, _))) {
            return;
        }
        let func = self.add_part_func(part, Mode::Async, result.clone(), 2);
        let call = self.part_call(None, func, 1);
        let id = self.name();
        let (ok, error) = match &result {
            Type::Named(RESULT, args) => (args[0].clone(), args[1].clone()),
            ty => (ty.clone(), Type::Text("never".into())),
        };
        self.p.parts[part].members.push(Member::Load(id, None, call));
        let ty = Type::Named(LOAD, vec![ok.clone(), error]);
        let around = self.around.as_mut().expect("a part");
        around.loads.push((id, ty.clone()));
        let load = Expr::new(Kind::Member(id), ty);
        let last = self.lib_value(load, "value", ok.optional());
        self.around.as_mut().expect("a part").given.push(last);
    }

    fn add_component(&mut self, name: Id, is_app: bool) -> usize {
        let part = self.new_part(name, PartKind::Component);
        let mut around = Around { is_component: true, ..Around::default() };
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
                let ty = self.matching_type(|g, t| g.is_equatable(t));
                let value = self.alone_of(&ty, 1);
                let body = self.reaction(2, true);
                self.p.parts[part].members.push(Member::Watch(value, body));
            }
        }
        for _ in 0..self.rng.below(if is_app { 3 } else { 2 }) {
            let body = self.reaction(2, true);
            self.p.parts[part].members.push(Member::Mount(body));
        }
        let count = self.rng.below(3) + if is_app { 3 } else { 1 };
        let mut views = self.scoped(|g| g.views(count, 2));
        if is_app {
            let children = Some(views);
            views = vec![View::Node(Node { name: "Column", args: Vec::new(), handlers: Vec::new(), children })];
        }
        let name = if is_app { "Scroll" } else { "Column" };
        let args = self.look_args();
        let is_plain = !is_app && self.chance(15);
        self.p.parts[part].root = if is_plain {
            self.scoped(|g| vec![g.branches(1)])
        } else {
            vec![View::Node(Node { name, args, handlers: Vec::new(), children: Some(views) })]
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
                let name = if self.chance(50) { "change".to_string() } else { format!("{}_change", self.p.name(id)) };
                let name = self.p.add_name(&name);
                let value = self.name();
                self.p.parts[part].events.push(Event { name, is_optional: false, params: vec![(value, ty.clone())] });
            }
            self.p.parts[part].props.push(prop);
            self.member(id, ty, false);
        }
        if self.has.slots && self.chance(35) {
            let name = self.p.add_name("children");
            self.p.parts[part].props.push(Field { name: Some(name), ty: Type::View, default: None });
            self.around.as_mut().expect("a part").slots.push(name);
        }
        for _ in 0..self.rng.below(3) {
            let params = (0..self.rng.below(3))
                .map(|_| {
                    let ty = self.random_type(1);
                    (self.name(), ty)
                })
                .collect();
            let event = Event { name: self.name(), is_optional: self.chance(40), params };
            self.p.parts[part].events.push(event);
        }
        self.around.as_mut().expect("a part").events = self.p.parts[part].events.clone();
    }

    // Views.

    fn views(&mut self, count: usize, depth: u32) -> Vec<View> {
        let mut all = Vec::new();
        for _ in 0..count {
            all.push(self.view(depth));
        }
        if self.chance(35)
            && let Some(slot) = self.around.as_ref().and_then(|a| a.slots.first().copied())
        {
            all.push(View::Slot(slot));
        }
        all
    }

    fn view_block(&mut self, depth: u32) -> Vec<View> {
        self.scoped(|g| {
            let count = g.rng.below(2) + 1;
            g.views(count, depth)
        })
    }

    /// Something for people to read.
    fn label(&mut self) -> Expr {
        if self.chance(45) {
            const WORDS: &[&str] = &["Add", "Save", "Next", "Open", "Remove", "Up", "Down", "More", "Go"];
            return Expr::text(self.rng.pick(WORDS));
        }
        let word = *self.rng.pick(&["at", "is", "now", "with", "of"]);
        let ty = self.matching_type(|g, t| g.is_describable(t) && !matches!(t, Type::Str | Type::Char));
        let value = self.alone_of(&ty, 1);
        Expr::new(Kind::Interpolation(vec![Piece::Text(format!("{word} ")), Piece::Value(value)]), Type::Str)
    }

    fn view(&mut self, depth: u32) -> View {
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let is_open = depth > 0;
        let components = self.components.clone();
        let way = self.rng.weighted([
            14,
            14,
            n(has.bindings, 5),
            n(has.bindings, 5),
            n(is_open, 4),
            n(!components.is_empty(), 14),
            n(is_open, 7),
            n(is_open, 9),
            3,
            n(is_open && (!self.contexts.is_empty() || !self.implementations.is_empty()), 6),
            n(self.around.as_ref().is_some_and(|a| !a.loads.is_empty()), 8),
            2,
        ]);
        match way {
            1 => {
                let label = self.label();
                let mut args = Vec::new();
                if self.chance(12) {
                    args.push((Some("disabled"), NodeArg::Value(self.expr(&Type::Bool, 1))));
                }
                let body = self.reaction(3, true);
                let handler = Handler { event: EventName::Library("click"), params: Vec::new(), body };
                let children = Some(vec![View::Text(label)]);
                View::Node(Node { name: "Button", args, handlers: vec![handler], children })
            }
            2 => self.toggle(),
            3 => self.text_field(),
            4 => {
                let name = *self.rng.pick(&["Column", "Row", "Column", "Box", "Card"]);
                let args = self.look_args();
                let children = Some(self.view_block(depth - 1));
                View::Node(Node { name, args, handlers: Vec::new(), children })
            }
            5 => {
                let part = *self.rng.pick(&components);
                self.use_of(part, depth)
            }
            6 => self.branches(depth),
            7 => self.items_view(depth),
            8 => {
                let ty = self.near_type(1);
                let ty = if Self::is_state_type(&ty) { ty } else { INT };
                let value = self.alone_of(&ty, 2);
                let id = self.name();
                self.bind(id, ty, false);
                View::Let(Pat::Name(id), value)
            }
            9 => self.provide(depth),
            10 => self.load_view(),
            11 => {
                let text = self.label();
                let level = Expr::int(self.rng.range(1, 3));
                let args = vec![(None, NodeArg::Value(text)), (Some("level"), NodeArg::Value(level))];
                View::Node(Node { name: "Heading", args, handlers: Vec::new(), children: None })
            }
            _ => View::Text(self.interpolation(2)),
        }
    }

    /// Arguments that have no influence on what is printed.
    fn look_args(&mut self) -> Vec<(Option<&'static str>, NodeArg)> {
        const LOOKS: &[(&str, &str)] = &[
            ("background", "color.surface"),
            ("gap", "space.md"),
            ("pad", "space.sm"),
            ("radius", "radius.md"),
            ("animate", "motion.quick"),
            ("enter", ".expand"),
            ("exit", "Transition(opacity: 0%, motion: motion.quick)"),
            ("border", "color.line"),
            ("shadow", "shadow.sm"),
            ("opacity", "90%"),
            ("max_width", "400px"),
        ];
        if !self.has.looks {
            return Vec::new();
        }
        let mut all = LOOKS.to_vec();
        self.rng.shuffle(&mut all);
        let count = self.rng.below(3);
        all.truncate(count);
        all.into_iter().map(|(name, text)| (Some(name), NodeArg::Raw(text.into()))).collect()
    }

    /// A state that can be bound, of a type.
    fn bindable(&mut self, ty: &Type) -> Option<Place> {
        let all: Vec<Local> = self.locals().filter(|l| l.is_member && l.is_var).cloned().collect();
        let mut found = Vec::new();
        for local in all {
            let root = Root::State(local.id);
            if local.ty == *ty {
                found.push(Place { root, path: Vec::new(), ty: ty.clone() });
            } else if let Type::Named(def, args) = &local.ty
                && let Shape::Struct(fields) = &self.p.types[*def].shape
            {
                let given: Vec<_> = self.p.types[*def].params.iter().copied().zip(args.iter().cloned()).collect();
                for (i, field) in fields.iter().enumerate() {
                    if field.ty.with(&given) == *ty {
                        found.push(Place { root, path: vec![Step::Field(*def, i)], ty: ty.clone() });
                    }
                }
            }
        }
        if found.is_empty() { None } else { Some(self.rng.pick(&found).clone()) }
    }

    fn toggle(&mut self) -> View {
        let name = *self.rng.pick(&["Checkbox", "Switch"]);
        let label = self.label();
        self.control(name, label, "value", Type::Bool)
    }

    fn text_field(&mut self) -> View {
        let label = self.label();
        self.control("TextField", label, "value", Type::Str)
    }

    fn control(&mut self, name: &'static str, label: Expr, prop: &'static str, ty: Type) -> View {
        let mut args = vec![(Some("label"), NodeArg::Value(label))];
        let place = if self.chance(75) { self.bindable(&ty) } else { None };
        let mut handlers = Vec::new();
        if let Some(place) = place.filter(|_| self.has.bindings) {
            args.push((Some(prop), NodeArg::Bind(place)));
            if self.chance(30) {
                handlers.push(self.change_handler(ty.clone()));
            }
        } else {
            let value = self.expr(&ty, 1);
            args.push((Some(prop), NodeArg::Value(value)));
            handlers.push(self.change_handler(ty.clone()));
        }
        if name == "TextField" && self.chance(30) {
            args.push((Some("placeholder"), NodeArg::Value(Expr::text("type here"))));
        }
        View::Node(Node { name, args, handlers, children: None })
    }

    fn change_handler(&mut self, ty: Type) -> Handler {
        self.scoped(|g| {
            let id = g.name();
            g.bind(id, ty.clone(), false);
            let mut body = Vec::new();
            if let Some(place) = g.bindable(&ty).filter(|_| g.chance(60)) {
                body.push(Stmt::Assign(place, None, Expr::var(id, ty)));
            }
            body.extend(g.reaction(1, false));
            Handler { event: EventName::Library("change"), params: vec![Some(id)], body }
        })
    }

    fn use_of(&mut self, part: usize, depth: u32) -> View {
        let of = self.p.parts[part].clone();
        let mut props = Vec::new();
        let mut handlers = Vec::new();
        let mut bound = None;
        let mut is_named = false;
        for (i, field) in of.props.iter().enumerate() {
            if field.ty == Type::View {
                continue;
            }
            let event = crate::machine::bound_event(&self.p, part, i);
            let place = if event.is_some() && self.chance(70) { self.bindable(&field.ty) } else { None };
            if let Some(place) = place {
                bound = event;
                props.push(Prop { prop: i, named: true, value: PropValue::Bind(place) });
                is_named = true;
            } else if field.default.is_none() || self.chance(50) {
                let value = self.expr(&field.ty, 2);
                is_named |= self.chance(75);
                props.push(Prop { prop: i, named: is_named, value: PropValue::Value(value) });
            } else {
                is_named = true;
            }
        }
        for (i, event) in of.events.iter().enumerate() {
            if bound == Some(i) && self.chance(60) || event.is_optional && self.chance(40) {
                continue;
            }
            handlers.push(self.scoped(|g| {
                let params: Vec<Option<Id>> = (event.params.iter())
                    .map(|(_, ty)| {
                        let id = g.name();
                        g.bind(id, ty.clone(), false);
                        Some(id)
                    })
                    .collect();
                let count = if g.chance(80) { params.len() } else { g.rng.below(params.len() + 1) };
                g.scopes.last_mut().expect("a block").truncate(count);
                let body = g.reaction(2, true);
                Handler { event: EventName::Own(i), params: params[..count].to_vec(), body }
            }));
        }
        let has_slot = of.props.iter().any(|p| p.ty == Type::View);
        let children = (has_slot && self.chance(80)).then(|| self.view_block(depth.saturating_sub(1)));
        View::Use(Use { part, props, handlers, extra: Vec::new(), children })
    }

    fn branches(&mut self, depth: u32) -> View {
        let inner = depth.saturating_sub(1);
        if self.has.matches && self.chance(40) {
            let ty = self.near_type(2);
            let value = self.alone_of(&ty, 1);
            let mut views = Vec::new();
            let arms = self.arms(&ty, 1, &mut |g, _| {
                views.push(g.view_block(inner));
                Block::new()
            });
            let arms = arms.into_iter().zip(views).map(|(arm, views)| (arm.pat, arm.guard, views)).collect();
            return View::Match(value, arms);
        }
        self.scoped(|g| {
            let conds = g.conds(1);
            let then = g.view_block(inner);
            let names = g.scopes.pop().expect("a block");
            let other = g.chance(50).then(|| g.view_block(inner));
            g.scopes.push(names);
            View::If(conds, then, other)
        })
    }

    fn items_view(&mut self, depth: u32) -> View {
        let item = self.item_type();
        let list = self.alone_of(&item.clone().list(), 1);
        self.scoped(|g| {
            let id = g.name();
            g.bind(id, item.clone(), false);
            // A key can be compared and has nothing that changes when the list does.
            let read = Expr::var(id, item.clone());
            let key = if g.is_equatable(&item) && g.chance(70) {
                read
            } else {
                let ty = g.matching_type(|g, t| g.is_equatable(t));
                let key = g.alone_of(&ty, 1);
                if crate::walk::uses(&key).contains(&id) || !g.is_equatable(&item) { key } else { read }
            };
            let views = g.view_block(depth - 1);
            View::For(Pat::Name(id), list, Some(key), views)
        })
    }

    fn provide(&mut self, depth: u32) -> View {
        let count = self.contexts.len() + self.implementations.len();
        let which = self.rng.below(count);
        let inner = depth.saturating_sub(1);
        if which < self.contexts.len() {
            let context = self.contexts[which];
            let PartKind::Context(ty, _) = self.p.parts[context].kind.clone() else { unreachable!("a context") };
            let value = self.expr(&ty, 2);
            return View::Provide(context, Provided::Value(value), self.view_block(inner));
        }
        let (of, part) = self.implementations[which - self.contexts.len()];
        let props = (self.p.parts[part].props.clone().iter().enumerate())
            .filter(|(_, p)| p.default.is_none())
            .map(|(prop, field)| {
                let value = self.expr(&field.ty, 1);
                Prop { prop, named: true, value: PropValue::Value(value) }
            })
            .collect();
        View::Provide(of, Provided::Service(part, props), self.view_block(inner))
    }

    /// Shows how far an `async computed` is.
    fn load_view(&mut self) -> View {
        let loads = self.around.as_ref().expect("a part").loads.clone();
        let (id, ty) = self.rng.pick(&loads).clone();
        let load = Expr::new(Kind::Member(id), ty.clone());
        let Type::Named(_, args) = &ty else { unreachable!("a load") };
        let mut arms = Vec::new();
        arms.push((Pat::Case(LOAD, LOADING, None), None, vec![View::Text(Expr::text("loading"))]));
        let mut arm = |g: &mut Self, case: usize, ty: &Type| {
            g.scoped(|g| {
                let id = g.name();
                g.bind(id, ty.clone(), false);
                let value = g.shown(Expr::var(id, ty.clone()));
                let mut views = vec![View::Text(value)];
                if g.chance(30) {
                    views.extend(g.view_block(0));
                }
                arms.push((Pat::Case(LOAD, case, Some(vec![Pat::Name(id)])), None, views));
            });
        };
        if !matches!(args[1], Type::Text(_)) {
            arm(self, crate::program::FAILED, &args[1]);
        }
        arm(self, READY, &args[0]);
        View::Match(load, arms)
    }

    // The program.

    pub(crate) fn interface_program(&mut self) -> Case {
        let size = self.set.size as usize;
        self.add_trace();
        let count = self.rng.below(size + 1);
        self.add_types(count);
        for _ in 0..self.rng.below(2) {
            self.add_const();
        }
        for _ in 0..self.rng.below(size + 1) {
            self.add_function();
        }
        if self.has.contexts {
            for _ in 0..self.rng.below(2) + 1 {
                self.add_context();
            }
        }
        if self.has.services {
            for _ in 0..self.rng.below(2) + 1 {
                self.add_service();
            }
        }
        for _ in 0..self.rng.below(size + 2) {
            let name = self.upper_name();
            let part = self.add_component(name, false);
            self.components.push(part);
        }
        let name = self.p.add_name("App");
        let app = self.add_component(name, true);
        let items = &mut self.p.items;
        self.rng.shuffle(items);
        if std::env::var("TRACE").is_ok() { eprintln!("{}", crate::print::program(&self.p)); }
        let script = self.script(app);
        let expected = prediction(&self.p, app, &script);
        Case { program: std::mem::take(&mut self.p), app, main: None, script, expected }
    }

    /// Finds things to do in what the program shows.
    fn script(&mut self, app: usize) -> Vec<Action> {
        let program = self.p.clone();
        let mut script = vec![Action::Text];
        if self.chance(50) {
            script.push(Action::Spoken);
        }
        let mut eval = Eval::new(&program, 300_000);
        let mut is_known = eval.start_app(app).is_ok();
        for _ in 0..3 + 3 * self.set.size {
            if !is_known {
                break;
            }
            let Some(action) = self.action(&eval) else { continue };
            is_known = eval.act(&action).is_ok();
            script.push(action);
            if self.chance(75) {
                script.push(if self.chance(75) { Action::Text } else { Action::Spoken });
            }
        }
        script
    }

    fn action(&mut self, eval: &Eval<'_>) -> Option<Action> {
        let items = eval.items_shown();
        let has_timers = self.has.tasks;
        let click = |g: &mut Self, role: &'static str| {
            let all: Vec<_> = items.iter().filter(|i| i.role == role).collect();
            if all.is_empty() {
                return None;
            }
            let at = g.rng.below(all.len());
            let same = all.iter().filter(|i| i.label == all[at].label).count();
            let is_plain = same == 1 && !all[at].label.is_empty() && all[at].label.trim() == all[at].label;
            Some(if is_plain && g.chance(80) {
                Action::Click(role, all[at].label.clone())
            } else {
                Action::ClickAt(role, at)
            })
        };
        match self.rng.weighted([12, 3, 3, 5, if has_timers { 8 } else { 0 }, 1]) {
            0 => click(self, "button"),
            1 => click(self, "checkbox"),
            2 => click(self, "switch"),
            3 => {
                let all: Vec<_> = items.iter().filter(|i| i.role == "text_field").collect();
                let one = if all.is_empty() { return None } else { all[self.rng.below(all.len())] };
                let is_only = all.iter().filter(|i| i.label == one.label).count() == 1;
                if !is_only || one.label.trim() != one.label || one.label.is_empty() {
                    return None;
                }
                Some(if self.chance(75) {
                    Action::Type(one.label.clone(), (*self.rng.pick(TEXTS)).to_string())
                } else {
                    Action::Value(one.label.clone())
                })
            }
            4 => Some(Action::Advance(*self.rng.pick(&[0.0, 1.0, 5.0, 10.0, 15.0, 20.0, 50.0, 100.0, 1000.0]))),
            _ => {
                let width = f64::from(self.rng.below(12) as u32 * 100 + 200);
                Some(Action::Resize(width, 700.0))
            }
        }
    }

    /// The cases of a result, as patterns with names.
    #[allow(dead_code)]
    fn result_cases() -> [usize; 2] {
        [OK, ERROR]
    }
}
