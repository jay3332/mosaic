//! Traits with types and constants, the types that have them, and code for everything that does.
//!
//! Each trait has for each of its types a function that gives a value of it, so that code that knows only the trait always
//! finds one. A function of an implementation never calls one of the same implementation, and a default only those before it,
//! so nothing calls itself.

use std::rc::Rc;

use super::Gen;
use super::expr::{boxed, unify};
use super::own::{Own, own};
use crate::ast::*;
use crate::program::{LIBRARY, SELF, SELF_TYPE};

/// `Self`.
const THIS: Type = Type::Param(SELF_TYPE);

/// `on.Item`.
fn item_of(on: &Type, id: Id) -> Type {
    Type::Of(Rc::new(on.clone()), id)
}

fn plain(of: usize) -> Ask {
    Ask::plain(Bound::Trait(of))
}

/// The trait that is asked for first.
fn trait_in(asks: &[Ask]) -> Option<usize> {
    asks.iter().find_map(|ask| match ask.of {
        Bound::Trait(of) => Some(of),
        _ => None,
    })
}

// What is there.
impl Gen {
    /// The traits with types or constants that a type has, and whose functions it can call by now.
    fn traits_had(&self, ty: &Type) -> Vec<usize> {
        let is_unfinished = |of: usize| {
            self.unfinished.is_some_and(|i| {
                let i = &self.p.impls[i];
                i.of == Bound::Trait(of) && unify(&i.ty, ty, &i.params, &mut Vec::new())
            })
        };
        let all = self.families.iter().copied();
        all.filter(|of| self.p.has_trait(ty, *of) && !is_unfinished(*of))
            .collect()
    }

    /// The types without type arguments that have a trait by now, or one of those with types or constants.
    fn types_had(&self, of: Option<usize>) -> Vec<Type> {
        let mut found = Vec::new();
        for (at, i) in self.p.impls.iter().enumerate() {
            let is_asked = match i.of {
                Bound::Trait(t) => of.map_or_else(|| self.families.contains(&t), |of| of == t),
                _ => false,
            };
            let is_ready = self.unfinished != Some(at) && i.params.is_empty();
            if is_asked && is_ready && !found.contains(&i.ty) {
                found.push(i.ty.clone());
            }
        }
        found
    }

    /// The functions or constants with this result that a type has by its traits: those of values, or those of the type itself.
    /// Without any depth, only those whose arguments are easy to find.
    fn trait_funcs(&self, on: &Type, ty: &Type, d: u32, of_type: bool) -> Vec<usize> {
        let given = [(SELF_TYPE, on.clone())];
        let traits = self.traits_had(on).into_iter();
        let all = traits.flat_map(|of| self.p.traits[of].funcs.iter().copied());
        all.filter(|func| {
            let func = &self.p.funcs[*func];
            let is_kind = match func.mode {
                Mode::Plain => !of_type,
                Mode::Static | Mode::Const => of_type,
                _ => false,
            };
            is_kind
                && self.p.filled(&func.result, &given) == *ty
                && (d > 0
                    || !func
                        .params
                        .iter()
                        .any(|p| self.p.filled(&p.ty, &given).any(&Type::is_open)))
        })
        .collect()
    }

    /// Whether a type has everything that is asked for.
    fn has_asks(&self, ty: &Type, asks: &[Ask]) -> bool {
        asks.iter().all(|ask| {
            self.meets(ty, Some(ask.of))
                && ask.types.iter().all(|(id, known)| {
                    let item = self.p.settled(&item_of(ty, *id));
                    match known {
                        Known::Is(wanted) => item == self.p.settled(wanted),
                        Known::Has(more) => self.has_asks(&item, more),
                    }
                })
        })
    }

    /// The bounds with other types for the type parameters in them. What must be one that isn't known yet is left out, because
    /// it follows from the type with the bound.
    fn asks_with(&self, asks: &[Ask], given: &[(Id, Type)]) -> Vec<Ask> {
        let is_known = |known: &Known| match known {
            Known::Is(Type::Param(id)) => given.iter().any(|(x, _)| x == id),
            _ => true,
        };
        let with = |known: &Known| match known {
            Known::Is(ty) => Known::Is(self.p.filled(ty, given)),
            Known::Has(more) => Known::Has(self.asks_with(more, given)),
        };
        let one = |ask: &Ask| {
            let types = ask.types.iter().filter(|(_, known)| is_known(known));
            Ask {
                of: ask.of,
                types: types.map(|(id, known)| (*id, with(known))).collect(),
            }
        };
        asks.iter().map(one).collect()
    }

    /// Whether the types that were found for type parameters have what those ask for.
    pub(super) fn may_stand(&self, found: &[(Id, Type)]) -> bool {
        found.iter().all(|(id, ty)| {
            let asks = self.asks_with(&self.p.asked(*id), found);
            self.has_asks(ty, &asks)
        })
    }

