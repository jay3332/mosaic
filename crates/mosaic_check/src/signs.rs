//! Functions whose name is a sign: what they may look like, and which of them a type has.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{FuncId, Local, Origin, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, is_sign};

use crate::checker::Checker;
use crate::decl::{
    ExtendId, FuncInfo, Head, MemberId, MemberKind, Owner, ParamSig, Sig, Source, TypeParams,
};
use crate::hash::Set;
use crate::index::DefinitionId;
use crate::members::{Candidate, Env, Written};
use crate::shared::added;
use crate::syms::sym;

/// All signs that can be the name of a function, in the order in which they are listed.
const SIGNS: [&str; 9] = ["+", "-", "*", "/", "%", "&", "|", "^", "!"];

/// What can stand beside a sign, and come out of it.
const KINDS: &str =
    "a number, a length or another dimension, a struct, an enum or a type parameter";

/// A function for a sign that a type has.
#[derive(Clone, Debug)]
pub(crate) struct SignFunc {
    pub from: Candidate,
    pub func: FuncId,
    /// What stands behind the sign, if it stands between two values.
    pub operand: Option<TyId>,
    pub ret: TyId,
}

/// Functions of a trait that an implementation doesn't write, looked at when all implementations are known.
pub(crate) struct Left {
    pub block: ExtendId,
    /// The place in [`mosaic_ir::Program::impls`].
    pub index: usize,
    /// Places in the functions of the trait.
    pub methods: Vec<usize>,
}

impl<'a> Checker<'a> {
    // Declarations

    /// Checks each function with a sign by itself, and remembers those that are wrong.
    pub fn signs(&mut self) {
        let members = added!(self.members).map(|id| &self.members[id]);
        let mut funcs: Vec<FuncId> = members
            .filter(|m| is_sign(m.name.as_str()))
            .filter_map(|m| m.kind.func())
            .collect();
        for of in added!(self.traits) {
            let methods = self.program.traits[of].methods.iter().copied();
            funcs.extend(methods.filter(|m| is_sign(self.sig(*m).name.as_str())));
        }
        for func in funcs {
            if !self.is_sign_right(func) {
                self.wrong_signs.insert(func);
            }
        }
    }

