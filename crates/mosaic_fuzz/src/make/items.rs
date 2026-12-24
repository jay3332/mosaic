//! Declarations, and whole programs without an interface.

use std::rc::Rc;

use super::{Case, Gen, Trace, prediction};
use crate::ast::*;
use crate::eval::{Eval, Exit, Frame};
use crate::program::{LIBRARY, ORDER, SELF};
use crate::ui::*;
use crate::value::Value;

/// What `main` has done so far.
#[derive(Clone, Debug, Default)]
struct State {
    vars: Vec<(Id, Value)>,
    services: Vec<(usize, Id, Value)>,
}

impl Gen {
    pub(crate) fn add_func(&mut self, func: Func) -> usize {
        self.p.funcs.push(func);
        self.learn();
        self.p.funcs.len() - 1
    }

    pub(crate) fn field(&mut self, ty: Type) -> Field {
        Field { name: Some(self.name()), ty, default: None }
    }

    /// The service that counts and prints, so that every step of a program can be seen.
    pub(crate) fn add_trace(&mut self) {
        let part = self.has.counting.then_some(self.p.parts.len());
        let (service, count) = (self.name(), self.name());
        let state = || Expr::new(Kind::Member(count), INT);
        let bump = || Stmt::Assign(Place { root: Root::State(count), path: Vec::new(), ty: INT }, Some(Op::Add), Expr::int(1));
        let func = |g: &mut Self, param: Type, result: Type, sign: &str, value: &dyn Fn(Expr) -> Option<Expr>| {
            let param = g.field(param);
            let read = Expr::var(param.name.expect("a name"), param.ty.clone());
            let mut pieces = vec![Piece::Text(format!("{sign} ")), Piece::Value(read.clone())];
            let mut block = Vec::new();
            if part.is_some() {
                pieces.splice(0..0, [Piece::Text("#".into()), Piece::Value(state()), Piece::Text(" ".into())]);
                block.push(bump());
            }
            block.push(Stmt::Print(Expr::new(Kind::Interpolation(pieces), Type::Str)));
            block.extend(value(read).map(|e| Stmt::Return(Some(e))));
            let name = g.name();
            g.add_func(Func {
                name,
                owner: part.map_or(Owner::Module, Owner::Part),
                mode: Mode::Plain,
                generics: Vec::new(),
                params: vec![param],
                result,
                needs: part.is_none().then(Vec::new),
                this: SELF,
                body: Some(Body::Block(block)),
            })
        };
        let at = func(self, INT, INT, "at", &Some);
        let yes = func(self, INT, Type::Bool, "is", &|n| {
            let rest = Expr::binary(Op::Rem, n, Expr::int(2));
            Some(Expr::binary(Op::Eq, rest, Expr::int(0)))
        });
        let note = func(self, Type::Str, Type::Void, "says", &|_| None);
        self.trace = Some(Trace { part, at, yes, note });
        if part.is_none() {
            self.p.items.extend([at, yes, note].map(Item::Func));
            return;
        }
        self.p.parts.push(Part {
            name: service,
            kind: PartKind::Service(None),
            props: Vec::new(),
            events: Vec::new(),
            consumes: Vec::new(),
            members: vec![
                Member::State(count, None, Expr::int(0)),
                Member::Func(at),
                Member::Func(yes),
                Member::Func(note),
            ],
            root: Vec::new(),
        });
        self.p.items.push(Item::Part(self.p.parts.len() - 1));
    }

    /// Types with their functions.
    pub(crate) fn add_types(&mut self, count: usize) {
        for _ in 0..count {
            let has = self.has;
            let n = |b: bool, w: u32| u32::from(b) * w;
            match self.rng.weighted([n(has.structs, 5), n(has.enums, 4), n(has.enums, 2), n(has.refinements, 3), 1]) {
                0 => self.add_struct(),
                1 => self.add_enum(false),
                2 => self.add_enum(true),
                3 => self.add_refined(),
                _ => continue,
            }
        }
    }

