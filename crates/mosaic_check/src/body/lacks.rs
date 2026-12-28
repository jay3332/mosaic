//! Expressions that have no type by themselves, and so wait until everything around them has said what is missing.
//!
//! [`Body::lacks_type`] says it from how an expression is written and from the heads of what it calls, before anything is
//! checked. So it never reports, and every expression is still checked only once.

use std::sync::Arc;

use mosaic_base::Symbol;
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, ConditionPart, PatternKind, StmtKind};

use super::control::last_value;
use super::expr::is_only_none;
use super::private::without;
use super::{Body, LocalName, Want};
use crate::checker::each_part;
use crate::decl::{Def, MemberKind, Sig, TypeDef};
use crate::members::{Candidate, TypeOrName};

/// What the name of a function, a type or a case takes and gives.
struct Maker {
    sig: Arc<Sig>,
    /// Type arguments that what stands before the name says.
    known: Vec<Option<TyId>>,
    is_case: bool,
}

/// An argument that hasn't said anything about type parameters yet.
struct Silent<'a> {
    param: usize,
    /// Nothing stands before the value, such as `&`.
    is_plain: bool,
    value: &'a ast::Expr,
}

impl<'a> Body<'_, 'a> {
    /// Whether an expression has no type by itself, as `none`, `[]`, `(1, .left)` and a call whose type arguments nothing
    /// says. `place` is the type of its place, as far as that is known.
    pub(super) fn lacks_type(&mut self, e: &'a ast::Expr, place: Want) -> bool {
        use ast::ExprKind as K;
        let place = match place {
            Some(ty) if !self.c.is_open(ty) => return false,
            Some(ty) if matches!(self.c.kind(ty), Ty::Infer(_)) => None,
            _ => place,
        };
        match &e.kind {
            K::Paren(inner) | K::Raw(inner) => return self.lacks_type(inner, place),
            K::None => return true,
            K::Implied(_)
            | K::List(_)
            | K::Map(_)
            | K::Tuple(_)
            | K::Member { .. }
            | K::Index(..)
            | K::Call(_)
            | K::If(_)
            | K::Match(_)
            | K::Block(_) => {}
            _ => return false,
        }
        // Everything around an expression asks this again.
        let key = (std::ptr::from_ref(e) as usize, place);
        if let Some(lacks) = self.lacking.get(&key) {
            return *lacks;
        }
        let lacks = self.has_nothing_with_type(e, place);
        self.lacking.insert(key, lacks);
        lacks
    }

    fn has_nothing_with_type(&mut self, e: &'a ast::Expr, place: Want) -> bool {
        use ast::ExprKind as K;
        let below = place.map(|ty| self.c.below_optionals(ty));
        let kind = below.map(|ty| self.c.kind(ty).clone());
        match &e.kind {
            K::List(items) => {
                let place = match kind {
                    Some(Ty::List(item) | Ty::Set(item)) => Some(item),
                    _ => None,
                };
                items.iter().all(|item| self.lacks_type(item, place))
            }
            K::Map(entries) => {
                let (key, value) = match kind {
                    Some(Ty::Map(key, value)) => (Some(key), Some(value)),
                    _ => (None, None),
                };
                entries.iter().all(|(k, _)| self.lacks_type(k, key))
                    || entries.iter().all(|(_, v)| self.lacks_type(v, value))
            }
            K::Tuple(parts) => {
                let places = match kind {
                    Some(Ty::Tuple(places)) if places.len() == parts.len() => places,
                    _ => Vec::new(),
                };
                let mut parts = parts.iter().enumerate();
                parts.any(|(i, part)| self.lacks_type(part, places.get(i).copied()))
            }
            K::If(i) => {
                let Some(other) = &i.or_else else {
                    return false;
                };
                let mut names = Vec::new();
                for part in &i.cond.parts {
                    if let ConditionPart::Let(pattern, _) = part {
                        names_in(pattern, &mut names);
                    }
                }
                self.block_lacks_type(&i.then, &names) && self.block_lacks_type(other, &[])
            }
            K::Match(m) => {
                let mut arms = m.arms.iter();
                !m.arms.is_empty()
                    && arms.all(|arm| {
                        let mut names = Vec::new();
                        names_in(&arm.pattern, &mut names);
                        self.block_lacks_type(&arm.body, &names)
                    })
            }
            K::Block(block) => self.block_lacks_type(block, &[]),
            // `.done`, where nothing is known of the type that it belongs to.
            _ if is_only_none(e) && below.is_none_or(|ty| self.c.head(ty).is_none()) => true,
            K::Call(call) => self.call_lacks_type(call, place),
            K::Implied(_) | K::Member { .. } => {
                let maker = self.maker(e, place);
                let case = maker.filter(|maker| maker.is_case && maker.sig.params.is_empty());
                case.is_some_and(|case| self.is_unsaid(case, Vec::new(), place))
            }
            _ => false,
        }
    }

    /// The same for the value of a block, where `names` are known besides the others.
    pub(super) fn block_lacks_type(
        &mut self,
        block: &'a ast::Block,
        names: &[(Symbol, LocalName)],
    ) -> bool {
        let [stmt] = &block.stmts[..] else {
            // What is declared in the block could hide what a call seems to mean.
            return last_value(block).is_some_and(is_only_none);
        };
        let StmtKind::Expr(e) = &stmt.kind else {
            return false;
        };
        let outer = self.names.len();
        self.names.extend_from_slice(names);
        let lacks = self.lacks_type(e, None);
        self.names.truncate(outer);
        lacks
    }

    fn call_lacks_type(&mut self, call: &'a ast::Call, place: Want) -> bool {
        if !call.type_args.is_empty() || call.children.is_some() {
            return false;
        }
        let Some(maker) = self.maker(&call.callee, place) else {
            return false;
        };
        let mut next = 0;
        let mut args = Vec::new();
        for arg in call.args.iter().flatten() {
            let ArgKind::Value { name, mode, value } = &arg.kind else {
                return false;
            };
            let mut params = maker.sig.params.iter();
            let param = match name {
                Some(name) => params.position(|p| p.name == name.name),
                None => {
                    next += 1;
                    (next <= params.len()).then_some(next - 1)
                }
            };
            let Some(param) = param else {
                return false;
            };
            args.push(Silent {
                param,
                is_plain: *mode == ArgMode::Plain,
                value,
            });
        }
        self.is_unsaid(maker, args, place)
    }

    /// Whether neither the arguments nor the place of a call say all type arguments that its result has.
    fn is_unsaid(&mut self, maker: Maker, mut args: Vec<Silent<'a>>, place: Want) -> bool {
        let sig = maker.sig;
        let count = sig.generics.len();
        let unknowns: Vec<TyId> = (0..count).map(|i| self.c.ty(Ty::Infer(i as u32))).collect();
        let types: Vec<TyId> = sig
            .params
            .iter()
            .map(|p| self.c.subst(p.ty, &unknowns, None))
            .collect();
        let ret = self.c.subst(sig.ret, &unknowns, None);
        // What is said counts here, and not what it is. The type of a mistake stands for it, because it fits everything.
        let mut said = maker.known;
        said.resize(count, None);
        if let Some(place) = place {
            self.said_by_place(ret, place, &mut said);
        }
        loop {
            let rest = self.c.fill(ret, &said);
            if !self.c.is_open(rest) {
                return false;
            }
            let before = said.iter().flatten().count();
            args.retain(|arg| {
                let ty = self.c.fill(types[arg.param], &said);
                if !self.c.is_open(ty) {
                    return false;
                }
                if !arg.is_plain {
                    self.say(ty, &mut said);
                    return false;
                }
                if let Some(lambda) = lambda_in(arg.value) {
                    return !self.said_by_lambda(lambda, ty, &mut said);
                }
                let lacks = self.lacks_type(arg.value, Some(ty));
                if !lacks {
                    self.say(ty, &mut said);
                }
                lacks
            });
            // What can follow from a trait counts as said.
            for (i, param) in sig.generics.iter().enumerate() {
                if said[i].is_none() {
                    continue;
                }
                for part in param.bounds.iter().flat_map(|(_, args)| args) {
                    let ty = self.c.subst(*part, &unknowns, None);
                    self.say(ty, &mut said);
                }
            }
            if said.iter().flatten().count() == before {
                return true;
            }
        }
    }

    /// Every unknown in a type is said.
    fn say(&mut self, ty: TyId, said: &mut [Option<TyId>]) {
        for unknown in self.c.unknowns(ty) {
            said[unknown].get_or_insert(TypeTable::ERROR);
        }
    }

    /// The unknowns of a result that its place says.
    fn said_by_place(&mut self, ret: TyId, place: TyId, said: &mut [Option<TyId>]) {
        if !self.c.is_open(ret) {
            return;
        }
        if !self.c.is_open(place) {
            self.say(ret, said);
            return;
        }
        let (of_ret, of_place) = (self.c.kind(ret).clone(), self.c.kind(place).clone());
        if std::mem::discriminant(&of_ret) != std::mem::discriminant(&of_place) {
            // A value fits where it can be missing, too.
            if let Ty::Optional(below) = of_place {
                self.said_by_place(ret, below, said);
            }
            return;
        }
        if let Ty::Opaque(_) = of_ret {
            self.say(ret, said);
            return;
        }
        let (mut parts, mut places) = (Vec::new(), Vec::new());
        each_part(&of_ret, &mut |part| parts.push(part));
        each_part(&of_place, &mut |part| places.push(part));
        for (part, place) in parts.into_iter().zip(places) {
            self.said_by_place(part, place, said);
        }
    }

    /// A lambda says the types that are written in it. It says its result if everything that it takes is known. Gives false
    /// if that can still come.
    fn said_by_lambda(
        &mut self,
        lambda: &ast::Lambda,
        ty: TyId,
        said: &mut [Option<TyId>],
    ) -> bool {
        let below = self.c.below_optionals(ty);
        let Ty::Func { params, ret, .. } = self.c.kind(below).clone() else {
            // It doesn't fit there, or decides alone.
            self.say(ty, said);
            return true;
        };
        for (written, param) in lambda.params.iter().zip(&params) {
            if written.ty.is_some() {
                self.say(*param, said);
            }
        }
        for param in params {
            let param = self.c.fill(param, said);
            if self.c.is_open(param) {
                return false;
            }
        }
        self.say(ret, said);
        true
    }

    /// What is called by its name, if it is something with type parameters.
    fn maker(&mut self, callee: &ast::Expr, place: Want) -> Option<Maker> {
        let (of, name) = match &callee.kind {
            ast::ExprKind::Implied(name) => {
                let of = self.c.below_optionals(place?);
                (TypeOrName::Type(of), name.name)
            }
            _ => {
                if let Some((def, shared)) = self.item(callee) {
                    return self.maker_named(def, shared);
                }
                let ast::ExprKind::Member {
                    object,
                    name,
                    optional: false,
                } = &callee.kind
                else {
                    return None;
                };
                let (Def::Type(def), _) = self.item(object)? else {
                    return None;
                };
                (self.type_named(def), name.name)
            }
        };
        let found = self.c.type_members(of, name, &self.env);
        let [Candidate::Member { id, args, on }] = &found[..] else {
            return None;
        };
        let (sig, is_case) = match (self.c.members[*id].kind, self.c.kind(*on)) {
            (MemberKind::Static(func), _) => (self.c.sig(func), false),
            (MemberKind::Case(case), Ty::Enum(id, _)) => {
                let id = *id;
                (self.c.case_sig(id, case), true)
            }
            _ => return None,
        };
        let known = args.iter().map(|arg| arg.filter(|ty| !self.c.is_open(*ty)));
        let known = known.collect();
        self.with_type_params(sig, known, is_case)
    }

    /// The same for an item of a module, or a function of the component around the code, which has the first `shared` of its
    /// type parameters.
    fn maker_named(&mut self, def: Def, shared: usize) -> Option<Maker> {
        let made = match def {
            Def::Func(func) => {
                let known = vec![Some(TypeTable::ERROR); shared];
                return self.with_type_params(self.c.sig(func), known, false);
            }
            Def::Type(TypeDef::Struct(id)) => Some((id, self.c.struct_sig(id))),
            Def::Type(TypeDef::Alias(id)) => self.c.alias_sig(id),
            _ => None,
        };
        let (id, mut sig) = made?;
        let hidden = self.c.hidden_fields(id, self.env.module);
        let hidden: Vec<usize> = hidden.map(|(i, _)| i).collect();
        if !hidden.is_empty() {
            sig = Arc::new(without(&sig, &hidden));
        }
        self.with_type_params(sig, Vec::new(), false)
    }

    fn with_type_params(
        &self,
        sig: Arc<Sig>,
        known: Vec<Option<TyId>>,
        is_case: bool,
    ) -> Option<Maker> {
        let is_one = !sig.generics.is_empty() && !sig.is_async;
        is_one.then_some(Maker {
            sig,
            known,
            is_case,
        })
    }
}

/// The lambda that an argument is.
fn lambda_in(e: &ast::Expr) -> Option<&ast::Lambda> {
    match &e.kind {
        ast::ExprKind::Paren(inner) | ast::ExprKind::Raw(inner) => lambda_in(inner),
        ast::ExprKind::Lambda(lambda) => Some(lambda),
        _ => None,
    }
}

/// The names that a pattern can bind. They stand for nothing that has type parameters.
fn names_in(pattern: &ast::Pattern, names: &mut Vec<(Symbol, LocalName)>) {
    match &pattern.kind {
        PatternKind::Name(name) => names.push((*name, LocalName::Need(usize::MAX))),
        PatternKind::Case {
            args: Some(parts), ..
        }
        | PatternKind::Tuple(parts)
        | PatternKind::Or(parts) => parts.iter().for_each(|part| names_in(part, names)),
        _ => {}
    }
}