    fn is_sign_right(&mut self, func: FuncId) -> bool {
        let info = &self.funcs[func];
        let Some(ast) = info.source.func() else {
            return true;
        };
        let (owner, module) = (info.owner, info.module);
        let sign = ast.name.name;
        let count = ast.params.len();
        let can_be_first = matches!(sign.as_str(), "-" | "!");
        // The parser has reported these.
        let is_static_form = ast.is_static && (count == 2 || count == 1 && can_be_first);
        if is_static_form || !ast.generics.is_empty() {
            return false;
        }
        let this = match owner {
            Owner::Extend(block) => self.extends[block].ty,
            _ => self.ty(Ty::SelfTy),
        };
        let sig = self.sig(func);
        let operand = sig.params.first().map(|p| p.ty);
        if let Owner::Extend(block) = owner
            && !self.modules[module].is_std
            && !self.is_sign_at_home(block, ast, operand)
        {
            return false;
        }
        let shape =
            |span: Span, message: String| Diagnostic::error("operator.shape", span, message);
        let shown = match owner {
            Owner::Extend(_) => self.show(this),
            _ => "Self".to_owned(),
        };
        if let Some((word, message)) = wrong_word(ast) {
            let at = self.modifier_span(ast, word);
            let text = &self.project.sources.file(at.file).text[at.end as usize..];
            let space = text.len() - text.trim_start_matches(' ').len();
            let whole = Span::new(at.file, at.start, at.end + space as u32);
            let title = format!("remove `{word}`");
            self.report(shape(at, message).fix(FixStatus::Likely, title, whole, ""));
            return false;
        }
        if let Some(needs) = ast.needs_span {
            let message = format!(
                "`{sign}` can't have `needs`, because nobody would see them where it is used"
            );
            self.report(shape(needs, message).note("a function with a name can have them"));
            return false;
        }
        if count > 1 || count == 0 && !can_be_first || count == 1 && sign == "!" {
            let message = match sign.as_str() {
                "!" => "`!` stands in front of its value, which is `self`, so it has no parameter"
                    .to_owned(),
                _ => {
                    format!("`{sign}` has one operand behind the sign; the one before it is `self`")
                }
            };
            let how = match sign.as_str() {
                "!" => format!("`func !() -> {shown}`"),
                _ => format!("`func {sign}(other: {shown}) -> {shown}`"),
            };
            self.report(shape(ast.name.span, message).note(how));
            return false;
        }
        if let Some(default) = ast.params.first().and_then(|p| p.default.as_ref()) {
            let message =
                format!("what stands behind `{sign}` is always written, so it has no default");
            self.report(shape(default.span, message));
            return false;
        }
        let Some(written) = &ast.ret else {
            let like = match operand {
                Some(ty) => format!("func {sign}(other: {}) -> {shown}", self.show(ty)),
                None => format!("func {sign}() -> {shown}"),
            };
            let message = format!("`{sign}` gives a value, and this one has no result");
            self.report(shape(ast.name.span, message).note(format!("write it as in `{like}`")));
            return false;
        };
        if let Some(operand) = operand
            && !self.can_be_beside_sign(operand)
        {
            let at = ast.params[0].ty.as_ref().map_or(ast.name.span, |t| t.span);
            let message = format!(
                "beside `{sign}` stands {KINDS}, and this is a `{}`",
                self.show(operand)
            );
            self.report(shape(at, message).note("a function with a name can take anything"));
            return false;
        }
        let ret = sig.ret;
        if self.has_error(ret) || operand.is_some_and(|o| self.has_error(o)) {
            return true;
        }
        let gives_operand =
            operand.is_none() || matches!(sign.as_str(), "+" | "%" | "&" | "|" | "^");
        if gives_operand && ret != this && Some(ret) != operand {
            let mut kinds = format!("a `{shown}`");
            if let Some(other) = operand.filter(|o| *o != this) {
                kinds.push_str(&format!(" or a `{}`", self.show(other)));
            }
            let place = if operand.is_none() { " in front" } else { "" };
            let message = format!(
                "`{sign}`{place} gives {kinds}, and this one gives a `{}`",
                self.show(ret)
            );
            self.report(
                shape(written.span, message).note("a function with a name can give anything"),
            );
            return false;
        }
        if !self.can_be_beside_sign(ret) {
            let message = format!(
                "`{sign}` gives {KINDS}, and this one gives a `{}`",
                self.show(ret)
            );
            self.report(
                shape(written.span, message).note("a function with a name can give anything"),
            );
            return false;
        }
        true
    }

    /// Whether a sign stands in the package of its type.
    fn is_sign_at_home(&mut self, block: ExtendId, ast: &ast::Func, operand: Option<TyId>) -> bool {
        let extend = &self.extends[block];
        let (ty, own) = (extend.ty, extend.own);
        if own {
            return true;
        }
        let package = self.modules[extend.module].package;
        let sign = ast.name.name;
        let span = ast.name.span;
        let shown = self.show(ty);
        let is_home = self.package_of(ty) == Some(package);
        if is_home && matches!(self.kind(ty), Ty::Struct(..) | Ty::Enum(..)) {
            return true;
        }
        if is_home {
            let base = self.underlying(ty);
            let message =
                format!("a sign belongs to a struct or an enum, and `{shown}` is neither");
            let mut diagnostic = Diagnostic::error("operator.shape", span, message);
            if base != ty {
                diagnostic = diagnostic.note(format!(
                    "beside a sign, it counts as a `{}`",
                    self.show(base)
                ));
            }
            self.report(diagnostic);
            return false;
        }
        let message = match self.package_of(ty) {
            Some(_) => format!("`{shown}` is declared in another package, so its signs are, too"),
            None => format!("`{shown}` belongs to the language, and so do its signs"),
        };
        let diagnostic = Diagnostic::error("operator.foreign", span, message);
        let other = operand.filter(|o| {
            let is_struct = matches!(self.kind(*o), Ty::Struct(..) | Ty::Enum(..));
            is_struct && self.package_of(*o) == Some(package)
        });
        let is_swapped = matches!(sign.as_str(), "*" | "+") && self.is_number_or_ratio(ty);
        self.report(match other {
            Some(other) if is_swapped => {
                let other = self.show(other);
                diagnostic.note(format!(
                    "`{other}` can have it: with `func {sign}(by: {shown})` there, `n {sign} v` means `v {sign} n`"
                ))
            }
            _ => diagnostic.note("give the function a name"),
        });
        false
    }

