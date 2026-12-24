//! Expressions of a given type.

use std::rc::Rc;

use super::own::{Own, own};
use super::patterns::{is_complete, is_reached};
use super::{Gen, Local};
use crate::ast::*;
use crate::program::{ERROR, LESS, OK, ORDER, RESULT};
use crate::value::Value;

/// The types for type parameters that make one type into another one.
pub(crate) fn unify(open: &Type, ty: &Type, params: &[Id], found: &mut Vec<(Id, Type)>) -> bool {
    let all = |a: &[Type], b: &[Type], found: &mut Vec<(Id, Type)>| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| unify(a, b, params, found))
    };
    match (open, ty) {
        (Type::Param(id), _) if params.contains(id) => match found.iter().find(|(x, _)| x == id) {
            Some((_, known)) => known == ty,
            None => {
                found.push((*id, ty.clone()));
                true
            }
        },
        (Type::Optional(a), Type::Optional(b)) | (Type::List(a), Type::List(b)) | (Type::Set(a), Type::Set(b)) => {
            unify(a, b, params, found)
        }
        (Type::Map(k, v), Type::Map(l, w)) => unify(k, l, params, found) && unify(v, w, params, found),
        (Type::Tuple(a), Type::Tuple(b)) => all(a, b, found),
        (Type::Named(d, a), Type::Named(e, b)) => d == e && all(a, b, found),
        (Type::Func(a, r), Type::Func(b, s)) => all(a, b, found) && unify(r, s, params, found),
        _ => open == ty,
    }
}

pub(crate) fn boxed(e: Expr) -> Box<Expr> {
    Box::new(e)
}

/// Where a pattern stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    /// At the top of an arm or condition, where it opens an optional.
    Top,
    /// At the top, and the type is that of what is in the optional.
    Opened,
    /// In another pattern.
    Inside,
}

impl Gen {
    /// An expression that fits where `ty` is expected.
    pub(crate) fn expr(&mut self, ty: &Type, d: u32) -> Expr {
        if d == 0 || self.chance(12) {
            return self.leaf(ty);
        }
        for _ in 0..4 {
            let is_general = self.chance(40) || matches!(ty, Type::Param(_));
            let made = if is_general { self.general(ty, d - 1) } else { self.special(ty, d - 1) };
            if let Some(e) = made {
                debug_assert_eq!(e.ty, *ty, "{:?}", e.kind);
                return e;
            }
        }
        self.leaf(ty)
    }

    /// An expression without other expressions of any depth in it.
    pub(crate) fn leaf(&mut self, ty: &Type) -> Expr {
        let all = self.locals_of(ty);
        if !all.is_empty() && self.chance(75) {
            let local = self.rng.pick(&all).clone();
            return self.read(&local);
        }
        let given: Vec<Expr> = (self.around.iter()).flat_map(|a| &a.given).filter(|e| e.ty == *ty).cloned().collect();
        if !given.is_empty() && self.chance(50) {
            return self.rng.pick(&given).clone();
        }
        let consts: Vec<Id> = self.consts.iter().filter(|(_, t)| t == ty).map(|(id, _)| *id).collect();
        if !consts.is_empty() && self.chance(40) {
            return Expr::new(Kind::Const(*self.rng.pick(&consts)), ty.clone());
        }
        match self.simple(ty, 2) {
            Some(e) => e,
            None if all.is_empty() => {
                // A type parameter of which there is nothing here.
                let text = vec![Expr::text("there is nothing")];
                let e = self.static_call(None, "panic", text, ty.clone());
                self.keep(e)
            }
            None => self.read(&all[0]),
        }
    }

    /// An expression whose type is found without help.
    pub(crate) fn alone_of(&mut self, ty: &Type, d: u32) -> Expr {
        let e = self.expr(ty, d);
        self.alone(e)
    }

    /// An expression that has its type by itself, and keeps it.
    pub(crate) fn fixed_of(&mut self, ty: &Type, d: u32) -> Expr {
        let e = self.expr(ty, d);
        self.fixed(e)
    }

    /// A type that some value in scope has, or a new one.
    pub(crate) fn near_type(&mut self, depth: u32) -> Type {
        let all: Vec<Type> = self
            .locals()
            .map(|l| l.ty.clone())
            .filter(|t| !t.any(&|t| matches!(t, Type::Func(..) | Type::View | Type::Param(_))))
            .collect();
        if !all.is_empty() && self.chance(60) { self.rng.pick(&all).clone() } else { self.random_type(depth) }
    }

    /// The type of the items of some list in scope, or a new one.
    pub(crate) fn item_type(&mut self) -> Type {
        let all: Vec<Type> = self
            .locals()
            .filter_map(|l| if let Type::List(t) = &l.ty { Some((**t).clone()) } else { None })
            .filter(|t| !t.any(&|t| matches!(t, Type::Func(..) | Type::View | Type::Param(_))))
            .collect();
        if !all.is_empty() && self.chance(65) { self.rng.pick(&all).clone() } else { self.random_type(1) }
    }

