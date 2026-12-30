//! What must hold between declarations: implementations are complete and don't overlap, members have different names,
//! types are finite, and exported declarations only name exported types.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{FuncId, Impl, Origin, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, TypeMember, is_sign};

use crate::checker::{Checker, each_part};
use crate::decl::{
    ExtendId, Head, Member, MemberId, MemberKind, ModuleId, Need, Needed, Sig, Structural,
    Visibility,
};
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;
use crate::project::STD_PACKAGE;
use crate::shared::added;
use crate::signs::Left;
use crate::syms::sym;
use crate::text::list_of_names;
use crate::types::{Duty, Obligation};

impl<'a> Checker<'a> {
    pub fn declarations(&mut self) {
        self.codable_structs();
        self.signs();
        let mut wrong: Set<ExtendId> = Set::default();
        let mut left: Vec<Left> = Vec::new();
        for id in added!(self.extends) {
            if self.extends[id].implements.is_some() && !self.implementation(id, &mut left) {
                wrong.insert(id);
            }
        }
        // A type can have the trait above in a block further down.
        for left in &left {
            self.given_types_fit(left.block, &wrong);
        }
        for left in left {
            self.left_out(left);
        }
        self.overlaps(&mut wrong);
        for duty in std::mem::take(&mut self.obligations) {
            self.duty(duty);
        }
        self.infinite_types();
        self.member_names_differ(&wrong);
        self.signs_differ(&wrong);
        self.private_types();
    }

    /// Checks everything that `written` has found to need traits since `from`, for types inside of code.
    pub fn duties_since(&mut self, from: usize, env: &Env) {
        for mut duty in self.obligations.split_off(from) {
            duty.generics = env.generics.to_vec();
            self.duty(duty);
        }
    }

    // Implementations