    /// Some type with these bounds, in which `given` stands for type parameters.
    pub(crate) fn type_that_has(
        &mut self,
        asks: &[Ask],
        given: &[(Id, Type)],
        depth: u32,
    ) -> Option<Type> {
        let asks = self.asks_with(asks, given);
        let Some(of) = trait_in(&asks) else {
            let ty = self.matching_type(|g, t| g.has_asks(t, &asks));
            return self.has_asks(&ty, &asks).then_some(ty);
        };
        let mut all = self.open_types.clone();
        all.extend(self.types_had(Some(of)));
        if depth > 0 && self.chance(50) {
            let generic: Vec<(Type, Vec<Id>)> = (self.p.impls.iter().enumerate())
                .filter(|(at, i)| {
                    let is_ready = self.unfinished != Some(*at);
                    is_ready && i.of == Bound::Trait(of) && !i.params.is_empty()
                })
                .map(|(_, i)| (i.ty.clone(), i.params.clone()))
                .collect();
            for (ty, params) in generic {
                let mut found = Vec::new();
                for id in params {
                    let asks = self.p.asked(id);
                    let ty = self.type_that_has(&asks, &found, depth - 1)?;
                    found.push((id, ty));
                }
                all.push(self.p.filled(&ty, &found));
            }
        }
        all.retain(|ty| self.has_asks(ty, &asks));
        (!all.is_empty()).then(|| self.rng.pick(&all).clone())
    }

    /// Types for all type parameters of a function, some of which may be known already.
    pub(crate) fn instance(
        &mut self,
        func: usize,
        found: &[(Id, Type)],
    ) -> Option<Vec<(Id, Type)>> {
        let generics = self.p.funcs[func].generics.iter();
        let ids: Vec<Id> = generics.map(|(id, _)| *id).collect();
        (0..4).find_map(|_| self.some_instance(&ids, found.to_vec()))
    }

    fn some_instance(&mut self, ids: &[Id], mut found: Vec<(Id, Type)>) -> Option<Vec<(Id, Type)>> {
        for id in ids {
            if self.p.is_pinned(*id) {
                continue;
            }
            let asks = self.p.asked(*id);
            let known = found.iter().find(|(x, _)| x == id);
            let ty = match known.map(|(_, ty)| ty.clone()) {
                Some(ty) => ty,
                None => {
                    let ty = if asks.is_empty() {
                        self.plain_type()
                    } else {
                        self.type_that_has(&asks, &found, 1)?
                    };
                    found.push((*id, ty.clone()));
                    ty
                }
            };
            for (name, known) in asks.iter().flat_map(|ask| &ask.types) {
                if let Known::Is(Type::Param(of)) = known
                    && !found.iter().any(|(x, _)| x == of)
                {
                    found.push((*of, self.p.settled(&item_of(&ty, *name))));
                }
            }
        }
        let fits = |id: &Id| {
            let ty = found.iter().find(|(x, _)| x == id);
            let asks = self.asks_with(&self.p.asked(*id), &found);
            ty.is_some_and(|(_, ty)| self.has_asks(ty, &asks))
        };
        ids.iter().all(fits).then_some(found)
    }
}

// Code that uses it.
impl Gen {
    /// A type that only the code around knows, or one that is made of it, of which there is a value here.
    pub(crate) fn open_type(&mut self) -> Type {
        let mut all = self.open_types.clone();
        for on in self.open_types.clone() {
            for of in self.traits_had(&on) {
                let types = self.p.traits[of].types.iter();
                all.extend(types.map(|(id, _)| self.p.settled(&item_of(&on, *id))));
            }
        }
        for _ in 0..4 {
            if all.is_empty() {
                break;
            }
            let ty = self.rng.pick(&all).clone();
            let ty = match self.rng.below(8) {
                0 => ty.list(),
                1 if self.has.optionals && !matches!(ty, Type::Optional(_)) => ty.optional(),
                _ => ty,
            };
            if self.simple(&ty, 1).is_some() {
                return ty;
            }
        }
        INT
    }

    /// As `matching_type`, but in generic code often one that only this code knows.
    pub(crate) fn matching_open(&mut self, test: impl Fn(&Self, &Type) -> bool) -> Type {
        if !self.open_types.is_empty() && self.chance(65) {
            for _ in 0..4 {
                let ty = self.open_type();
                if test(self, &ty) {
                    return ty;
                }
            }
        }
        self.matching_type(test)
    }