    pub(crate) fn matching_type(&mut self, test: impl Fn(&Self, &Type) -> bool) -> Type {
        for _ in 0..10 {
            let ty = self.near_type(2);
            if test(self, &ty) {
                return ty;
            }
        }
        INT
    }

    /// Ways that exist for every type.
    fn general(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let has = self.has;
        let is_open = ty.any(&|t| matches!(t, Type::Param(_)));
        let n = |b: bool, w: u32| u32::from(b) * w;
        let way = self.rng.weighted([
            6,
            n(has.matches, 6),
            10,
            n(has.optionals, 5),
            n(has.json && !is_open, 3),
            n(has.lambdas, 2),
            4,
            2,
            3,
            n(has.tuples, 2),
            n(has.keyed && !is_open, 2),
            8,
            n(has.lambdas, 3),
            n(has.optionals, 4),
            n(has.results, 4),
            6,
            n(has.lambdas, 3),
        ]);
        Some(match way {
            0 => self.if_expr(ty, d),
            1 => self.match_expr(ty, d),
            2 => return self.path_to(ty),
            3 => return Some(self.default_expr(ty, d)),
            4 => {
                if !self.is_codable(ty) {
                    return None;
                }
                let value = self.alone_of(ty, d);
                let text = self.static_call(None, "json.encode", vec![value], Type::Str);
                let result = crate::program::result(ty.clone(), Type::Named(crate::program::JSON_ERROR, Vec::new()));
                let read = self.static_call(None, "json.decode", vec![text], result);
                let other = self.expr(ty, 0);
                self.lib(read, "or", vec![other], ty.clone())
            }
            5 => {
                if ty.any(&|t| matches!(t, Type::Func(..))) {
                    return None;
                }
                let work = self.lambda(&[], ty, d, true);
                self.static_call(None, "run", vec![work], ty.clone())
            }
            6 => {
                if !self.is_comparable(ty) || matches!(ty, Type::Float32) {
                    return None;
                }
                let a = self.fixed_of(ty, d);
                let mut all = vec![a];
                let mut name = *self.rng.pick(&["min", "max", "clamp"]);
                if self.is_hidden(name) {
                    name = "max";
                }
                for _ in 0..if name == "clamp" { 2 } else { 1 } {
                    let b = self.expr(ty, d);
                    all.push(if own(&b) == Own::Not { self.keep(b) } else { b });
                }
                self.rng.shuffle(&mut all);
                self.static_call(None, name, all, ty.clone())
            }
            7 => {
                let e = self.expr(ty, d);
                self.keep(e)
            }
            8 => {
                let count = self.rng.below(3) + 1;
                let items: Vec<Expr> = (0..count).map(|_| self.expr(ty, d)).collect();
                let list = Expr::new(Kind::List(items), ty.clone().list());
                let list = self.alone(list);
                let at = Expr::int(self.rng.below(count) as i64);
                Expr::new(Kind::Index(boxed(list), boxed(at)), ty.clone())
            }
            9 => {
                let mut types = vec![self.random_type(0), self.random_type(0)];
                let at = self.rng.below(3);
                types.insert(at, ty.clone());
                let parts = types.iter().map(|t| self.expr(t, d.min(1))).collect();
                let tuple = Expr::new(Kind::Tuple(parts), Type::Tuple(types));
                let tuple = self.alone(tuple);
                Expr::new(Kind::Part(boxed(tuple), at), ty.clone())
            }
            10 => {
                let key = self.key_type();
                let map = Type::Map(Rc::new(key.clone()), Rc::new(ty.clone()));
                let map = self.alone_of(&map, d);
                let key = self.expr(&key, d.min(1));
                let entry = Expr::new(Kind::Index(boxed(map), boxed(key)), ty.clone().optional());
                let other = self.expr(ty, d);
                Expr::new(Kind::Default(boxed(entry), boxed(other)), ty.clone())
            }
            11 => return self.call_of(ty, d),
            12 => {
                let item = self.item_type();
                let list = self.alone_of(&item.clone().list(), d);
                let start = self.fixed_of(ty, d);
                let combine = self.lambda(&[ty.clone(), item], ty, d, true);
                if ty.any(&|t| matches!(t, Type::Func(..))) {
                    return None;
                }
                self.lib(list, "fold", vec![start, combine], ty.clone())
            }
            13 => {
                let inner = self.near_type(1);
                let value = self.alone_of(&inner.clone().optional(), d);
                let id = self.name();
                self.scoped(|g| {
                    let then = g.scoped(|g| {
                        g.bind(id, inner, false);
                        g.value_block(ty, d)
                    });
                    let other = g.value_block(ty, d);
                    let conds = vec![Cond::Let(Pat::Name(id), value)];
                    Expr::new(Kind::If(Box::new(If { conds, then, other: Some(other) })), ty.clone())
                })
            }
            14 => {
                let result = self.result.clone();
                match result {
                    Some(Type::Optional(_)) if self.lambdas == 0 => {
                        let value = self.alone_of(&ty.clone().optional(), d);
                        Expr::new(Kind::Try(boxed(value)), ty.clone())
                    }
                    Some(Type::Named(RESULT, args)) if self.lambdas == 0 => {
                        let value = self.alone_of(&crate::program::result(ty.clone(), args[1].clone()), d);
                        Expr::new(Kind::Try(boxed(value)), ty.clone())
                    }
                    _ => {
                        let error = self.plain_type();
                        let value = self.alone_of(&crate::program::result(ty.clone(), error), d);
                        let other = self.expr(ty, d.min(1));
                        self.lib(value, "or", vec![other], ty.clone())
                    }
                }
            }
            15 => return self.method_of(ty, d),
            _ => {
                let all: Vec<Local> = self
                    .locals()
                    .filter(|l| matches!(&l.ty, Type::Func(_, r) if **r == *ty) && (self.lambdas == 0 || !l.is_var))
                    .cloned()
                    .collect();
                if all.is_empty() {
                    return None;
                }
                let func = self.rng.pick(&all).clone();
                let Type::Func(params, _) = &func.ty else { return None };
                let args = params.iter().map(|t| self.expr(t, d)).collect();
                Expr::new(Kind::Apply(boxed(self.read(&func)), args), ty.clone())
            }
        })
    }