    pub(crate) fn is_number_or_ratio(&self, ty: TyId) -> bool {
        ty == TypeTable::RATIO || matches!(self.kind(ty), Ty::Int(_) | Ty::Float | Ty::Float32)
    }

    fn can_be_beside_sign(&self, ty: TyId) -> bool {
        matches!(
            self.kind(ty),
            Ty::Int(_)
                | Ty::Float
                | Ty::Float32
                | Ty::Dim(_)
                | Ty::Struct(..)
                | Ty::Enum(..)
                | Ty::Param(..)
                | Ty::SelfTy
                | Ty::Error
        )
    }

    /// Whether something that stands behind a sign fits two functions for it. The types are those that the functions belong to,
    /// with the number of type parameters around them.
    pub fn signs_overlap(
        &mut self,
        (a, on_a, params_a): (&Sig, TyId, usize),
        (b, on_b, params_b): (&Sig, TyId, usize),
    ) -> bool {
        if a.params.len() != b.params.len() {
            return false;
        }
        let mut pairs = vec![(on_a, on_b)];
        if let (Some(a), Some(b)) = (a.params.first(), b.params.first()) {
            let is_number =
                |ty: TyId| matches!(self.kind(ty), Ty::Int(_) | Ty::Float | Ty::Float32);
            if !(is_number(a.ty) && is_number(b.ty)) {
                pairs.push((a.ty, b.ty));
            }
        }
        self.can_be_same(&pairs, params_a, params_b)
    }

    /// Reports a type with two functions that one use of a sign fits, except in the blocks of `wrong`.
    pub fn signs_differ(&mut self, wrong: &Set<ExtendId>) {
        let mut pairs: Vec<(MemberId, MemberId)> = Vec::new();
        for ((_, name), ids) in &self.by_name {
            if ids.len() < 2 || !is_sign(name.as_str()) {
                continue;
            }
            let is_new = |(_, id): &(usize, &MemberId)| id.0 as usize >= self.known.members;
            for (n, second) in ids.iter().enumerate().filter(is_new) {
                pairs.extend(ids[..n].iter().map(|first| (*first, *second)));
            }
        }
        pairs.sort_unstable();
        let mut reported: Set<DefinitionId> = Set::default();
        for (first, second) in pairs {
            let (a, b) = (self.members[first], self.members[second]);
            if wrong.contains(&a.of) || wrong.contains(&b.of) {
                continue;
            }
            let (Some(f), Some(g)) = (a.kind.func(), b.kind.func()) else {
                continue;
            };
            if self.wrong_signs.contains(&f) || self.wrong_signs.contains(&g) {
                continue;
            }
            let (x, y) = (self.sig(f), self.sig(g));
            let (on_a, on_b) = (&self.extends[a.of], &self.extends[b.of]);
            let on_a = (on_a.ty, on_a.generics.len());
            let on_b = (on_b.ty, on_b.generics.len());
            if !self.signs_overlap((&x, on_a.0, on_a.1), (&y, on_b.0, on_b.1)) {
                continue;
            }
            // The one that isn't in the type itself is the one too many.
            let is_first_own = self.extends[b.of].own && !self.extends[a.of].own;
            let (first, second) = if is_first_own { (b, a) } else { (a, b) };
            if !reported.insert(second.def) {
                continue;
            }
            let there = if is_first_own { &y } else { &x };
            let ty = self.show(self.extends[first.of].ty);
            let mut diagnostic = self.twice(&ty, there, second.span, first.span);
            if self.extends[second.of].implements.is_some() {
                diagnostic = diagnostic
                    .note("an `extend` with a trait leaves out a sign that the type has already");
            }
            self.report(diagnostic);
        }
    }

    /// Says that a type has a sign already: `there`, which is written at `first`.
    pub fn twice(&self, ty: &str, there: &Sig, second: Span, first: Span) -> Diagnostic {
        let sign = there.name;
        let message = match there.params.first() {
            None => format!("`{ty}` has `{sign}` in front already"),
            Some(p) if matches!(self.kind(p.ty), Ty::Int(_) | Ty::Float | Ty::Float32) => format!(
                "`{ty}` has `{sign}` for a number already, and a literal couldn't choose between two"
            ),
            Some(p) => format!("`{ty}` has `{sign}` with a `{}` already", self.show(p.ty)),
        };
        let diagnostic = Diagnostic::error("operator.twice", second, message)
            .label(first, "the first one is here");
        match there.params.first().map(|p| self.kind(p.ty)) {
            Some(Ty::Param(..)) => diagnostic.note("a type parameter can stand for any type"),
            _ => diagnostic,
        }
    }