    fn type_params(&mut self) -> Vec<Id> {
        if !self.has.generics || self.chance(65) {
            return Vec::new();
        }
        (0..self.rng.below(2) + 1).map(|_| self.upper_name()).collect()
    }

    fn part_type(&mut self, params: &[Id]) -> Type {
        if !params.is_empty() && self.chance(60) {
            let ty = Type::Param(*self.rng.pick(params));
            return match self.rng.below(5) {
                0 => ty.list(),
                1 if self.has.optionals => ty.optional(),
                _ => ty,
            };
        }
        self.random_type(1)
    }

    fn new_type(&mut self, name: Id, params: Vec<Id>, shape: Shape) -> usize {
        self.p.types.push(TypeDef { name, params, shape, is_library: false, members: Vec::new() });
        let def = self.p.types.len() - 1;
        self.p.items.push(Item::Type(def));
        self.learn();
        def
    }

    fn add_struct(&mut self) {
        let (name, params) = (self.upper_name(), self.type_params());
        let mut fields = Vec::new();
        for i in 0..self.rng.below(4) + 1 {
            let ty = match params.get(i) {
                Some(id) => Type::Param(*id),
                None => self.part_type(&params),
            };
            let mut field = self.field(ty);
            if self.chance(30) && !field.ty.any(&|t| matches!(t, Type::Param(_))) {
                field.default = Some(self.pure_value(&field.ty.clone()));
            }
            fields.push(field);
        }
        let def = self.new_type(name, params, Shape::Struct(fields));
        self.add_members(def);
    }

    fn add_enum(&mut self, plain: bool) {
        let name = self.upper_name();
        let params = if plain { Vec::new() } else { self.type_params() };
        let count = self.rng.below(4) + 1;
        let mut cases = Vec::new();
        for i in 0..count.max(params.len()) {
            let parts = match params.get(i) {
                Some(id) => vec![Field { name: None, ty: Type::Param(*id), default: None }],
                None if plain || self.chance(35) => Vec::new(),
                None => {
                    let named = self.chance(40);
                    (0..self.rng.below(2) + 1)
                        .map(|_| {
                            let ty = self.part_type(&params);
                            let mut field = self.field(ty);
                            if !named {
                                field.name = None;
                            }
                            field
                        })
                        .collect()
                }
            };
            cases.push((self.name(), parts));
        }
        let def = self.new_type(name, params, Shape::Enum(cases));
        self.add_members(def);
    }

    fn add_refined(&mut self) {
        let (name, this) = (self.upper_name(), SELF);
        let read = |ty: &Type| Expr::var(this, ty.clone());
        let (base, cond) = match self.rng.below(5) {
            0 if self.has.floats => {
                let float = |x: f64| Expr::lit(Value::Float(x), Type::Float);
                let high = Expr::binary(Op::Le, read(&Type::Float), float(1.5));
                (Type::Float, and(Expr::binary(Op::Ge, read(&Type::Float), float(0.0)), high))
            }
            1 => {
                let mut count = |op, n| {
                    let count = self.lib_value(read(&Type::Str), "count", INT);
                    Expr::binary(op, count, Expr::int(n))
                };
                let cond = and(count(Op::Ge, 1), count(Op::Lt, 6));
                (Type::Str, cond)
            }
            2 => {
                let rest = Expr::binary(Op::Rem, read(&INT), Expr::int(self.rng.range(2, 4)));
                (INT, Expr::binary(Op::Eq, rest, Expr::int(0)))
            }
            _ => {
                let low = self.rng.range(-5, 2);
                let high = low + self.rng.range(1, 100);
                let cond = and(
                    Expr::binary(Op::Ge, read(&INT), Expr::int(low)),
                    Expr::binary(Op::Le, read(&INT), Expr::int(high)),
                );
                (INT, cond)
            }
        };
        self.new_type(name, Vec::new(), Shape::Refined(base, this, cond));
    }