    /// A field or part of something in scope, if there is one of this type.
    pub(super) fn path_to(&mut self, ty: &Type) -> Option<Expr> {
        let locals = self.locals().filter(|l| self.lambdas == 0 || !l.is_var || l.is_member);
        let mut all: Vec<Expr> = locals.map(|l| self.read(l)).collect();
        all.extend(self.around.iter().flat_map(|a| a.given.iter().cloned()));
        if all.is_empty() {
            return None;
        }
        for _ in 0..8 {
            let mut e = self.rng.pick(&all).clone();
            for _ in 0..3 {
                if e.ty == *ty {
                    return Some(e);
                }
                e = match e.ty.clone() {
                    Type::Tuple(parts) => {
                        let at = self.rng.below(parts.len());
                        Expr::new(Kind::Part(boxed(e), at), parts[at].clone())
                    }
                    Type::Named(def, args) => {
                        let of = &self.p.types[def];
                        let Shape::Struct(fields) = &of.shape else { break };
                        let given: Vec<_> = of.params.iter().copied().zip(args).collect();
                        if fields.is_empty() {
                            break;
                        }
                        let types: Vec<Type> = fields.iter().map(|f| f.ty.with(&given)).collect();
                        let at = self.rng.below(types.len());
                        Expr::new(Kind::Field(boxed(e), at), types[at].clone())
                    }
                    _ => break,
                };
            }
        }
        None
    }

    /// `a ?? b`.
    fn default_expr(&mut self, ty: &Type, d: u32) -> Expr {
        if matches!(ty, Type::Optional(_)) && self.chance(50) {
            let a = self.alone_of(ty, d);
            let b = self.fixed_of(ty, d);
            return Expr::new(Kind::Default(boxed(a), boxed(b)), ty.clone());
        }
        let a = self.alone_of(&ty.clone().optional(), d);
        let is_simple = self.has.nested_none || !matches!(ty, Type::Optional(_));
        let b = if is_simple { self.expr(ty, d) } else { self.fixed_of(ty, d) };
        Expr::new(Kind::Default(boxed(a), boxed(b)), ty.clone())
    }

    pub(crate) fn if_expr(&mut self, ty: &Type, d: u32) -> Expr {
        self.scoped(|g| {
            let conds = g.conds(d);
            let then = g.value_block(ty, d);
            let conds_only = g.scopes.pop().expect("a block");
            let other = g.scoped(|g| g.value_block(ty, d));
            g.scopes.push(conds_only);
            Expr::new(Kind::If(Box::new(If { conds, then, other: Some(other) })), ty.clone())
        })
    }

    /// Conditions of an `if` or `while`. Their names go into the innermost block.
    pub(crate) fn conds(&mut self, d: u32) -> Vec<Cond> {
        let count = if self.chance(80) { 1 } else { 2 };
        (0..count)
            .map(|_| {
                if self.has.optionals && self.chance(20) {
                    let inner = self.near_type(1);
                    let value = self.alone_of(&inner.clone().optional(), d);
                    let mut binds = Vec::new();
                    let mut pat = Pat::Any;
                    if self.chance(40) {
                        pat = self.pat(&inner, 1, At::Opened, &mut Some(&mut binds));
                    }
                    if matches!(pat, Pat::Any) {
                        pat = self.name_pat(&inner, &mut binds);
                    }
                    self.scopes.last_mut().expect("a block").extend(binds);
                    return Cond::Let(pat, value);
                }
                if self.has.matches && self.chance(12) {
                    let ty = self.near_type(1);
                    let value = self.alone_of(&ty, d);
                    let mut binds = Vec::new();
                    let pat = self.pat(&ty, 2, At::Top, &mut Some(&mut binds));
                    if !is_complete(&self.p, std::slice::from_ref(&pat), &ty) {
                        self.scopes.last_mut().expect("a block").extend(binds);
                        return Cond::Let(pat, value);
                    }
                }
                Cond::Test(self.expr(&Type::Bool, d))
            })
            .collect()
    }