    // Traits that ask for a sign

    /// The function of a block for a sign that a trait asks for.
    pub fn sign_of_block(
        &mut self,
        block: ExtendId,
        args: &[TyId],
        method: FuncId,
    ) -> Option<FuncId> {
        let want = self.sig(method);
        let this = self.extends[block].ty;
        let head = self.head(this)?;
        let operand = want.params.first().map(|p| p.ty);
        let operand = operand.map(|ty| self.subst(ty, args, Some(this)));
        let ids = self.by_name.get(&(head, want.name))?;
        let own = ids.iter().map(|id| &self.members[*id]);
        let own: Vec<FuncId> = own
            .filter(|m| m.of == block)
            .filter_map(|m| m.kind.func())
            .filter(|f| self.sig(*f).params.len() == want.params.len())
            .collect();
        let same = |f: &&FuncId| self.sig(**f).params.first().map(|p| p.ty) == operand;
        if let Some(func) = own.iter().find(same) {
            return Some(*func);
        }
        // One with another operand is meant for this, if the trait asks for no other.
        let of = match self.funcs[method].owner {
            Owner::Trait(of) => of,
            _ => return None,
        };
        let methods = self.program.traits[of].methods.iter();
        let alike = methods.filter(|m| {
            let sig = self.sig(**m);
            sig.name == want.name && sig.params.len() == want.params.len()
        });
        let is_only = alike.count() == 1;
        match own[..] {
            [func] if is_only => Some(func),
            _ => None,
        }
    }

    /// Makes the function that gives a trait a sign that the type has without it. `None` if it has none that fits.
    fn sign_there(&mut self, block: ExtendId, args: &[TyId], method: FuncId) -> Option<FuncId> {
        let want = self.sig(method);
        let extend = &self.extends[block];
        let (this, module, span) = (extend.ty, extend.module, extend.span);
        let (generics, names): (_, TypeParams) = (extend.generics.clone(), extend.names.clone());
        let operand = want.params.first().map(|p| p.ty);
        let operand = operand.map(|ty| self.subst(ty, args, Some(this)));
        let ret = self.subst(want.ret, args, Some(this));
        if want.this.is_none() || self.wrong_signs.contains(&method) {
            return None;
        }
        let info = FuncInfo::made(module, Owner::Extend(block), names);
        let name = Symbol::new(&format!("{}.{}", self.show(this), want.name));
        let func = self.new_func(name, span, info);
        let local = |name: Symbol, ty: TyId| Local {
            name,
            ty,
            mutable: false,
            span,
        };
        let made = &mut self.program.funcs[func];
        made.generics = generics.clone();
        made.ret = ret;
        made.locals.push(local(sym().self_, this));
        if let (Some(ty), Some(param)) = (operand, want.params.first()) {
            made.locals.push(local(param.name, ty));
        }
        made.params = made.locals.len() as u32;
        made.defaults = vec![None; made.locals.len()];
        let params = want.params.iter().zip(operand);
        let params = params
            .map(|(param, ty)| ParamSig {
                ty,
                ..param.clone()
            })
            .collect();
        self.funcs[func].sig = Some(Arc::new(Sig {
            name: want.name,
            generics,
            params,
            this: Some(this),
            ret,
            is_async: false,
        }));
        if self.sign_body(func, want.name) {
            return Some(func);
        }
        // Nothing knows it yet.
        self.program.funcs.raw.pop();
        self.funcs.raw.pop();
        None
    }