    /// Functions and computed values of a type.
    fn add_members(&mut self, def: usize) {
        let params = self.p.types[def].params.clone();
        let this_type = Type::Named(def, params.iter().map(|id| Type::Param(*id)).collect());
        let count = self.rng.below(3);
        for _ in 0..count {
            let mode = match self.rng.weighted([5, 3, 3, 2]) {
                0 => Mode::Plain,
                1 => Mode::Computed,
                2 if matches!(self.p.types[def].shape, Shape::Struct(_)) => Mode::Mutating,
                3 => Mode::Static,
                _ => Mode::Plain,
            };
            let func = self.member_func(Owner::Type(def), mode, &this_type);
            self.p.types[def].members.push(func);
        }
        if params.is_empty() && self.chance(35) {
            self.add_describe(this_type.clone());
        }
        if params.is_empty() && self.chance(35) {
            self.add_compare(def, this_type);
        }
    }

    fn member_func(&mut self, owner: Owner, mode: Mode, this: &Type) -> usize {
        let count = if mode == Mode::Computed { 0 } else { self.rng.below(3) };
        let params: Vec<Field> = (0..count).map(|_| {
            let ty = self.random_type(1);
            self.field(ty)
        }).collect();
        let is_open = this.any(&|t| matches!(t, Type::Param(_)));
        let result = match this {
            _ if mode == Mode::Mutating && self.chance(50) => Type::Void,
            Type::Named(..) if self.chance(25) && mode != Mode::Static => this.clone(),
            Type::Named(..) if self.chance(50) && mode == Mode::Static && !is_open => this.clone(),
            _ => self.random_type(1),
        };
        self.func(owner, mode, Vec::new(), params, result, Some(this.clone()), None)
    }