    /// The block of an `if` or arm that has a value.
    pub(crate) fn value_block(&mut self, ty: &Type, d: u32) -> Block {
        self.scoped(|g| {
            let mut block = Vec::new();
            if g.chance(12) && d > 0 {
                block.push(g.let_stmt(d - 1));
            }
            let value = g.expr(ty, d);
            block.push(Stmt::Expr(value));
            block
        })
    }

    fn match_expr(&mut self, ty: &Type, d: u32) -> Expr {
        let on = self.near_type(2);
        let value = self.alone_of(&on, d);
        let arms = self.arms(&on, d, &mut |g, d| g.value_block(ty, d));
        Expr::new(Kind::Match(Box::new(Match { on: value, arms })), ty.clone())
    }

    /// Arms for every value of a type, each reached by some.
    pub(crate) fn arms(&mut self, ty: &Type, d: u32, body: &mut dyn FnMut(&mut Self, u32) -> Block) -> Vec<Arm> {
        let mut arms = Vec::new();
        let mut open: Vec<Pat> = Vec::new();
        for _ in 0..self.rng.below(5) + 1 {
            self.scopes.push(Vec::new());
            let mut binds = Vec::new();
            let pat = if self.chance(15) {
                Pat::Or(vec![self.pat(ty, 1, At::Top, &mut None), self.pat(ty, 1, At::Top, &mut None)])
            } else {
                self.pat(ty, 2, At::Top, &mut Some(&mut binds))
            };
            if is_reached(&self.p, &open, &pat, ty) {
                self.scopes.last_mut().expect("a block").extend(binds);
                let guard = self.chance(20).then(|| self.expr(&Type::Bool, d.min(1)));
                if guard.is_none() {
                    open.push(pat.clone());
                }
                arms.push(Arm { pat, guard, body: body(self, d) });
            }
            self.scopes.pop();
            if is_complete(&self.p, &open, ty) {
                return arms;
            }
        }
        arms.push(Arm { pat: Pat::Any, guard: None, body: self.scoped(|g| body(g, d)) });
        arms
    }

    pub(crate) fn name_pat(&mut self, ty: &Type, binds: &mut Vec<Local>) -> Pat {
        let id = self.name();
        binds.push(Local { id, ty: ty.clone(), is_var: false, is_member: false });
        Pat::Name(id)
    }

    /// A pattern for a type. Without `binds`, it has no names.
    pub(crate) fn pat(&mut self, ty: &Type, depth: u32, at: At, binds: &mut Option<&mut Vec<Local>>) -> Pat {
        if let (Type::Optional(inner), At::Top) = (ty, at) {
            return if self.chance(30) { Pat::None } else { self.pat(inner, depth, At::Opened, binds) };
        }
        let is_enum = matches!(ty, Type::Named(def, _) if matches!(self.p.types[*def].shape, Shape::Enum(_)));
        let base = matches!(ty, Type::Named(def, _) if !matches!(self.p.types[*def].shape, Shape::Enum(_)));
        let other = |g: &mut Self, binds: &mut Option<&mut Vec<Local>>| match binds {
            // A name for an enum would be a case.
            Some(binds) if !(at != At::Inside && is_enum) && g.chance(70) => g.name_pat(ty, binds),
            _ => Pat::Any,
        };
        if depth == 0 || base || self.chance(20) {
            return other(self, binds);
        }
        match ty {
            Type::Named(def, args) => {
                let Shape::Enum(cases) = self.p.types[*def].shape.clone() else { return other(self, binds) };
                let given: Vec<_> = self.p.types[*def].params.iter().copied().zip(args.iter().cloned()).collect();
                let case = self.rng.below(cases.len());
                let parts = &cases[case].1;
                let inner = (!parts.is_empty() && self.chance(85)).then(|| {
                    parts.iter().map(|f| self.pat(&f.ty.with(&given), depth - 1, At::Inside, binds)).collect()
                });
                Pat::Case(*def, case, inner)
            }
            Type::Tuple(parts) => Pat::Tuple(parts.iter().map(|t| self.pat(t, depth - 1, At::Inside, binds)).collect()),
            Type::Optional(inner) => {
                if self.chance(40) {
                    return Pat::None;
                }
                // A name would take the optional as it is.
                match self.pat(inner, depth, At::Inside, &mut None) {
                    Pat::Any => other(self, binds),
                    pat => pat,
                }
            }
            Type::Bool | Type::Str => Pat::Lit(self.simple(ty, 0).expect("a literal")),
            Type::Int(_) | Type::Char | Type::Float | Type::Dim(_) => {
                let a = self.plain_literal(ty);
                if self.chance(60) {
                    return Pat::Lit(a);
                }
                let b = self.plain_literal(ty);
                let order = |e: &Expr| if let Kind::Lit(v, _) = &e.kind { v.clone() } else { Value::Unit };
                let is_less = order(&a).compare(&order(&b)) == Some(std::cmp::Ordering::Less);
                if is_less { Pat::Range(a, b, self.chance(60)) } else { Pat::Lit(a) }
            }
            _ => other(self, binds),
        }
    }