    /// Reports a sign that the type has already for the operand of a trait, but with another result: `*` gives a `Total`, and nobody has
    /// written `type Output = Total`.
    fn other_result(
        &mut self,
        block: ExtendId,
        of: TraitId,
        args: &[TyId],
        method: FuncId,
    ) -> bool {
        let want = self.sig(method);
        let sign = want.name;
        let extend = &self.extends[block];
        let (this, ast) = (extend.ty, extend.ast);
        let env = Env {
            module: extend.module,
            generics: extend.generics.clone().into(),
            this_trait: None,
        };
        if !is_sign(sign.as_str()) || self.wrong_signs.contains(&method) {
            return false;
        }
        let operand = want.params.first().map(|p| p.ty);
        let operand = operand.map(|ty| self.subst(ty, args, Some(this)));
        let ret = self.subst(want.ret, args, Some(this));
        let all = self.sign_funcs(this, sign, want.params.len(), false, &env);
        let same = all.iter().find(|f| f.operand == operand);
        let (Some(same), Some(ast)) = (same, ast) else {
            return false;
        };
        if same.ret == ret || self.has_error(ret) || self.has_error(same.ret) {
            return false;
        }
        let place = self.program.funcs[same.func].span;
        let (shown, found) = (self.show(this), self.show(same.ret));
        let trait_name = self.program.traits[of].name;
        let mut diagnostic = Diagnostic::error(
            "trait.missing_member",
            ast.ty.span,
            format!(
                "`{sign}` of a `{shown}` gives a `{found}`, and with `{trait_name}` it must be a `{}`",
                self.show(ret)
            ),
        )
        .label(place, "the sign is declared here");
        // `-> Output`
        if let Ty::Param(at, _) = *self.kind(want.ret)
            && let Some(param) = self.program.traits[of].generics.get(at as usize)
            && param.origin == Origin::Own
        {
            let name = param.name.as_str().rsplit('.').next().unwrap_or_default();
            diagnostic = self.with_given(
                diagnostic,
                FixStatus::Certain,
                ast,
                Symbol::new(name),
                &found,
            );
        }
        self.report(diagnostic);
        true
    }

    /// Finds the functions that implementations leave out: signs that the type has already, and defaults. Reports the others.
    pub fn left_out(&mut self, left: Left) {
        let block = left.block;
        let implementation = &self.program.impls[left.index];
        let (of, args) = (implementation.of, implementation.args.clone());
        let methods = self.program.traits[of].methods.clone();
        let mut missing: Vec<FuncId> = Vec::new();
        for i in left.methods {
            let method = methods[i];
            if is_sign(self.sig(method).name.as_str())
                && let Some(func) = self.sign_there(block, &args, method)
            {
                self.program.impls[left.index].methods[i] = func;
                continue;
            }
            if self.other_result(block, of, &args, method) {
                continue;
            }
            let is_there = match self.funcs[method].source {
                Source::Func(ast) => ast.body.is_some(),
                Source::Value(_) => true,
                _ => false,
            };
            if !is_there && !self.wrong_signs.contains(&method) {
                missing.push(method);
            }
        }
        if !missing.is_empty() {
            self.missing_functions(block, of, &args, &missing);
        }
    }

    // Uses

    /// The functions that a type has for a sign, with one operand behind it or in front of its only one. Each has another operand.
    /// Those of traits are left out while it isn't known what the type gives them.
    pub fn sign_funcs(
        &mut self,
        ty: TyId,
        sign: Symbol,
        operands: usize,
        with_traits: bool,
        env: &Env,
    ) -> Vec<SignFunc> {
        let mut found: Vec<SignFunc> = Vec::new();
        let head = self.head(ty);
        let ids = head.and_then(|head: Head| self.by_name.get(&(head, sign)));
        for id in ids.cloned().unwrap_or_default() {
            let member = self.members[id];
            let MemberKind::Func(func) = member.kind else {
                continue;
            };
            let sig = self.sig(func);
            if sig.params.len() != operands || self.wrong_signs.contains(&func) {
                continue;
            }
            let Ok(args) = self.applies(&member, Some(ty), Written::Dotted, env) else {
                continue;
            };
            let known: Vec<TyId> = args.iter().map(|a| a.unwrap_or(TypeTable::ERROR)).collect();
            let operand = sig.params.first().map(|p| p.ty);
            let operand = operand.map(|o| self.subst(o, &known, Some(ty)));
            let ret = self.subst(sig.ret, &known, Some(ty));
            found.push(SignFunc {
                from: Candidate::Member { id, args, on: ty },
                func,
                operand,
                ret,
            });
        }
        if !with_traits {
            return found;
        }
        for (of, method) in self.trait_methods.get(&sign).cloned().unwrap_or_default() {
            let func = self.program.traits[of].methods[method as usize];
            let sig = self.sig(func);
            if sig.this.is_none()
                || sig.params.len() != operands
                || self.wrong_signs.contains(&func)
                || self.is_sign_of_language(ty, of)
                || !self.is_trait_known(ty, of, Written::Dotted, env)
            {
                continue;
            }
            for args in self.trait_args(ty, of, env) {
                let operand = sig.params.first().map(|p| p.ty);
                let operand = operand.map(|o| self.subst(o, &args, Some(ty)));
                // Two traits that ask for the same ask for one function, and what the type has itself is it.
                if found.iter().any(|f| f.operand == operand) {
                    continue;
                }
                let ret = self.subst(sig.ret, &args, Some(ty));
                found.push(SignFunc {
                    from: Candidate::Trait {
                        of,
                        args,
                        method,
                        on: ty,
                    },
                    func,
                    operand,
                    ret,
                });
            }
        }
        found
    }