    /// Something with this type that a trait gives: a call of one of its functions, one of its constants, or a call of a function
    /// for all types with it.
    pub(crate) fn by_trait(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        if self.families.is_empty() {
            return None;
        }
        if d > 0 && !self.open_funcs.is_empty() && self.chance(35) {
            for _ in 0..3 {
                let Some((func, found)) = self.some_open_func() else {
                    continue;
                };
                if self.p.filled(&self.p.funcs[func].result, &found) == *ty {
                    return self.call(func, found, ty, d);
                }
            }
        }
        // Values in scope and their fields.
        let mut values = Vec::new();
        for local in self.locals() {
            if self.lambdas > 0 && local.is_var && !local.is_member {
                continue;
            }
            let e = self.read(local);
            if let Type::Named(def, args) = &e.ty
                && let Shape::Struct(fields) = &self.p.types[*def].shape
            {
                let params = self.p.types[*def].params.iter().copied();
                let given: Vec<_> = params.zip(args.iter().cloned()).collect();
                values.extend(fields.iter().enumerate().map(|(i, field)| {
                    let ty = self.p.filled(&field.ty, &given);
                    Expr::new(Kind::Field(boxed(e.clone()), i), ty)
                }));
            }
            values.push(e);
        }
        let mut all: Vec<(Option<Expr>, Type, usize)> = Vec::new();
        for e in values {
            let funcs = self.trait_funcs(&e.ty, ty, d, false).into_iter();
            all.extend(funcs.map(|func| (Some(e.clone()), e.ty.clone(), func)));
        }
        let mut types = self.open_types.clone();
        types.extend(self.types_had(None));
        for on in types {
            let mut funcs = self.trait_funcs(&on, ty, d, true);
            if d > 0 && !on.is_open() {
                funcs.extend(self.trait_funcs(&on, ty, d, false));
            }
            all.extend(funcs.into_iter().map(|func| (None, on.clone(), func)));
        }
        if all.is_empty() {
            return None;
        }
        let (value, of, func) = self.rng.pick(&all).clone();
        let params = self.p.funcs[func].params.clone();
        let mut args = self.args(&params, &[(SELF_TYPE, of.clone())], false, d);
        self.arrange(&mut args, &params);
        let kind = if self.p.funcs[func].mode == Mode::Plain {
            let on = match value {
                Some(value) => value,
                None => self.fixed_of(&of, d.saturating_sub(1)),
            };
            let on = boxed(on);
            Kind::Method { on, func, args }
        } else {
            Kind::TypeCall { of, func, args }
        };
        Some(Expr::new(kind, ty.clone()))
    }

    /// A function for all types with a trait, and types for it.
    fn some_open_func(&mut self) -> Option<(usize, Vec<(Id, Type)>)> {
        if self.open_funcs.is_empty() {
            return None;
        }
        let func = *self.rng.pick(&self.open_funcs);
        if self.p.funcs[func].needs.is_some() && !self.effects {
            return None;
        }
        let found = self.instance(func, &[])?;
        Some((func, found))
    }

    /// Calls a function for all types with a trait, and mostly prints what it gives.
    pub(crate) fn use_open(&mut self, d: u32) -> Option<Stmt> {
        let (func, found) = self.some_open_func()?;
        let ty = self.p.filled(&self.p.funcs[func].result, &found);
        let call = self.call(func, found, &ty, d)?;
        let is_shown = self.is_describable(&ty) || self.is_codable(&ty);
        if self.effects && is_shown && self.chance(75) {
            let call = self.alone(call);
            return Some(Stmt::Print(self.shown(call)));
        }
        let id = self.name();
        let written = own(&call) != Own::Fixed || self.chance(25);
        self.bind(id, ty.clone(), false);
        Some(Stmt::Let {
            mutable: false,
            pat: Pat::Name(id),
            ty: written.then_some(ty),
            value: call,
            other: None,
        })
    }

    /// Calls a function of a trait that changes a value.
    pub(crate) fn mutate_by_trait(&mut self, d: u32) -> Option<Stmt> {
        let traits = self.families.iter().copied();
        let funcs = traits.flat_map(|of| self.p.traits[of].funcs.iter().map(move |f| (of, *f)));
        let funcs = funcs.filter(|(_, func)| self.p.funcs[*func].mode == Mode::Mutating);
        let funcs: Vec<(usize, usize)> = funcs.collect();
        if funcs.is_empty() {
            return None;
        }
        let (of, func) = *self.rng.pick(&funcs);
        let on = self.place(d, &|g, ty| g.traits_had(ty).contains(&of), false)?;
        let given = [(SELF_TYPE, on.ty.clone())];
        let params = self.p.funcs[func].params.clone();
        let mut args = self.args_around(Vec::new(), &params, &given, false, d);
        self.arrange(&mut args, &params);
        let result = self.p.filled(&self.p.funcs[func].result, &given);
        let into = (result != Type::Void && self.chance(60)).then(|| (self.name(), result));
        if let Some((id, ty)) = &into {
            self.bind(*id, ty.clone(), false);
        }
        Some(Stmt::MutateOwn {
            on,
            func,
            args,
            into,
        })
    }
}