    /// A literal with its value in it.
    fn plain_literal(&mut self, ty: &Type) -> Expr {
        loop {
            if let Some(e) = self.simple(ty, 0)
                && matches!(e.kind, Kind::Lit(..))
            {
                return e;
            }
        }
    }

    /// A lambda for the type `(params) -> result`. If it is given `directly` to a function that only uses it while it runs,
    /// it may have effects.
    pub(crate) fn lambda(&mut self, params: &[Type], result: &Type, d: u32, directly: bool) -> Expr {
        let effects = self.effects && directly;
        let saved = (std::mem::replace(&mut self.effects, effects), std::mem::take(&mut self.loops), self.result.take());
        self.lambdas += 1;
        let ids: Vec<Id> = params.iter().map(|_| self.name()).collect();
        let body = self.scoped(|g| {
            for (id, ty) in ids.iter().zip(params) {
                g.bind(*id, ty.clone(), false);
            }
            if g.chance(85) || d == 0 {
                Body::Expr(g.expr(result, d))
            } else {
                let mut block = vec![g.let_stmt(d - 1)];
                if g.chance(40) {
                    let cond = Cond::Test(g.expr(&Type::Bool, d - 1));
                    let early = g.expr(result, d - 1);
                    let choice = If { conds: vec![cond], then: vec![Stmt::Return(Some(early))], other: None };
                    block.push(Stmt::Expr(Expr::new(Kind::If(Box::new(choice)), Type::Void)));
                }
                let value = g.expr(result, d);
                block.push(Stmt::Return(Some(value)));
                Body::Block(block)
            }
        });
        self.lambdas -= 1;
        (self.effects, self.loops, self.result) = saved;
        let used = match &body {
            Body::Expr(e) => crate::walk::uses(e),
            Body::Block(block) => crate::walk::block_uses(block),
        };
        let write_types = self.chance(10);
        let params_of = ids
            .iter()
            .zip(params)
            .map(|(id, ty)| (used.contains(id).then_some(*id), (write_types && used.contains(id)).then(|| ty.clone())))
            .collect();
        let ty = Type::Func(params.to_vec(), Rc::new(result.clone()));
        Expr::new(Kind::Lambda(Rc::new(Lambda { params: params_of, body })), ty)
    }

    /// A call of a function of the program that gives this type.
    pub(crate) fn call_of(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let mut fitting = Vec::new();
        for func in &self.callable {
            let f = &self.p.funcs[*func];
            if f.needs.is_some() && !self.effects {
                continue;
            }
            let params: Vec<Id> = f.generics.iter().map(|(id, _)| *id).collect();
            let mut found = Vec::new();
            if unify(&f.result, ty, &params, &mut found) {
                fitting.push((*func, found));
            }
        }
        if fitting.is_empty() {
            return None;
        }
        let (func, found) = self.rng.pick(&fitting).clone();
        self.call(func, found, ty, d)
    }

    /// A call of a function. Some of its type arguments may be known already.
    pub(crate) fn call(&mut self, func: usize, mut found: Vec<(Id, Type)>, ty: &Type, d: u32) -> Option<Expr> {
        let generics = self.p.funcs[func].generics.clone();
        for (id, bound) in &generics {
            let given = match found.iter().find(|(x, _)| x == id) {
                Some((_, ty)) => ty.clone(),
                None => {
                    let ty = self.type_with(*bound)?;
                    found.push((*id, ty.clone()));
                    ty
                }
            };
            if !self.meets(&given, *bound) {
                return None;
            }
        }
        let params = self.p.funcs[func].params.clone();
        let mut written = !generics.is_empty() && self.chance(30);
        let mut args = self.args(&params, &found, !generics.is_empty() && !written, d);
        self.arrange(&mut args, &params);
        let types: Vec<Type> = generics.iter().map(|(id, _)| found.iter().find(|(x, _)| x == id).expect("found").1.clone()).collect();
        let result = self.p.funcs[func].result.with(&found);
        let make = |written, args| Expr::new(Kind::Call { func, types: types.clone(), written, args }, result.clone());
        let call = make(written, args.clone());
        written |= own(&call) != Own::Fixed;
        // Such a result is expected without its `?`, and a lambda that gives it is looked at after that.
        let is_changed = matches!(ty, Type::Optional(_)) || self.base_of(ty) != *ty;
        written |= is_changed && matches!(self.p.funcs[func].result, Type::Param(_));
        debug_assert_eq!(result, *ty);
        Some(make(written, args))
    }

