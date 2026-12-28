//! Parts of lists, and calls that lend a place.

use super::Gen;
use super::expr::*;
use super::own::*;
use crate::ast::*;
use crate::value::Value;

impl Gen {
    /// `a..<b` or `a..b` between `[ ]`, and how many positions that are.
    pub(super) fn part_range(&mut self) -> (Expr, usize) {
        let from = self.rng.range(0, 1);
        let count = self.rng.range(0, 2);
        let closed = count > 0 && self.chance(40);
        let to = from + count - i64::from(closed);
        let ends = (boxed(Expr::int(from)), boxed(Expr::int(to)));
        let range = Expr::new(Kind::Range(ends.0, ends.1, closed), Type::Void);
        (range, count as usize)
    }

    /// A call of a function that changes some of its parameters. A variable with just the type of one is rare, so most calls get new ones.
    pub(super) fn lend(&mut self, d: u32) -> Vec<Stmt> {
        let funcs: Vec<usize> = (self.lending.iter().copied())
            .filter(|func| self.effects || self.p.funcs[*func].needs.is_none())
            .collect();
        if funcs.is_empty() {
            return Vec::new();
        }
        let func = *self.rng.pick(&funcs);
        let mut stmts = Vec::new();
        if self.chance(75) {
            for ty in self.lent_types(func) {
                stmts.push(self.new_variable(ty, d));
            }
        }
        stmts.extend(self.lend_to(func, d));
        stmts
    }

    /// The types of the parameters that a function changes, with something in the place of its type parameters.
    fn lent_types(&mut self, func: usize) -> Vec<Type> {
        let def = &self.p.funcs[func];
        let lent = def.params.iter().filter(|field| field.lent);
        let types: Vec<Type> = lent.map(|field| field.ty.clone()).collect();
        let mut given = Vec::new();
        for (id, bound) in def.generics.clone() {
            let Some(ty) = self.type_with(bound) else {
                return Vec::new();
            };
            given.push((id, ty));
        }
        types.iter().map(|ty| ty.with(&given)).collect()
    }

    fn new_variable(&mut self, ty: Type, d: u32) -> Stmt {
        let value = self.expr(&ty, d);
        let id = self.name();
        self.bind(id, ty.clone(), true);
        Stmt::Let {
            mutable: true,
            pat: Pat::Name(id),
            ty: Some(ty),
            value,
            other: None,
        }
    }

    fn lend_to(&mut self, func: usize, d: u32) -> Option<Stmt> {
        let def = &self.p.funcs[func];
        let (generics, params) = (def.generics.clone(), def.params.clone());
        let (result, is_pure) = (def.result.clone(), def.needs.is_none());
        let ids: Vec<Id> = generics.iter().map(|(id, _)| *id).collect();
        let mut found = Vec::new();
        let places = self.lent_places(&params, &ids, &mut found, is_pure, None, d)?;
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
        let mut args = self.args_around(places, &params, &found, !generics.is_empty(), d);
        self.arrange(&mut args, &params);
        let given = |id: &Id| {
            found
                .iter()
                .find(|(x, _)| x == id)
                .expect("found")
                .1
                .clone()
        };
        let types: Vec<Type> = ids.iter().map(given).collect();
        let result = result.with(&found);
        let make = |written, args| {
            let types = types.clone();
            let kind = Kind::Call {
                func,
                types,
                written,
                args,
            };
            Expr::new(kind, result.clone())
        };
        let is_known = own(&make(false, args.clone())) == Own::Fixed;
        let call = make(!is_known && !generics.is_empty(), args);
        if result == Type::Void {
            return Some(Stmt::Expr(call));
        }
        let id = self.name();
        self.bind(id, result.clone(), false);
        Some(Stmt::Let {
            mutable: false,
            pat: Pat::Name(id),
            ty: None,
            value: call,
            other: None,
        })
    }