// Constants.
impl Gen {
    /// Reads of constants that a type has by its traits, apart from those of `of` from the position `before` on.
    fn consts_of(&self, on: &Type, of: usize, before: usize) -> Vec<Expr> {
        let given = [(SELF_TYPE, on.clone())];
        let mut found = Vec::new();
        for t in self.families.iter().copied() {
            if !self.p.has_trait(on, t) {
                continue;
            }
            for (at, func) in self.p.traits[t].funcs.iter().copied().enumerate() {
                if self.p.funcs[func].mode == Mode::Const && (t != of || at < before) {
                    let kind = Kind::TypeCall {
                        of: on.clone(),
                        func,
                        args: Vec::new(),
                    };
                    let ty = self.p.filled(&self.p.funcs[func].result, &given);
                    found.push(Expr::new(kind, ty));
                }
            }
        }
        found
    }

    /// The value of a constant with a type that every type can have. It stays small, whatever the others are.
    fn small_const(&mut self, ty: &Type, reads: &[Expr]) -> Expr {
        let is_text = *ty == Type::Str;
        let fits = |e: &&Expr| e.ty == INT || is_text && e.ty == Type::Str;
        let reads: Vec<Expr> = reads.iter().filter(fits).cloned().collect();
        let read = (!reads.is_empty() && self.chance(65)).then(|| self.rng.pick(&reads).clone());
        let n = Expr::int(self.rng.range(-9, 9));
        match read {
            None if is_text => Expr::text(&self.text()),
            None => n,
            Some(read) if is_text => {
                let text = *self.rng.pick(&["a", "of ", "<", "k="]);
                let pieces = vec![Piece::Text(text.into()), Piece::Value(read)];
                Expr::new(Kind::Interpolation(pieces), Type::Str)
            }
            Some(read) if self.chance(50) => {
                let by = Expr::int(self.rng.range(2, 3));
                Expr::binary(Op::Add, Expr::binary(Op::Mul, read, by), n)
            }
            Some(read) => {
                let other = self.rng.pick(&reads).clone();
                Expr::binary(Op::Add, read, other)
            }
        }
    }

    /// A value of this type that is made of constants.
    fn of_consts(&mut self, ty: &Type, reads: &[Expr]) -> Option<Expr> {
        if !ty.any(&Type::is_open) {
            return self.simple(ty, 1);
        }
        let fitting: Vec<Expr> = reads.iter().filter(|e| e.ty == *ty).cloned().collect();
        if !fitting.is_empty() {
            return Some(self.rng.pick(&fitting).clone());
        }
        let kind = match ty {
            Type::Tuple(parts) => {
                let parts = parts.iter().map(|ty| self.of_consts(ty, reads));
                Kind::Tuple(parts.collect::<Option<_>>()?)
            }
            Type::List(item) => Kind::List(vec![self.of_consts(item, reads)?]),
            Type::Named(def, args) => {
                let of = &self.p.types[*def];
                let params = of.params.iter().copied();
                let given: Vec<_> = params.zip(args.iter().cloned()).collect();
                let Shape::Struct(fields) = of.shape.clone() else {
                    return None;
                };
                let mut args = Vec::new();
                for (param, field) in fields.iter().enumerate() {
                    let ty = self.p.filled(&field.ty, &given);
                    args.push(Arg {
                        param,
                        named: false,
                        value: self.of_consts(&ty, reads)?,
                    });
                }
                Kind::New(args)
            }
            _ => return None,
        };
        Some(Expr::new(kind, ty.clone()))
    }

    fn const_func(&mut self, name: Id, owner: Owner, result: Type, value: Option<Expr>) -> usize {
        self.add_func(Func {
            name,
            owner,
            mode: Mode::Const,
            generics: Vec::new(),
            params: Vec::new(),
            result,
            needs: None,
            this: SELF,
            body: value.map(Body::Expr),
        })
    }
}

// Declarations.
impl Gen {
    /// A trait with types and constants, sometimes with another one above it, types that have them, and functions for all of
    /// these.
    pub(crate) fn add_family(&mut self) {
        let only_structs = self.chance(35);
        let mut types: Vec<Type> = (LIBRARY..self.p.types.len())
            .filter(|def| {
                let def = &self.p.types[*def];
                def.params.is_empty()
                    && match def.shape {
                        Shape::Struct(_) => true,
                        Shape::Enum(_) => !only_structs,
                        Shape::Refined(..) => false,
                    }
            })
            .map(|def| Type::Named(def, Vec::new()))
            .collect();
        while types.len() < 2 {
            types.push(self.small_struct());
        }
        if !only_structs {
            types.extend([INT, Type::Str]);
        }
        self.rng.shuffle(&mut types);
        types.truncate(self.rng.below(2) + 2);
        let of = self.open_trait(Vec::new(), only_structs);
        for ty in &types {
            self.give(of, ty.clone(), Vec::new());
        }
        let pair = self.chance(65).then(|| self.pair(of));
        if self.chance(50) {
            self.add_cache(of);
        }
        for _ in 0..self.rng.below(3) + 1 {
            self.add_open_func(of);
        }
        if self.chance(50) {
            return;
        }
        // One that asks for the first.
        let mut above = plain(of);
        let first = self.p.traits[of].types.first().map(|(id, _)| *id);
        if let Some(id) = first
            && self.chance(35)
        {
            let ty = self.p.settled(&item_of(&types[0], id));
            above.types.push((id, Known::Is(ty)));
        }
        let asks = vec![above];
        types.retain(|ty| self.has_asks(ty, &asks));
        let is_plain = asks[0].types.is_empty();
        let lower = self.open_trait(asks, only_structs);
        for ty in types {
            self.give(lower, ty, Vec::new());
        }
        if let (Some(def), true) = (pair, is_plain) {
            self.give_pair(lower, def);
        }
        for _ in 0..self.rng.below(2) + 1 {
            self.add_open_func(lower);
        }
    }