    /// Arguments for parameters. If the types have to be found from them, they have theirs by themselves.
    pub(crate) fn args(&mut self, params: &[Field], given: &[(Id, Type)], is_open: bool, d: u32) -> Vec<Arg> {
        let mut args = Vec::new();
        for (param, field) in params.iter().enumerate() {
            if field.default.is_some() && self.chance(50) {
                continue;
            }
            let ty = field.ty.with(given);
            let is_param = field.ty.any(&|t| matches!(t, Type::Param(id) if given.iter().any(|(x, _)| x == id)));
            let value = match &ty {
                Type::Func(from, to) => {
                    let value = self.lambda(from, to, d, false);
                    if is_param && is_open { self.with_types(value) } else { value }
                }
                _ if is_param && is_open => self.fixed_of(&ty, d),
                _ => self.expr(&ty, d),
            };
            args.push(Arg { param, named: false, value });
        }
        args
    }

    /// A lambda whose result has its type by itself.
    pub(crate) fn with_types(&mut self, mut e: Expr) -> Expr {
        if let Kind::Lambda(lambda) = &e.kind {
            let mut lambda = (**lambda).clone();
            lambda.body = match lambda.body {
                Body::Expr(body) => Body::Expr(self.alone(body)),
                Body::Block(mut block) => {
                    for stmt in &mut block {
                        match stmt {
                            Stmt::Return(Some(value)) => *value = self.fixed(value.clone()),
                            Stmt::Expr(Expr { kind: Kind::If(choice), .. }) => {
                                if let Some(Stmt::Return(Some(value))) = choice.then.last_mut() {
                                    *value = self.fixed(value.clone());
                                }
                            }
                            _ => {}
                        }
                    }
                    Body::Block(block)
                }
            };
            e.kind = Kind::Lambda(Rc::new(lambda));
        }
        e
    }

    pub(crate) fn meets(&self, ty: &Type, bound: Option<Bound>) -> bool {
        match bound {
            None => true,
            Some(Bound::Equatable) => self.is_equatable(ty),
            Some(Bound::Comparable) => self.is_comparable(ty),
            Some(Bound::Describable) => self.is_describable(ty),
            Some(Bound::Trait(of)) => self.p.impls.iter().any(|i| i.of == Bound::Trait(of) && i.ty == *ty),
        }
    }

    fn type_with(&mut self, bound: Option<Bound>) -> Option<Type> {
        if let Some(Bound::Trait(_)) = bound {
            let all: Vec<Type> = self.p.impls.iter().filter(|i| Some(i.of) == bound).map(|i| i.ty.clone()).collect();
            return (!all.is_empty()).then(|| self.rng.pick(&all).clone());
        }
        Some(self.matching_type(|g, t| g.meets(t, bound)))
    }

    /// A function or computed value of a type of the program that gives this type.
    fn method_of(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let mut fitting = Vec::new();
        for (func, f) in self.p.funcs.iter().enumerate() {
            if !matches!(f.mode, Mode::Plain | Mode::Computed | Mode::Static) || f.body.is_none() && !matches!(f.owner, Owner::Trait(_)) {
                continue;
            }
            match f.owner {
                Owner::Type(def) if self.p.types[def].members.contains(&func) => {
                    let mut found = Vec::new();
                    if unify(&f.result, ty, &self.p.types[def].params, &mut found) {
                        fitting.push((func, def, found, None));
                    }
                }
                Owner::Impl(i) if self.p.impls.get(i).is_some_and(|i| i.funcs.contains(&func)) && f.result == *ty => {
                    fitting.push((func, 0, Vec::new(), Some(self.p.impls[i].ty.clone())));
                }
                _ => {}
            }
        }
        if fitting.is_empty() {
            return None;
        }
        let (func, def, mut found, of) = self.rng.pick(&fitting).clone();
        let of = match of {
            Some(of) => of,
            None => {
                for id in self.p.types[def].params.clone() {
                    if !found.iter().any(|(x, _)| *x == id) {
                        let ty = self.plain_type();
                        found.push((id, ty));
                    }
                }
                let args = self.p.types[def].params.iter().map(|id| found.iter().find(|(x, _)| x == id).expect("found").1.clone());
                Type::Named(def, args.collect())
            }
        };
        let params = self.p.funcs[func].params.clone();
        let (mode, result) = (self.p.funcs[func].mode, self.p.funcs[func].result.with(&found));
        if mode == Mode::Static {
            let generics = self.p.types[def].params.clone();
            let is_open = !generics.is_empty() && self.chance(50);
            // The types can't be written, so they come from the arguments or the result.
            let of_result = self.p.funcs[func].result.clone();
            let says = |id: &Id| of_result.any(&|t| *t == Type::Param(*id)) && !matches!(of_result, Type::Param(_));
            if !is_open && !generics.iter().all(says) {
                return None;
            }
            let mut args = self.args(&params, &found, is_open, d);
            self.arrange(&mut args, &params);
            let call = Expr::new(Kind::TypeCall { of, func, args }, result);
            return (!is_open || own(&call) == Own::Fixed).then_some(call);
        }
        let on = boxed(self.alone_of(&of, d));
        if mode == Mode::Computed {
            return Some(Expr::new(Kind::Computed(on, func), result));
        }
        let mut args = self.args(&params, &found, false, d);
        self.arrange(&mut args, &params);
        Some(Expr::new(Kind::Method { on, func, args }, result))
    }