    /// Whether the type may have the trait. If not, its other mistakes only follow from that.
    /// Puts the functions that it doesn't have into `left`.
    fn implementation(&mut self, block: ExtendId, left: &mut Vec<Left>) -> bool {
        let extend = &self.extends[block];
        let (of, args) = extend.implements.clone().expect("only called for these");
        let ast = extend.ast.expect("written");
        let (module, ty, span) = (extend.module, extend.ty, extend.span);
        let trait_span = ast.implements.as_ref().map_or(span, |t| t.span);
        let trait_name = self.program.traits[of].name;
        let shown = self.show(ty);
        if let Some(structural) = Structural::of(of) {
            if structural == Structural::Codable
                && ast.members.is_empty()
                && self.codable_block(block, trait_span)
            {
                self.extends[block].implements = None;
                return false;
            }
            let env = Env {
                module,
                generics: self.extends[block].generics.clone().into(),
                this_trait: None,
            };
            let message = if self.has(ty, structural, &env) {
                format!("`{shown}` has `{trait_name}` already, like every type whose parts have it")
            } else {
                format!("`{trait_name}` always means the same, so no type can have its own")
            };
            self.report(Diagnostic::error("trait.overlap", trait_span, message));
            self.extends[block].implements = None;
            return false;
        }
        let is_binary = self.lang.binary == Some(of);
        if (is_binary || self.lang.hashed == Some(of)) && !self.modules[module].is_std {
            let who = match is_binary {
                true => "numbers have it, and everything that consists of them",
                false => "everything `Hashable` has it",
            };
            let message =
                format!("`{trait_name}` always means the same, so no type can have its own: {who}");
            self.report(Diagnostic::error("trait.overlap", trait_span, message));
            self.extends[block].implements = None;
            return false;
        }
        // Who may.
        let package = self.modules[module].package;
        let trait_module = self.traits[of].as_ref().map(|t| t.module);
        let owns_trait = trait_module.is_some_and(|m| self.modules[m].package == package);
        let allowed = owns_trait || self.package_of(ty) == Some(package);
        if !allowed {
            self.report(
                Diagnostic::error(
                    "trait.foreign",
                    trait_span,
                    format!("neither `{shown}` nor `{trait_name}` is declared in this package, so it can't give one to the other"),
                )
                .note(format!(
                    "two packages could do this differently; a struct of your own around `{shown}` can have the trait"
                )),
            );
        }
        let methods = self.program.traits[of].methods.clone();
        let mut chosen: Vec<FuncId> = Vec::with_capacity(methods.len());
        let mut missing: Vec<usize> = Vec::new();
        for (i, method) in methods.iter().enumerate() {
            let name = self.sig(*method).name;
            let own = match is_sign(name.as_str()) {
                true => self.sign_of_block(block, &args, *method),
                false => {
                    let own = self.member_of_block(block, ty, name);
                    own.and_then(|m| self.members[m].kind.func())
                }
            };
            let is_const = self.is_const_of_trait(*method);
            match own {
                // A constant for a function, or the other way around, which is reported below.
                Some(func) if is_const != self.is_constant(func) => chosen.push(*method),
                Some(func) if is_const => match self.same_constant(block, &args, *method, func) {
                    true => chosen.push(func),
                    false => chosen.push(*method),
                },
                Some(func) => {
                    // What is wrong with a sign itself is reported.
                    let is_wrong = [*method, func].iter().any(|f| self.wrong_signs.contains(f));
                    if !is_wrong && self.same_signature(block, &args, *method, func) {
                        chosen.push(func);
                    } else {
                        // Reported. The trait's own function keeps the rest consistent.
                        chosen.push(*method);
                    }
                }
                None => {
                    missing.push(i);
                    chosen.push(*method);
                }
            }
        }
        for member in &ast.members {
            let name = match member {
                TypeMember::Func(f) => f.name,
                TypeMember::Const { decl: c, .. } => c.name,
                TypeMember::Computed { name, .. } => *name,
                TypeMember::Type { .. } => continue,
            };
            // `-a` and `a - b` are two functions.
            let operands = match member {
                TypeMember::Func(f) if is_sign(f.name.name.as_str()) => Some(f.params.len()),
                _ => None,
            };
            let known = methods.iter().copied().find(|m| {
                let sig = self.sig(*m);
                sig.name == name.name && operands.is_none_or(|count| count == sig.params.len())
            });
            let is_const = known.map(|m| self.is_const_of_trait(m));
            let fits = match member {
                TypeMember::Func(_) => is_const == Some(false),
                TypeMember::Const { .. } => is_const == Some(true),
                _ => false,
            };
            if let (false, Some(asked)) = (fits, known) {
                let what = match is_const {
                    Some(true) => "a constant",
                    _ => "a function",
                };
                let first = self.program.funcs[asked].span;
                self.report(
                    Diagnostic::error(
                        "trait.missing_member",
                        name.span,
                        format!(
                            "the trait `{trait_name}` asks for `{}` as {what}",
                            name.name
                        ),
                    )
                    .label(first, "asked for here"),
                );
            } else if !fits {
                let what = match member {
                    TypeMember::Const { .. } => "constant",
                    _ => "function",
                };
                let names = match methods.is_empty() {
                    true => "no functions".to_owned(),
                    false => list_of_names(methods.iter().map(|m| self.sig(*m).name)),
                };
                self.report(
                    Diagnostic::error(
                        "trait.missing_member",
                        name.span,
                        format!("the trait `{trait_name}` has no {what} `{}`", name.name),
                    )
                    .note(format!(
                        "it has {names}; other members go into an `extend {shown}` without a trait"
                    )),
                );
            }
        }
        let index = self.program.impls.len() as u32;
        self.program.impls.push(Impl {
            of,
            args,
            generics: self.extends[block].generics.clone(),
            ty,
            methods: chosen,
        });
        self.impl_blocks.push(block);
        self.impls.entry(of).or_default().push(index);
        left.push(Left {
            block,
            index: index as usize,
            methods: missing,
        });
        allowed
    }