    fn small_struct(&mut self) -> Type {
        let name = self.upper_name();
        let mut fields = Vec::new();
        for _ in 0..self.rng.below(2) + 1 {
            let ty = self.random_type(1);
            fields.push(self.field(ty));
        }
        Type::Named(
            self.new_type(name, Vec::new(), Shape::Struct(fields)),
            Vec::new(),
        )
    }

    /// `struct Pair<A: T, B: T> { a: A, b: B }`, which has the trait, too.
    fn pair(&mut self, of: usize) -> usize {
        let (name, a, b) = (self.upper_name(), self.upper_name(), self.upper_name());
        for id in [a, b] {
            self.p.asks.push((id, vec![plain(of)]));
        }
        let fields = vec![self.field(Type::Param(a)), self.field(Type::Param(b))];
        let def = self.new_type(name, vec![a, b], Shape::Struct(fields));
        self.give_pair(of, def);
        def
    }

    /// `extend<A: T, B: T> Pair<A, B>: T { … }`.
    fn give_pair(&mut self, of: usize, def: usize) {
        let params = vec![self.upper_name(), self.upper_name()];
        for id in &params {
            self.p.asks.push((*id, vec![plain(of)]));
        }
        let args = params.iter().map(|id| Type::Param(*id)).collect();
        self.give(of, Type::Named(def, args), params);
    }

    /// `struct Cache<S: T> { source: S, one: S.Item?, seen: List<S.Item> = [] }`, with functions.
    fn add_cache(&mut self, of: usize) {
        let (name, s) = (self.upper_name(), self.upper_name());
        self.p.asks.push((s, vec![plain(of)]));
        let open = Type::Param(s);
        let mut fields = vec![self.field(open.clone())];
        for (id, _) in self.p.traits[of].types.clone() {
            let ty = item_of(&open, id);
            if self.has.optionals && self.chance(60) {
                fields.push(self.field(ty.clone().optional()));
            }
            let mut seen = self.field(ty.list());
            if self.chance(50) {
                seen.default = Some(Expr::new(Kind::List(Vec::new()), seen.ty.clone()));
            }
            fields.push(seen);
        }
        let def = self.new_type(name, vec![s], Shape::Struct(fields));
        let this = Type::Named(def, vec![open.clone()]);
        for _ in 0..self.rng.below(2) + 1 {
            let (mode, result) = match self.rng.below(4) {
                0 => (Mode::Computed, INT),
                1 => (Mode::Mutating, Type::Void),
                2 => (Mode::Plain, open.clone()),
                _ => (Mode::Plain, self.random_type(1)),
            };
            let types = std::mem::replace(&mut self.open_types, vec![open.clone()]);
            let this = Some(this.clone());
            let owner = Owner::Type(def);
            let func = self.func(owner, mode, Vec::new(), Vec::new(), result, this, None);
            self.open_types = types;
            self.p.types[def].members.push(func);
        }
    }

    /// Bounds for a type of a trait: none, one of the library, or another trait with types.
    fn item_asks(&mut self) -> Vec<Ask> {
        let had: Vec<usize> = (self.families.iter().copied())
            .filter(|of| !self.types_had(Some(*of)).is_empty())
            .collect();
        let bound = match self.rng.below(if had.is_empty() { 9 } else { 13 }) {
            0 | 1 => Bound::Describable,
            2 | 3 => Bound::Hashable,
            4 => Bound::Equatable,
            5 => Bound::Comparable,
            6..9 => return Vec::new(),
            _ => Bound::Trait(*self.rng.pick(&had)),
        };
        vec![Ask::plain(bound)]
    }

    /// A type without type parameters for a type of a trait.
    fn item_type_with(&mut self, asks: &[Ask]) -> Type {
        // `Other.Item`.
        let mut others = Vec::new();
        for ty in self.types_had(None) {
            for of in self.traits_had(&ty) {
                let types = self.p.traits[of].types.iter();
                others.extend(types.map(|(id, _)| item_of(&ty, *id)));
            }
        }
        others.retain(|ty| self.has_asks(&self.p.settled(ty), asks));
        if !others.is_empty() && self.chance(20) {
            return self.rng.pick(&others).clone();
        }
        let mut last = INT;
        for _ in 0..12 {
            let ty = if trait_in(asks).is_some() {
                let Some(ty) = self.type_that_has(asks, &[], 1) else {
                    break;
                };
                ty
            } else {
                self.random_type(1)
            };
            // Functions that give an `Item?` would give an optional of an optional.
            let is_fine = !matches!(ty, Type::Optional(_)) || self.set.nested;
            let is_shown = self.is_describable(&ty) || self.is_codable(&ty) || self.chance(20);
            if is_fine && self.has_asks(&ty, asks) {
                if is_shown {
                    return ty;
                }
                last = ty;
            }
        }
        last
    }