    /// A call of a function of the library on a value.
    pub(crate) fn lib(&mut self, on: Expr, name: &'static str, args: Vec<Expr>, ty: Type) -> Expr {
        let args = args.into_iter().map(|value| LibArg { label: None, value }).collect();
        Expr::new(Kind::Library { on: boxed(on), name, args: Some(args) }, ty)
    }

    /// A computed value of the library.
    pub(crate) fn lib_value(&mut self, on: Expr, name: &'static str, ty: Type) -> Expr {
        Expr::new(Kind::Library { on: boxed(on), name, args: None }, ty)
    }

    pub(crate) fn static_call(&mut self, of: Option<Type>, name: &'static str, args: Vec<Expr>, ty: Type) -> Expr {
        let args = args.into_iter().map(|value| LibArg { label: None, value }).collect();
        Expr::new(Kind::LibraryStatic { of, name, args }, ty)
    }

    /// Ways that only one kind of type has.
    fn special(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        match ty {
            Type::Bool => Some(self.bool_expr(d)),
            Type::Int(kind) => self.int_expr(*kind, d),
            Type::Float => self.float_expr(d),
            Type::Float32 | Type::Bytes => self.arithmetic(ty, d),
            Type::Dim(dim) => self.dim_expr(*dim, d),
            Type::Char => self.char_expr(d),
            Type::Str => self.text_expr(d),
            Type::Color => self.color_expr(d),
            Type::Optional(inner) => self.optional_expr(inner, ty, d),
            Type::List(item) => self.list_expr(item, ty, d),
            Type::Set(item) => self.set_expr(item, ty, d),
            Type::Map(key, value) => self.map_expr(key, value, ty, d),
            Type::Tuple(parts) => {
                let parts = parts.iter().map(|t| self.expr(t, d)).collect();
                Some(Expr::new(Kind::Tuple(parts), ty.clone()))
            }
            Type::Named(def, args) => self.named_expr(*def, args, ty, d),
            Type::Func(params, result) => Some(self.lambda(params, result, d, false)),
            _ => None,
        }
    }

    fn named_expr(&mut self, def: usize, args: &[Type], ty: &Type, d: u32) -> Option<Expr> {
        let given: Vec<_> = self.p.types[def].params.iter().copied().zip(args.iter().cloned()).collect();
        match self.p.types[def].shape.clone() {
            Shape::Struct(fields) => {
                if self.chance(30) && !fields.is_empty() {
                    let on = self.alone_of(ty, d);
                    let count = self.rng.below(fields.len().min(2)) + 1;
                    let mut which: Vec<usize> = (0..fields.len()).collect();
                    self.rng.shuffle(&mut which);
                    let changed =
                        which[..count].iter().map(|f| (*f, self.expr(&fields[*f].ty.with(&given), d))).collect();
                    return Some(Expr::new(Kind::With(boxed(on), changed), ty.clone()));
                }
                let mut args = self.args(&fields, &given, false, d);
                self.arrange(&mut args, &fields);
                Some(Expr::new(Kind::New(args), ty.clone()))
            }
            Shape::Enum(cases) => {
                if def == ORDER {
                    return Some(self.order_expr(d));
                }
                if def == RESULT && self.has.lambdas && self.chance(40) {
                    return self.result_expr(&args[0], &args[1], ty, d);
                }
                let case = self.rng.below(cases.len());
                let mut args = self.args(&cases[case].1, &given, false, d);
                self.arrange(&mut args, &cases[case].1);
                Some(Expr::new(Kind::Case { case, args, implied: self.chance(70) }, ty.clone()))
            }
            Shape::Refined(base, this, cond) => self.refined_expr(def, &base, this, &cond, ty, d),
        }
    }

    fn order_expr(&mut self, d: u32) -> Expr {
        let ty = Type::Named(ORDER, Vec::new());
        match self.rng.below(4) {
            0 => {
                let on = self.alone_of(&ty, d);
                self.lib_value(on, "reversed", ty)
            }
            1 => {
                let on = self.alone_of(&ty, d);
                let next = self.expr(&ty, d);
                self.lib(on, "then", vec![next], ty)
            }
            _ => {
                // Tuples and `float32` have no `compare` of their own.
                let of = self.matching_type(|g, t| {
                    g.is_comparable(t) && !matches!(t, Type::Tuple(_) | Type::Float32 | Type::Named(..))
                        && !matches!(t, Type::Int(k) if !matches!(k, IntKind::Int | IntKind::I64 | IntKind::U8))
                });
                let a = self.alone_of(&of, d);
                let b = self.expr(&of, d);
                self.lib(a, "compare", vec![b], ty)
            }
        }
    }