    /// Whether `std.num` says that a type has a trait for a sign. This only writes down for generic code what the language does with the
    /// type, and the operators of `Body` know that better: `n * x` isn't there for an `int` and a `float`.
    fn is_sign_of_language(&self, ty: TyId, of: TraitId) -> bool {
        let Some(module) = self.traits[of].map(|place| place.module) else {
            return false;
        };
        self.modules[module].is_std
            && self.extends.iter().any(|extend| {
                extend.module == module
                    && extend.ty == ty
                    && extend.implements.as_ref().is_some_and(|(id, _)| *id == of)
            })
    }

    /// Whether a type has a function for a sign that is reported, so that nothing has to be said where it is used.
    pub fn has_wrong_sign(&mut self, ty: TyId, sign: Symbol, env: &Env) -> bool {
        if self.wrong_signs.is_empty() {
            return false;
        }
        let ids = self
            .head(ty)
            .and_then(|head| self.by_name.get(&(head, sign)));
        let mut own = ids.into_iter().flatten();
        let is_wrong = |id: &MemberId| {
            let func = self.members[*id].kind.func();
            func.is_some_and(|f| self.wrong_signs.contains(&f))
        };
        if own.any(is_wrong) {
            return true;
        }
        let methods = self.trait_methods.get(&sign).cloned().unwrap_or_default();
        methods.into_iter().any(|(of, method): (TraitId, u32)| {
            let func = self.program.traits[of].methods[method as usize];
            self.wrong_signs.contains(&func) && !self.trait_args(ty, of, env).is_empty()
        })
    }

    /// Everything that a type can do with signs, as it is written: `a + b`, `a * float`.
    pub fn signs_shown(&mut self, ty: TyId, env: &Env) -> Vec<String> {
        let mut shown = Vec::new();
        for sign in SIGNS {
            let name = Symbol::new(sign);
            for func in self.sign_funcs(ty, name, 1, true, env) {
                let operand = func.operand.unwrap_or(ty);
                shown.push(match operand == ty && func.ret == ty {
                    true => format!("a {sign} b"),
                    false => format!("a {sign} {}", self.show(operand)),
                });
            }
            if !self.sign_funcs(ty, name, 0, true, env).is_empty() {
                shown.push(format!("{sign}a"));
            }
        }
        shown
    }
}

/// A word before `func` that a sign can't have, and why.
fn wrong_word(ast: &ast::Func) -> Option<(&'static str, String)> {
    let sign = ast.name.name;
    let changes = match sign.as_str() {
        "!" => "a sign gives a new value, and never changes the one that it has".to_owned(),
        _ if ast.params.is_empty() => {
            "a sign gives a new value, and never changes the one that it has".to_owned()
        }
        _ => format!("`a {sign}= b` already changes `a`, and comes from `{sign}`"),
    };
    let words = [
        (ast.is_mutating, "mutating", changes),
        (
            ast.is_static,
            "static",
            format!("what stands before `{sign}` is `self`, so it isn't `static`"),
        ),
        (
            ast.is_async,
            "async",
            format!("`{sign}` can't wait, because nobody would see it where it is used"),
        ),
        (
            ast.is_private,
            "private",
            "a sign is known wherever its type is, so it can't be `private`".to_owned(),
        ),
        (
            ast.is_const,
            "const",
            format!("`{sign}` is computed where it is used, so it isn't `const`"),
        ),
    ];
    let mut wrong = words.into_iter().filter(|(is_there, ..)| *is_there);
    wrong.next().map(|(_, word, message)| (word, message))
}