    /// A trait with types, constants and functions.
    fn open_trait(&mut self, above: Vec<Ask>, only_structs: bool) -> usize {
        let name = self.upper_name();
        let of = self.p.traits.len();
        let count = if above.is_empty() {
            self.rng.weighted([0, 5, 3, 1])
        } else {
            self.rng.below(2)
        };
        let (mut types, mut defaults) = (Vec::new(), Vec::new());
        for _ in 0..count {
            let (id, asks) = (self.upper_name(), self.item_asks());
            if self.chance(25) {
                let ty = if asks.is_empty() && self.chance(50) {
                    THIS
                } else {
                    self.item_type_with(&asks)
                };
                defaults.push((id, ty));
            }
            types.push((id, asks));
        }
        self.p.traits.push(Trait {
            name,
            above,
            types: types.clone(),
            defaults,
            funcs: Vec::new(),
        });
        self.p.items.push(Item::Trait(of));
        self.families.push(of);
        self.p.asks.push((SELF_TYPE, vec![plain(of)]));
        let items: Vec<Type> = types.iter().map(|(id, _)| item_of(&THIS, *id)).collect();
        for item in &items {
            let params = if self.chance(60) {
                vec![self.field(INT)]
            } else {
                Vec::new()
            };
            self.trait_member(of, Mode::Plain, params, item.clone(), false);
        }
        for _ in 0..self.rng.below(3) + usize::from(count == 0) {
            let ty = match self.rng.below(6) {
                0..3 => INT,
                3 => Type::Str,
                4 if !items.is_empty() => self.rng.pick(&items).clone(),
                _ => THIS,
            };
            let is_small = !ty.is_open();
            let reads = self.consts_of(&THIS, of, usize::MAX);
            let value = (is_small && self.chance(50)).then(|| self.small_const(&ty, &reads));
            let name = self.name();
            let func = self.const_func(name, Owner::Trait(of), ty, value);
            self.p.traits[of].funcs.push(func);
        }
        for _ in 0..self.rng.below(3) + 1 {
            self.trait_func_of(of, &items, only_structs);
        }
        self.p.asks.retain(|(id, _)| *id != SELF_TYPE);
        of
    }

    /// A function of a trait that takes or gives its types.
    fn trait_func_of(&mut self, of: usize, items: &[Type], only_structs: bool) {
        let item = |g: &mut Self| {
            if items.is_empty() {
                THIS
            } else {
                g.rng.pick(items).clone()
            }
        };
        let plain = [INT, Type::Str, Type::Bool];
        let (mut mode, mut params, mut can_default) = (Mode::Plain, Vec::new(), true);
        let result = match self.rng.below(if only_structs { 9 } else { 7 }) {
            0 | 1 => {
                let ty = item(self);
                params.push(self.field(ty));
                self.rng.pick(&plain).clone()
            }
            2 => {
                mode = Mode::Static;
                can_default = false;
                params.push(self.field(INT));
                if self.chance(50) { THIS } else { item(self) }
            }
            3 => match (item(self), self.rng.below(3)) {
                (ty, 0) if self.has.optionals => ty.optional(),
                (ty, 1) if self.has.tuples => Type::Tuple(vec![ty, INT]),
                (ty, _) => ty.list(),
            },
            4 => {
                params.push(self.field(THIS));
                if self.chance(50) { THIS } else { Type::Bool }
            }
            5 | 6 => {
                let ty = item(self);
                params.push(self.field(ty));
                item(self)
            }
            _ => {
                mode = Mode::Mutating;
                let ty = item(self);
                params.push(self.field(ty));
                if self.chance(50) {
                    Type::Void
                } else {
                    item(self)
                }
            }
        };
        self.trait_member(of, mode, params, result, can_default);
    }

    /// Adds a function to a trait, sometimes with a body.
    fn trait_member(
        &mut self,
        of: usize,
        mode: Mode,
        params: Vec<Field>,
        result: Type,
        can_default: bool,
    ) {
        let owner = Owner::Trait(of);
        let func = if can_default && self.chance(45) {
            let types = std::mem::replace(&mut self.open_types, vec![THIS]);
            let func = self.func(owner, mode, Vec::new(), params, result, Some(THIS), None);
            self.open_types = types;
            func
        } else {
            let name = self.name();
            self.add_func(Func {
                name,
                owner,
                mode,
                generics: Vec::new(),
                params,
                result,
                needs: None,
                this: SELF,
                body: None,
            })
        };
        self.p.traits[of].funcs.push(func);
    }