    /// A function with a body.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn func(
        &mut self,
        owner: Owner,
        mode: Mode,
        generics: Vec<(Id, Option<Bound>)>,
        params: Vec<Field>,
        result: Type,
        this: Option<Type>,
        needs: Option<Vec<Id>>,
    ) -> usize {
        let name = self.name();
        let scopes = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        let saved = (self.effects, self.result.replace(result.clone()), std::mem::take(&mut self.loops));
        self.effects = needs.is_some();
        if let (Some(this), false) = (this, mode == Mode::Static) {
            self.bind(SELF, this, mode == Mode::Mutating);
        }
        for param in &params {
            self.bind(param.name.expect("a name"), param.ty.clone(), false);
        }
        // The function has to be there for the bounds of its parameters to be found.
        let index = self.add_func(Func { name, owner, mode, generics, params, result: result.clone(), needs, this: SELF, body: None });
        let depth = self.set.depth;
        let body = if mode == Mode::Computed || result != Type::Void && self.chance(35) {
            self.result = if mode == Mode::Computed { None } else { self.result.take() };
            Body::Expr(self.expr(&result, depth))
        } else {
            let count = self.rng.below(3) + usize::from(result == Type::Void);
            let mut block: Block = (0..count).flat_map(|_| self.stmt(depth - 1)).collect();
            if mode == Mode::Mutating && block.is_empty() {
                block.extend(self.stmt(1));
            }
            if result != Type::Void {
                let value = self.expr(&result, depth - 1);
                block.push(Stmt::Return(Some(value)));
            }
            Body::Block(block)
        };
        self.p.funcs[index].body = Some(body);
        (self.effects, self.result, self.loops) = saved;
        self.scopes = scopes;
        index
    }

    fn add_impl(&mut self, of: Bound, ty: Type, funcs: Vec<usize>) {
        self.p.impls.push(Impl { of, ty, funcs });
        self.p.items.push(Item::Impl(self.p.impls.len() - 1));
    }

    fn trait_func(&mut self, name: &str, params: Vec<Field>, result: Type, this: Type) -> usize {
        let at = self.p.impls.len();
        let func = self.func(Owner::Impl(at), Mode::Plain, Vec::new(), params, result, Some(this), None);
        let name = self.p.add_name(name);
        self.p.funcs[func].name = name;
        func
    }

    fn add_describe(&mut self, ty: Type) {
        let func = self.trait_func("describe", Vec::new(), Type::Str, ty.clone());
        self.add_impl(Bound::Describable, ty, vec![func]);
    }

    /// An order by a number that comes from the value.
    fn add_compare(&mut self, def: usize, ty: Type) {
        let other = self.p.add_name("other");
        let param = Field { name: Some(other), ty: ty.clone(), default: None };
        let func = self.trait_func("compare", vec![param], Type::Named(ORDER, Vec::new()), ty.clone());
        let read = |id| Expr::var(id, ty.clone());
        let key = |g: &mut Self, on: Expr| -> Option<Expr> {
            match g.p.types[def].shape.clone() {
                Shape::Struct(fields) => {
                    let at = fields.iter().position(|f| matches!(f.ty, Type::Int(IntKind::Int) | Type::Str | Type::Char))?;
                    Some(Expr::new(Kind::Field(Box::new(on), at), fields[at].ty.clone()))
                }
                Shape::Enum(cases) => {
                    // The position of the case.
                    let arms = (0..cases.len())
                        .map(|i| Arm { pat: Pat::Case(def, i, None), guard: None, body: vec![Stmt::Expr(Expr::int(i as i64))] })
                        .collect();
                    Some(Expr::new(Kind::Match(Box::new(Match { on, arms })), INT))
                }
                Shape::Refined(..) => None,
            }
        };
        if let (Some(a), Some(b)) = (key(self, read(SELF)), key(self, read(other))) {
            let (a, b) = (self.fixed(a), self.fixed(b));
            let body = self.lib(a, "compare", vec![b], Type::Named(ORDER, Vec::new()));
            self.p.funcs[func].body = Some(Body::Expr(body));
        }
        self.add_impl(Bound::Comparable, ty, vec![func]);
    }

    /// A trait with implementations for some types.
    pub(crate) fn add_trait(&mut self) {
        let name = self.upper_name();
        let of = self.p.traits.len();
        let mut funcs = Vec::new();
        for _ in 0..self.rng.below(2) + 1 {
            let count = self.rng.below(2);
            let params = (0..count).map(|_| {
                let ty = self.plain_type();
                self.field(ty)
            }).collect();
            let (name, result) = (self.name(), self.random_type(1));
            funcs.push(self.add_func(Func {
                name,
                owner: Owner::Trait(of),
                mode: Mode::Plain,
                generics: Vec::new(),
                params,
                result,
                needs: None,
                this: SELF,
                body: None,
            }));
        }
        self.p.traits.push(Trait { name, funcs: funcs.clone() });
        self.p.items.push(Item::Trait(of));
        let mut types: Vec<Type> = (LIBRARY..self.p.types.len())
            .filter(|d| self.p.types[*d].params.is_empty() && !matches!(self.p.types[*d].shape, Shape::Refined(..)))
            .map(|d| Type::Named(d, Vec::new()))
            .collect();
        types.extend([INT, Type::Str]);
        self.rng.shuffle(&mut types);
        for ty in types.into_iter().take(2) {
            let own: Vec<usize> = funcs
                .iter()
                .map(|f| {
                    let wanted = self.p.funcs[*f].clone();
                    let at = self.p.impls.len();
                    let func =
                        self.func(Owner::Impl(at), Mode::Plain, Vec::new(), wanted.params, wanted.result, Some(ty.clone()), None);
                    let name = self.p.name(wanted.name).to_string();
                    self.p.funcs[func].name = self.p.add_name(&name);
                    func
                })
                .collect();
            self.add_impl(Bound::Trait(of), ty, own);
        }
        // A function for every type with the trait.
        let (x, value) = (self.upper_name(), self.name());
        let open = Type::Param(x);
        let func = funcs[self.rng.below(funcs.len())];
        let wanted = self.p.funcs[func].clone();
        let mut params = vec![Field { name: Some(value), ty: open.clone(), default: None }];
        params.extend(wanted.params.iter().map(|p| Field { name: Some(self.name()), ..p.clone() }));
        let args = (params[1..].iter().enumerate())
            .map(|(param, p)| {
                let value = Expr::var(p.name.expect("a name"), p.ty.clone());
                Arg { param, named: false, value }
            })
            .collect();
        let body = Expr::new(Kind::Method { on: Box::new(Expr::var(value, open)), func, args }, wanted.result.clone());
        let name = self.name();
        let func = self.add_func(Func {
            name,
            owner: Owner::Module,
            mode: Mode::Plain,
            generics: vec![(x, Some(Bound::Trait(of)))],
            params,
            result: wanted.result,
            needs: None,
            this: SELF,
            body: Some(Body::Expr(body)),
        });
        self.p.items.push(Item::Func(func));
        self.callable.push(func);
    }

    /// A value that needs no names and doesn't stop.
    pub(crate) fn pure_value(&mut self, ty: &Type) -> Expr {
        let scopes = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        let saved = (std::mem::replace(&mut self.effects, false), self.result.take());
        let around = self.around.take();
        let mut made = None;
        for _ in 0..4 {
            let e = self.expr(ty, 2);
            let mut eval = Eval::new(&self.p, 5000);
            if eval.eval(&mut Frame::default(), &e).is_ok() {
                made = Some(e);
                break;
            }
        }
        let e = made.unwrap_or_else(|| self.simple(ty, 1).expect("types without parameters have values"));
        (self.effects, self.result) = saved;
        self.around = around;
        self.scopes = scopes;
        e
    }

    pub(crate) fn add_const(&mut self) {
        let ty = self.random_type(2);
        let value = self.pure_value(&ty);
        let id = self.name();
        let written = !matches!(super::own::own(&value), super::own::Own::Fixed | super::own::Own::Flexible(true));
        let written = (written || self.chance(30)).then(|| ty.clone());
        self.p.items.push(Item::Const(id, written, value));
        self.consts.push((id, ty));
    }

    /// A function of the module.
    pub(crate) fn add_function(&mut self) {
        let mut generics = Vec::new();
        if self.has.generics && self.chance(40) {
            for _ in 0..self.rng.below(2) + 1 {
                let bound = match self.rng.below(6) {
                    0 => Some(Bound::Equatable),
                    3 => Some(Bound::Hashable),
                    1 => Some(Bound::Comparable),
                    2 => Some(Bound::Describable),
                    _ => None,
                };
                generics.push((self.upper_name(), bound));
            }
        }
        let mut params = Vec::new();
        for (id, _) in &generics {
            params.push(self.field(Type::Param(*id)));
        }
        for _ in 0..self.rng.below(3) {
            let ty = match generics.first() {
                Some((id, Some(Bound::Hashable))) if self.chance(50) => match self.rng.below(2) {
                    0 => Type::Set(Rc::new(Type::Param(*id))),
                    _ => Type::Map(Rc::new(Type::Param(*id)), Rc::new(INT)),
                },
                Some((id, _)) if self.chance(35) => Type::Param(*id).list(),
                _ if self.has.lambdas && self.chance(15) => {
                    let (a, b) = (self.random_type(0), self.random_type(0));
                    Type::Func(vec![a], Rc::new(b))
                }
                _ => self.random_type(2),
            };
            let mut field = self.field(ty);
            let is_plain = !field.ty.any(&|t| matches!(t, Type::Param(_) | Type::Func(..)));
            if is_plain && self.chance(25) {
                field.default = Some(self.pure_value(&field.ty.clone()));
            }
            params.push(field);
        }
        let result = match generics.first() {
            Some((id, _)) if self.chance(50) => match self.rng.below(4) {
                0 => Type::Param(*id).list(),
                1 if self.has.optionals => Type::Param(*id).optional(),
                _ => Type::Param(*id),
            },
            _ => self.random_type(2),
        };
        let needs = if self.chance(40) { Some(self.trace_needs()) } else { None };
        if self.has.recursion && self.chance(20) && generics.is_empty() {
            self.recursive(params, result, needs);
            return;
        }
        let func = self.func(Owner::Module, Mode::Plain, generics, params, result, None, needs);
        self.p.items.push(Item::Func(func));
        self.callable.push(func);
        self.fix_needs(func);
    }

    /// A function that calls itself with a smaller number.
    fn recursive(&mut self, mut params: Vec<Field>, result: Type, needs: Option<Vec<Id>>) {
        for param in &mut params {
            param.default = None;
        }
        let n = self.field(INT);
        let left = n.name.expect("a name");
        params.insert(0, n);
        let func = self.func(Owner::Module, Mode::Plain, Vec::new(), params.clone(), result.clone(), None, needs);
        let args = (params.iter().enumerate())
            .map(|(param, p)| {
                let read = Expr::var(p.name.expect("a name"), p.ty.clone());
                let value = if param == 0 { Expr::binary(Op::Sub, read, Expr::int(1)) } else { read };
                Arg { param, named: false, value }
            })
            .collect();
        let again = Expr::new(Kind::Call { func, types: Vec::new(), written: false, args }, result);
        let is_over = Expr::binary(Op::Gt, Expr::var(left, INT), Expr::int(0));
        // At most a few levels, however large the number is.
        let is_small = Expr::binary(Op::Lt, Expr::var(left, INT), Expr::int(12));
        let choice = If { conds: vec![Cond::Test(and(is_over, is_small))], then: vec![Stmt::Return(Some(again))], other: None };
        let first = Stmt::Expr(Expr::new(Kind::If(Box::new(choice)), Type::Void));
        let body = self.p.funcs[func].body.take().expect("a body");
        let mut block = match body {
            Body::Expr(e) => vec![Stmt::Return(Some(e))],
            Body::Block(block) => block,
        };
        block.insert(0, first);
        self.p.funcs[func].body = Some(Body::Block(block));
        self.p.items.push(Item::Func(func));
        self.callable.push(func);
        self.fix_needs(func);
    }

    /// Takes `needs` away from a function that has nothing to show for it, because that is a warning.
    fn fix_needs(&mut self, func: usize) {
        if self.p.funcs[func].needs.is_some() && !uses_services(&self.p, func) {
            self.p.funcs[func].needs = Some(Vec::new());
        }
    }

    /// What a function has to say that shows the order of its steps.
    pub(crate) fn trace_needs(&self) -> Vec<Id> {
        self.trace.and_then(|t| t.part).map(|part| self.p.parts[part].name).into_iter().collect()
    }

    pub(crate) fn declarations(&mut self) {
        let size = self.set.size as usize;
        self.add_trace();
        let count = self.rng.below(size * 2 + 1);
        self.add_types(count);
        for _ in 0..self.rng.below(size + 1) {
            self.add_const();
        }
        for _ in 0..self.rng.below(size * 2 + 1) {
            if self.has.traits && self.chance(25) {
                self.add_trait();
            } else {
                self.add_function();
            }
        }
    }

    pub(crate) fn pure_program(&mut self) -> Case {
        self.declarations();
        let needs = self.trace_needs();
        let name = self.name();
        let main = self.add_func(Func {
            name,
            owner: Owner::Module,
            mode: Mode::Plain,
            generics: Vec::new(),
            params: Vec::new(),
            result: Type::Void,
            needs: Some(needs),
            this: SELF,
            body: Some(Body::Block(Vec::new())),
        });
        self.p.items.push(Item::Func(main));
        let app = self.p.parts.len();
        let call = Expr::new(Kind::Call { func: main, types: Vec::new(), written: false, args: Vec::new() }, Type::Void);
        let name = self.p.add_name("App");
        self.p.parts.push(Part {
            name,
            kind: PartKind::Component,
            props: Vec::new(),
            events: Vec::new(),
            consumes: self.trace.and_then(|t| t.part).map(Used::Part).into_iter().collect(),
            members: vec![Member::Mount(vec![Stmt::Expr(call)])],
            root: vec![View::Text(Expr::text("done"))],
        });
        self.p.items.push(Item::Part(app));
        self.effects = true;
        self.result = Some(Type::Void);
        let count = 6 + 7 * self.set.size as usize;
        self.fill_main(main, app, count);
        self.fix_needs(main);
        let items = &mut self.p.items;
        self.rng.shuffle(items);
        let expected = prediction(&self.p, app, &[]);
        Case { program: std::mem::take(&mut self.p), app, main: Some(main), script: Vec::new(), expected }
    }

    /// Writes statements into `main`, each of which has been tried.
    fn fill_main(&mut self, main: usize, app: usize, count: usize) {
        let mut state = State::default();
        let wants_stop = self.chance(self.set.stops);
        let mut written = 0;
        for _ in 0..count * 3 {
            if written >= count {
                break;
            }
            let names = self.scopes[0].len();
            let depth = self.set.depth;
            let stmts = self.stmt(depth);
            if stmts.is_empty() {
                continue;
            }
            let is_defer = stmts.iter().any(|s| matches!(s, Stmt::Defer(_)));
            let result = if is_defer { Ok(state.clone()) } else { self.try_stmts(app, &state, &stmts) };
            match result {
                Ok(next) => state = next,
                Err(Exit::Stop(_)) if wants_stop && written * 3 > count => {
                    // Nothing after this runs, but it has to be right.
                    self.push(main, stmts);
                    for _ in 0..2 {
                        let more = self.stmt(2);
                        self.push(main, more);
                    }
                    return;
                }
                Err(_) => {
                    self.scopes[0].truncate(names);
                    continue;
                }
            }
            written += 1;
            self.push(main, stmts);
        }
    }

    fn push(&mut self, main: usize, stmts: Vec<Stmt>) {
        if let Some(Body::Block(block)) = &mut self.p.funcs[main].body {
            block.extend(stmts);
        }
    }

    fn try_stmts(&self, app: usize, state: &State, stmts: &Block) -> Result<State, Exit> {
        let mut eval = Eval::new(&self.p, 30_000);
        eval.start_app(app)?;
        for (part, id, value) in &state.services {
            eval.set_service_state(*part, *id, value.clone());
        }
        let mut f = eval.app_frame();
        f.vars.clone_from(&state.vars);
        eval.output.clear();
        let mut defers = Vec::new();
        match eval.statements(&mut f, stmts, &mut defers) {
            Ok(_) => {}
            Err(Exit::Return(_)) => return Err(Exit::Fuel),
            Err(other) => return Err(other),
        }
        if eval.output.iter().map(String::len).sum::<usize>() > 1500 {
            return Err(Exit::Fuel);
        }
        Ok(State { vars: f.vars, services: eval.service_states() })
    }
}