    fn result_expr(&mut self, ok: &Type, error: &Type, ty: &Type, d: u32) -> Option<Expr> {
        Some(match self.rng.below(3) {
            0 => {
                let from = self.near_type(1);
                let on = self.alone_of(&crate::program::result(from.clone(), error.clone()), d);
                let change = self.lambda(&[from], ok, d, true);
                self.lib(on, "map", vec![change], ty.clone())
            }
            1 => {
                let from = self.plain_type();
                let on = self.alone_of(&crate::program::result(ok.clone(), from.clone()), d);
                let change = self.lambda(&[from], error, d, true);
                self.lib(on, "map_error", vec![change], ty.clone())
            }
            _ => {
                let on = self.alone_of(&ok.clone().optional(), d);
                let error = self.fixed_of(error, d);
                self.lib(on, "ok_or", vec![error], ty.clone())
            }
        })
    }

    /// A value of a refinement type, for which the compiler can prove the condition.
    fn refined_expr(&mut self, def: usize, base: &Type, _this: Id, cond: &Expr, ty: &Type, d: u32) -> Option<Expr> {
        let bounds = bounds_of(cond);
        let whole = matches!(base, Type::Int(IntKind::Int));
        if let Some((low, high)) = bounds
            && whole
        {
            let int = |n: i128| Expr::int(n as i64);
            match self.rng.below(5) {
                0 if !self.is_hidden("clamp") => {
                    let value = self.fixed_of(&INT, d);
                    let clamped = self.static_call(None, "clamp", vec![value, int(low), int(high)], INT);
                    return Some(clamped.converted(ty.clone()));
                }
                1 if low <= 0 && high > 0 => {
                    let value = self.fixed_of(&INT, d);
                    let rest = Expr::binary(Op::Rem, value, int(high + 1));
                    let positive = self.lib(rest, "abs", Vec::new(), INT);
                    return Some(positive.converted(ty.clone()));
                }
                2 if low <= 0 && high >= 0 => {
                    let value = self.fixed_of(ty, d);
                    let by = i64::from(self.rng.below(5) as u8) + 1;
                    return Some(Expr::binary(Op::Div, value.converted(INT), Expr::int(by)).converted(ty.clone()));
                }
                3 => {
                    let all: Vec<Local> = self.locals_of(&INT).into_iter().filter(|l| !l.is_member && !l.is_var).collect();
                    if !all.is_empty() {
                        let x = self.rng.pick(&all).clone();
                        let x = || Expr::var(x.id, INT);
                        let test = Expr::new(
                            Kind::Both(
                                boxed(Expr::binary(Op::Ge, x(), int(low))),
                                boxed(Expr::binary(Op::Le, x(), int(high))),
                            ),
                            Type::Bool,
                        );
                        let other = self.simple(ty, 0)?;
                        let then = vec![Stmt::Expr(x().converted(ty.clone()))];
                        let choice = If { conds: vec![Cond::Test(test)], then, other: Some(vec![Stmt::Expr(other)]) };
                        return Some(Expr::new(Kind::If(Box::new(choice)), ty.clone()));
                    }
                }
                _ => {}
            }
        }
        let value = self.expr(base, d);
        let tested = Expr::new(Kind::Refine(def, boxed(value)), ty.clone().optional());
        let other = self.simple(ty, 0)?;
        Some(Expr::new(Kind::Default(boxed(tested), boxed(other)), ty.clone()))
    }

    /// A case of `Result`.
    pub(crate) fn result_case(&mut self, is_ok: bool, value: Expr, ty: &Type) -> Expr {
        let case = if is_ok { OK } else { ERROR };
        let args = vec![Arg { param: 0, named: false, value }];
        Expr::new(Kind::Case { case, args, implied: true }, ty.clone())
    }

    /// A case of `Order`.
    pub(crate) fn order_case(&mut self) -> Expr {
        let case = LESS + self.rng.below(3);
        Expr::new(Kind::Case { case, args: Vec::new(), implied: true }, Type::Named(ORDER, Vec::new()))
    }
}

/// The bounds of a condition `self >= a && self <= b`.
pub(crate) fn bounds_of(cond: &Expr) -> Option<(i128, i128)> {
    let Kind::Both(a, b) = &cond.kind else { return None };
    let number = |e: &Expr, sign: Op| match &e.kind {
        Kind::Binary(op, _, n) if *op == sign => match &n.kind {
            Kind::Lit(Value::Int(_, n), _) => Some(*n),
            _ => None,
        },
        _ => None,
    };
    Some((number(a, Op::Ge)?, number(b, Op::Le)?))
}