    /// `extend<params> ty: T { … }`.
    fn give(&mut self, of: usize, ty: Type, params: Vec<Id>) {
        let open: Vec<Type> = params.iter().map(|id| Type::Param(*id)).collect();
        let this = [(SELF_TYPE, ty.clone())];
        let Trait {
            types,
            defaults,
            funcs,
            ..
        } = self.p.traits[of].clone();
        let mut given = Vec::new();
        for (id, asks) in &types {
            let default = defaults.iter().find(|(name, _)| name == id);
            let item = match default {
                // Nothing gives an `A` or a `B` for a `Pair<A, B>` where there is no value.
                Some((_, default)) if (open.is_empty() || *default != THIS) && self.chance(50) => {
                    default.with(&this)
                }
                _ if open.is_empty() => self.item_type_with(asks),
                _ => {
                    let mut all: Vec<Type> = open.iter().map(|on| item_of(on, *id)).collect();
                    all.push(all[0].clone().list());
                    all.push(self.item_type_with(asks));
                    if self.has.tuples {
                        all.push(Type::Tuple(all[..open.len()].to_vec()));
                    }
                    all.retain(|ty| self.has_asks(ty, asks));
                    self.rng.pick(&all).clone()
                }
            };
            given.push((*id, item));
        }
        let at = self.p.impls.len();
        self.p.impls.push(Impl {
            of: Bound::Trait(of),
            ty: ty.clone(),
            params,
            types: given,
            funcs: Vec::new(),
        });
        self.p.items.push(Item::Impl(at));
        self.unfinished = Some(at);
        let saved = std::mem::replace(&mut self.open_types, open.clone());
        for (place, func) in funcs.into_iter().enumerate() {
            let wanted = self.p.funcs[func].clone();
            if wanted.body.is_some() && self.chance(55) {
                continue;
            }
            let result = self.p.filled(&wanted.result, &this);
            let owner = Owner::Impl(at);
            let own = if wanted.mode == Mode::Const {
                // `Self.k` for those before it, and `A.k` for all.
                let mut reads = Vec::new();
                for on in &open {
                    reads.extend(self.consts_of(on, of, usize::MAX));
                }
                let value = if self.p.settled(&result) == INT && wanted.result.is_open() {
                    // Others are worked out from it, which have to fit into an `int`.
                    self.small_const(&INT, &[])
                } else if wanted.result.is_open() {
                    let value = self.of_consts(&result, &reads);
                    value.unwrap_or_else(|| self.leaf(&result))
                } else {
                    reads.extend(self.own_consts(of, place));
                    self.small_const(&result, &reads)
                };
                self.const_func(wanted.name, owner, result, Some(value))
            } else {
                let params = wanted.params.iter().map(|param| Field {
                    ty: self.p.filled(&param.ty, &this),
                    ..param.clone()
                });
                let params = params.collect();
                let this = Some(ty.clone());
                let func = self.func(owner, wanted.mode, Vec::new(), params, result, this, None);
                self.p.funcs[func].name = wanted.name;
                func
            };
            // The signature can say it with the names of the trait, too.
            if self.chance(50) {
                self.p.funcs[own].result = wanted.result;
                self.p.funcs[own].params = wanted.params;
            }
            self.p.impls[at].funcs.push(own);
        }
        self.open_types = saved;
        self.unfinished = None;
        self.learn();
    }

    /// `Self.k` in an implementation, for the numbers and texts of its trait before a position and of those above.
    fn own_consts(&mut self, of: usize, before: usize) -> Vec<Expr> {
        self.p.asks.push((SELF_TYPE, vec![plain(of)]));
        let reads = self.consts_of(&THIS, of, before);
        self.p.asks.pop();
        reads
    }