    /// Reports functions of a trait that a type doesn't have.
    pub fn missing_functions(
        &mut self,
        block: ExtendId,
        of: TraitId,
        args: &[TyId],
        missing: &[FuncId],
    ) {
        let extend = &self.extends[block];
        let (ty, span) = (extend.ty, extend.span);
        let ast = extend.ast.expect("written");
        let trait_name = self.program.traits[of].name;
        let shown = self.show(ty);
        let names = list_of_names(missing.iter().map(|m| self.sig(*m).name));
        let mut diagnostic = Diagnostic::error(
            "trait.missing_member",
            span,
            format!("`{shown}` lacks {names} for the trait `{trait_name}`"),
        )
        .label(self.program.funcs[missing[0]].span, "asked for here");
        let env = Env {
            module: self.extends[block].module,
            generics: self.extends[block].generics.clone().into(),
            this_trait: None,
        };
        // A sign that can't be written here, because it has another result or stands in another package.
        let is_home = self.package_of(ty) == Some(self.modules[env.module].package);
        let mut can_be_written = true;
        for method in missing {
            let want = self.sig(*method);
            if !is_sign(want.name.as_str()) {
                continue;
            }
            let operand = want.params.first().map(|p| p.ty);
            let operand = operand.map(|o| self.subst(o, args, Some(ty)));
            let has = self.sign_funcs(ty, want.name, want.params.len(), false, &env);
            let other = has.iter().find(|f| f.operand == operand).map(|f| f.ret);
            if let Some(ret) = other {
                let wanted = self.subst(want.ret, args, Some(ty));
                diagnostic = diagnostic.note(format!(
                    "its `{}` gives a `{}`, and the trait asks for a `{}`",
                    want.name,
                    self.show(ret),
                    self.show(wanted)
                ));
            }
            can_be_written &= is_home && other.is_none();
        }
        if can_be_written && let Some((at, text)) = self.stubs(ast, missing, args, ty) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "add what is missing, to be written",
                at,
                text,
            );
        }
        self.report(diagnostic);
    }

    fn member_of_block(&self, block: ExtendId, ty: TyId, name: Symbol) -> Option<MemberId> {
        let head = self.head(ty)?;
        let ids = self.by_name.get(&(head, name))?;
        ids.iter().copied().find(|id| self.members[*id].of == block)
    }

    /// The missing functions with their heads, to be put before the closing `}`.
    fn stubs(
        &mut self,
        extend: &ast::Extend,
        missing: &[FuncId],
        args: &[TyId],
        this: TyId,
    ) -> Option<(Span, String)> {
        // The last brace of the block.
        let file = extend.ty.span.file;
        let text = &self.project.sources.file(file).text;
        let after = extend
            .members
            .iter()
            .map(|m| match m {
                TypeMember::Func(f) => f.span.end,
                TypeMember::Const { decl: c, .. } => c.value.span.end,
                TypeMember::Computed { ty, value, .. } => {
                    value.as_ref().map_or(ty.span.end, |v| v.span.end)
                }
                TypeMember::Type { ty, .. } => ty.span.end,
            })
            .max()
            .unwrap_or(extend.implements.as_ref()?.span.end);
        let close = after as usize + text[after as usize..].find('}')?;
        let mut out = String::new();
        for func in missing {
            let sig = self.sig(*func);
            if self.is_const_of_trait(*func) {
                let ty = self.subst(sig.ret, args, Some(this));
                let value = self.first_value(ty)?;
                out.push_str(&format!(
                    "\n  const {}: {} = {value}",
                    sig.name,
                    self.show(ty)
                ));
                continue;
            }
            let ast = self.funcs[*func].source.func()?;
            let mut params = Vec::new();
            for param in &sig.params {
                let ty = self.subst(param.ty, args, Some(this));
                params.push(format!("{}: {}", param.name, self.show(ty)));
            }
            let ret = self.subst(sig.ret, args, Some(this));
            let ret = match ret {
                TypeTable::VOID => String::new(),
                ret => format!(" -> {}", self.show(ret)),
            };
            let word = |on: bool, word: &'static str| if on { word } else { "" };
            out.push_str(&format!(
                "\n  {}{}{}func {}({}){ret} {{ panic(\"{} isn't written yet\") }}",
                word(ast.is_async, "async "),
                word(ast.is_static, "static "),
                word(ast.is_mutating, "mutating "),
                sig.name,
                params.join(", "),
                sig.name,
            ));
        }
        let before = &text[..close];
        let own_line = before.trim_end_matches([' ', '\t']).ends_with('\n');
        let at = before.trim_end().len() as u32;
        if !own_line {
            out.push('\n');
        }
        let end = if own_line { at } else { close as u32 };
        Some((Span::new(file, at, end), out))
    }

    /// Whether a function is what the trait asks for. Reports what is different.
    fn same_signature(
        &mut self,
        block: ExtendId,
        args: &[TyId],
        wanted: FuncId,
        given: FuncId,
    ) -> bool {
        let extend = &self.extends[block];
        let (this, outer) = (extend.ty, extend.generics.len());
        let around = Env {
            module: extend.module,
            generics: extend.generics.clone().into(),
            this_trait: None,
        };
        let (want, have) = (self.sig(wanted), self.sig(given));
        let own = want.generics.len() - args.len();
        // The function's own type parameters come after those of its block.
        let mut to = args.to_vec();
        for i in 0..own {
            let name = match have.generics.get(outer + i) {
                Some(param) => param.name,
                None => want.generics[args.len() + i].name,
            };
            to.push(self.ty(Ty::Param((outer + i) as u32, name)));
        }
        let place = self.program.funcs[given].span;
        let first = self.program.funcs[wanted].span;
        let trait_name = self.func_name(wanted);
        let mut problem = None;
        let (want_ast, have_ast) = (
            self.funcs[wanted].source.func(),
            self.funcs[given].source.func(),
        );
        if let (Some(want), Some(have)) = (want_ast, have_ast) {
            for (word, a, b) in [
                ("static", want.is_static, have.is_static),
                ("mutating", want.is_mutating, have.is_mutating),
                ("async", want.is_async, have.is_async),
            ] {
                if a != b {
                    let what = if a { "must be" } else { "can't be" };
                    problem = Some((place, format!("`{}` {what} `{word}`", want.name.name)));
                }
            }
            if let Some(param) = have.params.iter().find(|param| param.is_mutating) {
                let name = param.name.name;
                let message = format!(
                    "`{name}` can't be `mutating`: a function of a trait changes only what it is called on"
                );
                problem = Some((place, message));
            }
            if problem.is_none() && want.needs_span.is_some() != have.needs_span.is_some() {
                let what = if want.needs_span.is_some() {
                    "must have the same `needs`"
                } else {
                    "can't have `needs`"
                };
                problem = Some((
                    have.needs_span.unwrap_or(place),
                    format!("`{}` {what}", want.name.name),
                ));
            }
        }
        if problem.is_none()
            && let Some(other) = self.other_needs(wanted, given)
        {
            let at = have_ast.and_then(|have| have.needs_span);
            problem = Some((at.unwrap_or(place), format!("`{}` {other}", want.name)));
        }
        if problem.is_none() && have.generics.len() != outer + own {
            problem = Some((
                place,
                format!(
                    "`{}` must have {}",
                    want.name,
                    crate::text::count_of(own, "type parameter")
                ),
            ));
        }
        if problem.is_none() && want.params.len() != have.params.len() {
            problem = Some((
                place,
                format!(
                    "`{}` must have {}",
                    want.name,
                    crate::text::count_of(want.params.len(), "parameter")
                ),
            ));
        }
        if problem.is_none()
            && let Some((param, bound)) = self.bound_besides(&around, Some(this), &want, &have, &to)
        {
            let message = format!(
                "`{param}` can't need `{bound}`, because `{trait_name}` takes types without it"
            );
            problem = Some((place, message));
        }
        let mut fix = None;
        let mut because = None;
        if problem.is_none() {
            for (a, b) in want.params.iter().zip(&have.params) {
                let ty = self.subst(a.ty, &to, Some(this));
                // Nobody writes the name of what stands behind a sign.
                let is_called = a.name != Symbol::EMPTY && !is_sign(want.name.as_str());
                if a.name != b.name && is_called {
                    problem = Some((
                        b.span,
                        format!("this parameter must be called `{}`", a.name),
                    ));
                    break;
                }
                if ty != b.ty && !self.has_error(ty) && !self.has_error(b.ty) {
                    because = self.because_of_types(&want.generics, a.ty, args);
                    problem = Some((
                        b.span,
                        format!(
                            "`{}` must be a `{}`, and is a `{}`",
                            b.name,
                            self.show(ty),
                            self.show(b.ty)
                        ),
                    ));
                    break;
                }
            }
        }
        if problem.is_none() {
            let ret = self.subst(want.ret, &to, Some(this));
            if ret != have.ret && !self.has_error(ret) && !self.has_error(have.ret) {
                let written = have_ast.and_then(|f| f.ret.as_ref()).map(|t| t.span);
                let shown = self.show(ret);
                because = self.because_of_types(&want.generics, want.ret, args);
                if let Some(written) = written {
                    fix = Some((written, shown.clone()));
                }
                problem = Some((
                    written.unwrap_or(place),
                    format!("the result of `{}` must be `{shown}`", want.name),
                ));
                // Its code gives what the trait asks for more often than what is written.
                self.program.funcs[given].ret = TypeTable::ERROR;
                let sig = Sig {
                    ret: TypeTable::ERROR,
                    ..Sig::clone(&have)
                };
                self.funcs[given].sig = Some(Arc::new(sig));
            }
        }
        let Some((span, message)) = problem else {
            return true;
        };
        let mut diagnostic = Diagnostic::error("trait.missing_member", span, message)
            .label(first, format!("`{trait_name}` is declared here"));
        if let Some(because) = because {
            diagnostic = diagnostic.note(because);
        }
        if let Some((at, text)) = fix {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("change it to `{text}`"),
                at,
                text,
            );
        }
        self.report(diagnostic);
        false
    }

    /// What is different in the `needs` of a function of a trait and of an implementation, if both have some.
    fn other_needs(&self, wanted: FuncId, given: FuncId) -> Option<String> {
        let (wanted, given) = (&self.funcs[wanted].needs, &self.funcs[given].needs);
        let (wanted, given) = (wanted.as_ref()?, given.as_ref()?);
        if wanted
            .iter()
            .chain(given)
            .any(|need| need.what == Needed::Error)
        {
            return None;
        }
        let lacks = |of: &[Need], need: &Need| of.iter().all(|other| other.what != need.what);
        if let Some(need) = wanted.iter().find(|need| lacks(given, need)) {
            let name = need.name.name;
            return Some(format!(
                "must have the same `needs`, and `{name}` is missing"
            ));
        }
        let more = given.iter().find(|need| lacks(wanted, need))?;
        let name = more.name.name;
        Some(format!(
            "must have the same `needs`, and the trait has no `{name}` there"
        ))
    }

    /// A type parameter of a function, and a trait that it needs although the function that is wanted takes types without it.
    /// `to` has the types for the parameters of the wanted one, and `around` has those of the block that the function is in.
    pub fn bound_besides(
        &mut self,
        around: &Env,
        this: Option<TyId>,
        want: &Sig,
        have: &Sig,
        to: &[TyId],
    ) -> Option<(Symbol, String)> {
        let outer = around.generics.len();
        let own = have.generics.len() - outer;
        let first = want.generics.len() - own;
        if have.generics[outer..]
            .iter()
            .all(|param| param.bounds.is_empty())
        {
            return None;
        }
        let mut generics = have.generics.clone();
        for (param, wanted) in generics[outer..].iter_mut().zip(&want.generics[first..]) {
            param.bounds.clone_from(&wanted.bounds);
            for ty in param.bounds.iter_mut().flat_map(|(_, args)| args) {
                *ty = self.subst(*ty, to, this);
            }
        }
        let env = Env {
            module: around.module,
            generics: generics.into(),
            this_trait: None,
        };
        for (param, ty) in have.generics[outer..].iter().zip(&to[first..]) {
            for (of, args) in &param.bounds {
                if !self.implements(*ty, *of, args, &env) {
                    return Some((param.name, self.show_trait(*of, args)));
                }
            }
        }
        None
    }

    /// Finds new blocks that give a type a trait that it has, and adds them to `wrong`.
    fn overlaps(&mut self, wrong: &mut Set<ExtendId>) {
        let mut groups: Map<(TraitId, Head), Vec<u32>> = Map::default();
        for (i, implementation) in self.program.impls.iter().enumerate() {
            if let Some(head) = self.head(implementation.ty) {
                let group = groups.entry((implementation.of, head)).or_default();
                group.push(i as u32);
            }
        }
        let mut groups: Vec<_> = groups.into_iter().filter(|(_, g)| g.len() > 1).collect();
        groups.sort_by_key(|(_, g)| g[0]);
        let known = self.known.impls;
        let is_new = |(_, id): &(usize, &u32)| **id as usize >= known;
        for ((of, _), group) in groups {
            for (n, second) in group.iter().enumerate().filter(is_new) {
                for first in &group[..n] {
                    let a = &self.program.impls[*first as usize];
                    let b = &self.program.impls[*second as usize];
                    let b_ty = b.ty;
                    let (na, nb) = (a.generics.len(), b.generics.len());
                    // Together, as one type parameter can stand in the type and in the arguments of the trait.
                    // Its types follow from these, so they can't tell two apart.
                    let written = self.written_params(of);
                    let args = a
                        .args
                        .iter()
                        .copied()
                        .zip(b.args.iter().copied())
                        .take(written);
                    let pairs: Vec<_> = std::iter::once((a.ty, b_ty)).chain(args).collect();
                    if !self.can_be_same(&pairs, na, nb) {
                        continue;
                    }
                    let (first, second) = (
                        self.impl_blocks[*first as usize],
                        self.impl_blocks[*second as usize],
                    );
                    if wrong.contains(&first) || !wrong.insert(second) {
                        continue;
                    }
                    let (first, second) = (self.extends[first].span, self.extends[second].span);
                    let shown = self.show(b_ty);
                    let name = self.program.traits[of].name;
                    self.report(
                        Diagnostic::error(
                            "trait.overlap",
                            second,
                            format!("`{shown}` gets the trait `{name}` twice"),
                        )
                        .label(first, "the first time here"),
                    );
                    break;
                }
            }
        }
    }

    /// Whether the two types of each pair can stand for the same type, all at once. The first ones have type parameters of
    /// their own, and so have the second ones.
    pub fn can_be_same(
        &mut self,
        pairs: &[(TyId, TyId)],
        a_params: usize,
        b_params: usize,
    ) -> bool {
        let shifted: Vec<TyId> = (0..b_params)
            .map(|i| self.ty(Ty::Param((a_params + i) as u32, Symbol::EMPTY)))
            .collect();
        let mut bound = vec![None; a_params + b_params];
        pairs.iter().all(|(a, b)| {
            let b = self.subst(*b, &shifted, None);
            self.unify_both(*a, b, &mut bound)
        })
    }

    fn unify_both(&mut self, a: TyId, b: TyId, bound: &mut Vec<Option<TyId>>) -> bool {
        let follow = |this: &Self, mut ty: TyId, bound: &[Option<TyId>]| {
            while let Ty::Param(i, _) = this.kind(ty) {
                match bound[*i as usize] {
                    Some(next) if next != ty => ty = next,
                    _ => break,
                }
            }
            ty
        };
        let (a, b) = (follow(self, a, bound), follow(self, b, bound));
        if a == b || a == TypeTable::ERROR || b == TypeTable::ERROR {
            return true;
        }
        let all = |this: &mut Self, a: &[TyId], b: &[TyId], bound: &mut Vec<Option<TyId>>| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| this.unify_both(*a, *b, bound))
        };
        match (self.kind(a).clone(), self.kind(b).clone()) {
            (Ty::Param(i, _), _) => {
                let is_inside = self.stands_in(i, b, bound);
                bound[i as usize] = Some(b);
                !is_inside
            }
            (_, Ty::Param(i, _)) => {
                let is_inside = self.stands_in(i, a, bound);
                bound[i as usize] = Some(a);
                !is_inside
            }
            (Ty::Optional(a), Ty::Optional(b))
            | (Ty::List(a), Ty::List(b))
            | (Ty::Set(a), Ty::Set(b)) => self.unify_both(a, b, bound),
            (Ty::Map(a, b), Ty::Map(c, d)) => all(self, &[a, b], &[c, d], bound),
            (Ty::Tuple(a), Ty::Tuple(b)) => all(self, &a, &b, bound),
            (Ty::Struct(x, a), Ty::Struct(y, b)) => x == y && all(self, &a, &b, bound),
            (Ty::Enum(x, a), Ty::Enum(y, b)) => x == y && all(self, &a, &b, bound),
            (Ty::Opaque(x), Ty::Opaque(y)) => {
                let ((x, a), (y, b)) = (self.opaques[x].clone(), self.opaques[y].clone());
                x == y && all(self, &a, &b, bound)
            }
            (
                Ty::Func {
                    is_async: x,
                    params: a,
                    ret: r,
                },
                Ty::Func {
                    is_async: y,
                    params: b,
                    ret: s,
                },
            ) => x == y && all(self, &a, &b, bound) && self.unify_both(r, s, bound),
            _ => false,
        }
    }

    /// Whether a type parameter stands in a type, with what is known about others put in. No type contains itself, so the two
    /// can't be the same.
    fn stands_in(&self, param: u32, ty: TyId, bound: &[Option<TyId>]) -> bool {
        let mut seen: Set<TyId> = Set::default();
        let mut rest = vec![ty];
        while let Some(ty) = rest.pop() {
            if !seen.insert(ty) {
                continue;
            }
            match self.kind(ty) {
                Ty::Param(i, _) if *i == param => return true,
                Ty::Param(i, _) => rest.extend(bound[*i as usize]),
                Ty::Opaque(id) => rest.extend(&self.opaques[*id].1),
                kind => each_part(kind, &mut |part| rest.push(part)),
            }
        }
        false
    }

    // Bounds

    fn duty(&mut self, obligation: Obligation) {
        let env = Env {
            generics: obligation.generics.into(),
            this_trait: obligation.this_trait,
            ..Env::module(ModuleId(0))
        };
        match obligation.duty {
            Duty::Key(ty, span) => self.must_be_hashable(ty, span, "the keys of a map", &env),
            Duty::Item(ty, span) => self.must_be_hashable(ty, span, "the items of a set", &env),
            Duty::Applied(def, args, spans) => {
                let params = self.type_params(def);
                let mut is_wrong = false;
                for (i, param) in params.iter().enumerate() {
                    for (of, trait_args) in &param.bounds {
                        let trait_args = self.subst_all(trait_args, &args, None);
                        if self.implements(args[i], *of, &trait_args, &env) {
                            continue;
                        }
                        is_wrong = true;
                        if let Some(diagnostic) = self.not_binary(args[i], *of, spans[i], &env) {
                            self.report(diagnostic);
                            continue;
                        }
                        let shown = self.show(args[i]);
                        let name = self.show_trait(*of, &trait_args);
                        let diagnostic = Diagnostic::error(
                            "generic.bound",
                            spans[i],
                            format!(
                                "`{}` must have the trait `{name}`, and `{shown}` doesn't",
                                param.name
                            ),
                        );
                        let how = self.how_to_have(
                            diagnostic,
                            args[i],
                            (*of, &trait_args),
                            spans[i],
                            &env,
                        );
                        self.report(how);
                    }
                }
                let unknown =
                    params
                        .iter()
                        .zip(&args)
                        .position(|(param, arg)| match param.origin {
                            Origin::Of { param, .. } => {
                                *arg == TypeTable::ERROR && !self.has_error(args[param as usize])
                            }
                            _ => false,
                        });
                if let (Some(at), false) = (unknown, is_wrong) {
                    let name = params[at].name;
                    self.report(
                        Diagnostic::error(
                            "type.unknown",
                            spans[at],
                            format!("it isn't known here what `{name}` is"),
                        )
                        .note("what is given for the types of a trait can't need this declaration itself"),
                    );
                }
            }
        }
    }

    fn must_be_hashable(&mut self, ty: TyId, span: Span, what: &str, env: &Env) {
        if self.has(ty, Structural::Hashable, env) {
            return;
        }
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "generic.missing",
            span,
            format!("`{shown}` can't be hashed, so {what} can't have this type"),
        );
        let part = self.culprit(ty, Structural::Hashable, env);
        if let Some(part) = part {
            diagnostic = diagnostic.note(format!("it contains `{}`", self.show(part)));
        }
        diagnostic = self.with_bound(diagnostic, part.unwrap_or(ty), "Hashable", span);
        self.report(diagnostic);
    }

    /// A trait as it is written.
    pub fn show_trait(&self, of: TraitId, args: &[TyId]) -> String {
        let name = self.program.traits[of].name;
        let mut shown = Vec::new();
        for (param, arg) in self.program.traits[of].generics.iter().zip(args) {
            // `Self.Item`, but not `Self.Item.Key`, which follows from it.
            let own = param.name.as_str().strip_prefix("Self.");
            match (own, self.kind(*arg)) {
                (None, _) if param.is_written() => shown.push(self.show(*arg)),
                (_, Ty::Error | Ty::Param(..) | Ty::Infer(_)) | (None, _) => {}
                (Some(own), _) if own.contains('.') => {}
                (Some(own), _) => shown.push(format!("{own} = {}", self.show(*arg))),
            }
        }
        match shown.is_empty() {
            true => name.to_string(),
            false => format!("{name}<{}>", shown.join(", ")),
        }
    }

    // Names of members

    /// Reports members with the same name, except in the blocks of `wrong`.
    fn member_names_differ(&mut self, wrong: &Set<ExtendId>) {
        self.built_in_names();
        let mut clashes: Vec<(MemberId, MemberId)> = Vec::new();
        for ((_, name), ids) in &self.by_name {
            // A type can have several functions for a sign.
            if ids.len() < 2 || is_sign(name.as_str()) {
                continue;
            }
            let is_new = |(_, id): &(usize, &MemberId)| id.0 as usize >= self.known.members;
            for (n, second) in ids.iter().enumerate().filter(is_new) {
                for first in &ids[..n] {
                    clashes.push((*first, *second));
                }
            }
        }
        clashes.sort_unstable();
        let mut reported: Set<DefinitionId> = Set::default();
        for (first, second) in clashes {
            let (a, b) = (self.members[first], self.members[second]);
            if a.kind.is_for_values() != b.kind.is_for_values() || !self.can_meet(&a, &b) {
                continue;
            }
            if wrong.contains(&a.of) || wrong.contains(&b.of) {
                continue;
            }
            let (on_a, on_b) = (&self.extends[a.of], &self.extends[b.of]);
            let (own_a, own_b) = (on_a.own, on_b.own);
            let (ty_a, n_a) = (on_a.ty, on_a.generics.len());
            let (ty_b, n_b) = (on_b.ty, on_b.generics.len());
            if a.of != b.of && !self.can_be_same(&[(ty_a, ty_b)], n_a, n_b) {
                continue;
            }
            if !own_a && !own_b && a.of != b.of && self.can_tell_apart(&a, &b) {
                continue;
            }
            // The later one is reported, or the one that isn't in the type itself. A package can't know what those have that use it.
            let package = |member: &Member| self.modules[self.extends[member.of].module].package;
            let is_below = self.project.depends_on(package(&a), package(&b));
            let (first, second) = if own_b && !own_a || !own_a && is_below {
                (b, a)
            } else {
                (a, b)
            };
            if !reported.insert(second.def) {
                continue;
            }
            // `number` and `from` of an enum with numbers are written nowhere.
            let is_made = |member: &Member| member.span.start == member.span.end;
            if a.of == b.of && is_made(&first) != is_made(&second) {
                let written = if is_made(&first) { second } else { first };
                let name = written.name;
                self.report(
                    Diagnostic::error(
                        "type.duplicate_member",
                        written.span,
                        format!("the name `{name}` is taken here"),
                    )
                    .note(if name == sym().from {
                        "an enum whose cases have numbers has `from`, which finds the case of a number"
                    } else {
                        "an enum whose cases have numbers has `number`, which is the one of a case"
                    }),
                );
            } else if a.of == b.of {
                self.report(
                    Diagnostic::error(
                        "type.duplicate_member",
                        second.span,
                        format!("there is already a member with the name `{}`", second.name),
                    )
                    .label(first.span, "the first one is here"),
                );
            } else {
                let shown = self.show(self.extends[second.of].ty);
                self.report_clash(
                    Diagnostic::error(
                        "extend.clash",
                        second.span,
                        format!(
                            "`{shown}` already has a member with the name `{}`",
                            second.name
                        ),
                    )
                    .label(first.span, "the other one is here"),
                    first.of,
                    second.of,
                );
            }
        }
    }

    /// Says what to do if both members are there for the same trait, as in `extend Id: From<int>` and `extend Id: From<string>`.
    fn report_clash(&mut self, clash: Diagnostic, first: ExtendId, second: ExtendId) {
        let of = |id: ExtendId| self.extends[id].implements.as_ref().map(|(of, _)| *of);
        let is_same = of(first).is_some() && of(first) == of(second);
        self.report(match is_same {
            true => clash.note(
                "a type has the functions of a trait only once; functions of its own have different names, such as `from_text`",
            ),
            false => clash,
        });
    }

    /// Members that the language gives to types can't be declared again.
    fn built_in_names(&mut self) {
        let mut wrong = Vec::new();
        for name in [sym().with, sym().name, sym().cases] {
            for ((head, _), ids) in self.by_name.iter().filter(|((_, n), _)| *n == name) {
                let new = ids.iter().filter(|id| id.0 as usize >= self.known.members);
                for id in new {
                    let member = self.members[*id];
                    let values = member.kind.is_for_values();
                    let taken = match head {
                        Head::Struct(_) => values && name == sym().with,
                        Head::Enum(e) if self.is_plain_enum(*e) => {
                            values && name == sym().name || !values && name == sym().cases
                        }
                        _ => false,
                    };
                    if taken {
                        wrong.push((member, *head));
                    }
                }
            }
        }
        wrong.sort_by_key(|(m, _)| m.span);
        for (member, head) in wrong {
            let what = match head {
                Head::Struct(_) => "every struct has `with`, which gives a changed copy",
                _ if member.name == sym().cases => {
                    "an enum without payloads has `cases`, the list of its cases"
                }
                _ => "a value of an enum without payloads has `name`, the name of its case",
            };
            self.report(
                Diagnostic::error(
                    "type.duplicate_member",
                    member.span,
                    format!("the name `{}` is taken here", member.name),
                )
                .note(what),
            );
        }
    }

    /// Where a member can be seen.
    fn seen(&self, member: &Member) -> Visibility {
        let extend = &self.extends[member.of];
        match member.is_private {
            true => Visibility::Module(extend.module),
            false => extend.seen,
        }
    }

    /// Whether two members can be seen in one place.
    fn can_meet(&self, a: &Member, b: &Member) -> bool {
        use Visibility as V;
        match (self.seen(a), self.seen(b)) {
            (V::Everywhere, _) | (_, V::Everywhere) | (V::Users(_), V::Users(_)) => true,
            (V::Users(p), V::Package(q)) | (V::Package(q), V::Users(p)) => {
                p == q || self.project.depends_on(q, p)
            }
            (users @ V::Users(_), V::Module(m)) | (V::Module(m), users @ V::Users(_)) => {
                self.is_visible(users, m)
            }
            (V::Package(p), V::Package(q)) => p == q,
            (V::Module(m), V::Module(n)) => m == n,
            (V::Package(p), V::Module(m)) | (V::Module(m), V::Package(p)) => {
                self.modules[m].package == p
            }
        }
    }

    /// Whether no call fits both of two functions.
    fn can_tell_apart(&self, a: &Member, b: &Member) -> bool {
        let func = |m: &Member| match m.kind {
            MemberKind::Func(f) | MemberKind::Mutating(f) | MemberKind::Static(f) => Some(f),
            _ => None,
        };
        let (Some(a), Some(b)) = (func(a), func(b)) else {
            return false;
        };
        self.sig(a).can_tell_apart(&self.sig(b))
    }

    /// Whether a function belongs to the standard library.
    pub fn is_std_func(&self, func: FuncId) -> bool {
        self.modules[self.funcs[func].module].package == STD_PACKAGE
    }
}