fn and(a: Expr, b: Expr) -> Expr {
    Expr::new(Kind::Both(Box::new(a), Box::new(b)), Type::Bool)
}

/// Looks for what needs a component around it.
struct Finds<'p> {
    program: &'p Program,
    is_found: bool,
    /// The function that is looked at, whose own calls don't count.
    func: Option<usize>,
}

impl crate::walk::Visit for Finds<'_> {
    fn expr(&mut self, e: &Expr) {
        self.is_found |= match &e.kind {
            Kind::Consumed(_) | Kind::Shared(..) | Kind::Sleep(_) => true,
            Kind::Call { func, .. } => {
                Some(*func) != self.func && self.program.funcs[*func].needs.as_ref().is_some_and(|n| !n.is_empty())
            }
            _ => false,
        };
    }
}

/// Whether the body of a function mentions a service, or a function that needs one.
pub(crate) fn uses_services(program: &Program, func: usize) -> bool {
    use crate::walk::Visit;
    let mut finds = Finds { program, is_found: false, func: Some(func) };
    match &program.funcs[func].body {
        Some(Body::Expr(e)) => finds.walk_expr(e),
        Some(Body::Block(block)) => finds.walk_block(block),
        None => {}
    }
    finds.is_found
}

/// Whether an expression mentions a service, or a function that needs one.
pub(crate) fn expr_uses_services(program: &Program, e: &Expr) -> bool {
    let mut finds = Finds { program, is_found: false, func: None };
    crate::walk::Visit::walk_expr(&mut finds, e);
    finds.is_found
}