    /// A function for all types with a trait.
    fn add_open_func(&mut self, of: usize) {
        let s = self.upper_name();
        let open = Type::Param(s);
        let item = {
            let types = &self.p.traits[of].types;
            (!types.is_empty()).then(|| self.rng.pick(types).0)
        };
        let some = self.type_that_has(&[plain(of)], &[], 0);
        let Some(some) = some else {
            return;
        };
        let has_item = u32::from(item.is_some());
        let of_type: Vec<usize> = (self.p.traits[of].funcs.iter().copied())
            .filter(|func| matches!(self.p.funcs[*func].mode, Mode::Static | Mode::Const))
            .collect();
        let way = self.rng.weighted([
            5,
            u32::from(!of_type.is_empty()) * 4,
            has_item * 3,
            has_item * 3,
            has_item * 3,
            has_item * 3,
            2,
        ]);
        let mut asks = vec![plain(of)];
        let mut before = None;
        let mut behind = None;
        let id = item.unwrap_or(s);
        let its = self.p.settled(&item_of(&some, id));
        match way {
            2 => asks[0].types.push((id, Known::Is(its))),
            3 => {
                if let Some(bound) = self.bound_of(&its, None) {
                    let more = vec![Ask::plain(bound)];
                    asks[0].types.push((id, Known::Has(more)));
                }
            }
            4 => {
                let mut same = plain(of);
                same.types.push((id, Known::Is(item_of(&open, id))));
                let b = self.upper_name();
                self.p.asks.push((b, vec![same]));
                behind = Some(b);
            }
            5 => {
                // `<K, S: T<Item = K>>`. `K` has the bounds that the type has in the trait.
                let k = self.upper_name();
                let types = self.p.traits[of].types.iter();
                let mut bounds = types
                    .filter(|(x, _)| *x == id)
                    .map(|(_, asks)| asks.clone());
                let bounds = bounds.next().unwrap_or_default();
                if !bounds.is_empty() {
                    self.p.asks.push((k, bounds));
                }
                asks[0].types.push((id, Known::Is(Type::Param(k))));
                before = Some(k);
            }
            6 => {
                if let Some(bound) = self.bound_of(&some, Some(of)) {
                    asks.push(Ask::plain(bound));
                }
            }
            _ => {}
        }
        self.p.asks.push((s, asks));
        let ids = before.into_iter().chain([s]).chain(behind);
        let generics: Vec<(Id, Option<Bound>)> = ids
            .map(|id| (id, self.p.asked(id).first().map(|ask| ask.of)))
            .collect();

        let mut params = Vec::new();
        let its = item.map(|id| item_of(&open, id));
        if way != 1 {
            params.push(self.field(open.clone()));
            params.extend(behind.map(|b| self.field(Type::Param(b))));
            for _ in 0..self.rng.below(3) {
                let ty = match (&its, self.rng.below(6)) {
                    (Some(its), 0..2) => its.clone(),
                    (Some(its), 2) => its.clone().list(),
                    (Some(its), 3) if self.has.lambdas => {
                        Type::Func(vec![its.clone()], Rc::new(INT))
                    }
                    (_, 4) => INT,
                    _ => self.random_type(1),
                };
                params.push(self.field(ty));
            }
        }
        let member = (way == 1).then(|| *self.rng.pick(&of_type));
        let result = match (member, &its) {
            (Some(func), _) => {
                let result = self.p.funcs[func].result.clone();
                result.with(&[(SELF_TYPE, open.clone())])
            }
            (_, Some(its)) if self.chance(65) => match self.rng.below(5) {
                0 => its.clone().list(),
                1 if self.has.optionals => its.clone().optional(),
                _ => its.clone(),
            },
            _ => match self.rng.below(5) {
                0 => open.clone(),
                1 => INT,
                2 => Type::Bool,
                3 => Type::Str,
                _ => self.random_type(1),
            },
        };
        // The code is written with what is known of the types, and the signature can keep their names.
        let settled = params.iter().map(|param| Field {
            ty: self.p.settled(&param.ty),
            ..param.clone()
        });
        let settled: Vec<Field> = settled.collect();
        let known = self.p.settled(&result);
        let needs = (member.is_none() && self.chance(25)).then(|| self.trace_needs());
        let mut types: Vec<Type> = generics.iter().map(|(id, _)| Type::Param(*id)).collect();
        let more = its.map(|its| self.p.settled(&its));
        types.extend(more.filter(|ty| ty.is_open() && !self.traits_had(ty).is_empty()));
        let saved = std::mem::replace(&mut self.open_types, types);
        let mode = Mode::Plain;
        let owner = Owner::Module;
        let func = self.func(owner, mode, generics, settled, known.clone(), None, needs);
        self.open_types = saved;
        if let (Some(member), false) = (member, known.any(&Type::is_open)) {
            // Otherwise nothing might use the type parameter.
            let args = (0..self.p.funcs[member].params.len()).map(|param| Arg {
                param,
                named: false,
                value: Expr::int(self.rng.range(-3, 9)),
            });
            let kind = Kind::TypeCall {
                of: open,
                func: member,
                args: args.collect(),
            };
            self.p.funcs[func].body = Some(Body::Expr(Expr::new(kind, known)));
        }
        if self.chance(50) {
            self.p.funcs[func].result = result;
            self.p.funcs[func].params = params;
        }
        self.p.items.push(Item::Func(func));
        self.fix_needs(func);
        self.learn();
        self.open_funcs.push(func);
        self.callable.push(func);
    }

    /// A bound that a type has, for a type parameter that this type is to be possible for.
    fn bound_of(&mut self, ty: &Type, but: Option<usize>) -> Option<Bound> {
        let mut all = vec![
            Bound::Equatable,
            Bound::Hashable,
            Bound::Comparable,
            Bound::Describable,
        ];
        let above = but.map(|of| self.p.known_above(of)).unwrap_or_default();
        let others = self.families.iter().copied();
        let others = others.filter(|of| Some(*of) != but && !above.contains(of));
        all.extend(others.map(Bound::Trait));
        all.retain(|bound| self.meets(ty, Some(*bound)));
        (!all.is_empty()).then(|| *self.rng.pick(&all))
    }
}