    /// The arguments of a call, among them the places that it lends.
    pub(super) fn args_around(
        &mut self,
        places: Vec<(usize, Place)>,
        params: &[Field],
        given: &[(Id, Type)],
        is_open: bool,
        d: u32,
    ) -> Vec<Arg> {
        // Nothing waits while a place is lent.
        let around = self.around.clone();
        if let Some(around) = &mut self.around {
            (around.is_async, around.may_spawn) = (false, false);
        }
        let mut args = self.args(params, given, is_open, d);
        self.around = around;
        args.extend(places.into_iter().map(|(param, place)| {
            let ty = place.ty.clone();
            Arg {
                param,
                named: false,
                value: Expr::new(Kind::Lend(Box::new(place)), ty),
            }
        }));
        args.sort_by_key(|arg| arg.param);
        args
    }

    /// Places for the parameters that are lent. No two of them can be the same, and none can meet `with`, which the call
    /// changes too. Finds type parameters. Only a function without effects gets a state.
    pub(super) fn lent_places(
        &mut self,
        params: &[Field],
        generics: &[Id],
        found: &mut Vec<(Id, Type)>,
        is_pure: bool,
        with: Option<&Place>,
        d: u32,
    ) -> Option<Vec<(usize, Place)>> {
        let mut places: Vec<(usize, Place)> = Vec::new();
        for (param, field) in params.iter().enumerate().filter(|(_, field)| field.lent) {
            let known = found.clone();
            let fits = |_: &Self, ty: &Type| unify(&field.ty, ty, generics, &mut known.clone());
            let is_free = |place: &Place| {
                let mut others = (with.into_iter()).chain(places.iter().map(|(_, place)| place));
                (is_pure || !matches!(place.root, Root::State(_)))
                    && !others.any(|other| meet(other, place))
            };
            let place = (self.place(d, &fits, false))
                .filter(is_free)
                .or_else(|| self.whole_variable(&fits, &is_free))?;
            unify(&field.ty, &place.ty, generics, found);
            places.push((param, place));
        }
        Some(places)
    }

    /// The newest variable that fits and is free.
    fn whole_variable(
        &self,
        fits: &dyn Fn(&Self, &Type) -> bool,
        is_free: &dyn Fn(&Place) -> bool,
    ) -> Option<Place> {
        let all = self.variables();
        let mut fitting = all.into_iter().rev().filter(|local| fits(self, &local.ty));
        fitting.find_map(|local| {
            let place = Place {
                root: match local.is_member {
                    true => Root::State(local.id),
                    false => Root::Local(local.id),
                },
                path: Vec::new(),
                ty: local.ty,
            };
            is_free(&place).then_some(place)
        })
    }
}

/// How many items the part has that a place ends with, if it ends with one.
pub(super) fn part_count(place: &Place) -> Option<usize> {
    let Some(Step::Index(index)) = place.path.last() else {
        return None;
    };
    let Kind::Range(a, b, closed) = &index.kind else {
        return None;
    };
    let count = number(b)? - number(a)? + i128::from(*closed);
    usize::try_from(count).ok()
}

fn number(e: &Expr) -> Option<i128> {
    match &e.kind {
        Kind::Lit(Value::Int(_, n), _) => Some(*n),
        _ => None,
    }
}

/// Whether two places can be the same, or one can be in the other, as chapter 6 says it. A part counts as its whole list.
fn meet(one: &Place, other: &Place) -> bool {
    let whole = |step: &&Step| !matches!(step, Step::Index(e) if matches!(e.kind, Kind::Range(..)));
    let differ = |(a, b): (&Step, &Step)| match (a, b) {
        (Step::Field(_, a), Step::Field(_, b)) | (Step::Part(a), Step::Part(b)) => a != b,
        (Step::Index(a), Step::Index(b)) => {
            matches!((number(a), number(b)), (Some(a), Some(b)) if a != b)
        }
        _ => false,
    };
    let mut paths = (one.path.iter().take_while(whole)).zip(other.path.iter().take_while(whole));
    one.root == other.root && !paths.any(differ)
}
