//! What must hold between declarations: implementations are complete and don't overlap, members have different names,
//! types are finite, and exported declarations only name exported types.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, FuncId, Impl, StructId, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, TypeMember};

use crate::checker::Checker;
use crate::decl::{ExtendId, Head, Member, MemberId, MemberKind, ModuleId, Structural, Visibility};
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;
use crate::project::STD_PACKAGE;
use crate::syms::sym;
use crate::text::list_of_names;
use crate::types::{Duty, Obligation};

/// What a type contains, with the places where that is written.
type Parts = Vec<Vec<(TyId, Option<Span>)>>;

/// What is known about types while looking for those that never end.
#[derive(Default)]
struct Ends {
    finite: Set<TyId>,
    /// Generic types with ever larger types in them. Looking for their end once is enough.
    growing: Set<TyId>,
    reported: Set<TyId>,
}

/// The shortest way from a type back to itself through parts without which there is no value.
fn circle(
    ty: TyId,
    parts: &Map<TyId, Parts>,
    finite: &Set<TyId>,
) -> Option<Vec<(TyId, Option<Span>)>> {
    let mut from: Map<TyId, (TyId, Option<Span>)> = Map::default();
    let mut order = vec![ty];
    let mut next = 0;
    while !from.contains_key(&ty) {
        let at = *order.get(next)?;
        next += 1;
        for (part, span) in parts.get(&at).into_iter().flatten().flatten() {
            if !finite.contains(part) && !from.contains_key(part) {
                from.insert(*part, (at, *span));
                order.push(*part);
            }
        }
    }
    let mut path = vec![from[&ty]];
    while path[path.len() - 1].0 != ty {
        path.push(from[&path[path.len() - 1].0]);
    }
    path.reverse();
    Some(path)
}

impl<'a> Checker<'a> {
    pub fn declarations(&mut self) {
        self.codable_structs();
        let mut wrong: Set<ExtendId> = Set::default();
        for id in (0..self.extends.len()).map(|i| ExtendId(i as u32)) {
            if self.extends[id].implements.is_some() && !self.implementation(id) {
                wrong.insert(id);
            }
        }
        self.overlaps(&mut wrong);
        for duty in std::mem::take(&mut self.obligations) {
            self.duty(duty);
        }
        self.infinite_types();
        self.member_names_differ(&wrong);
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
    fn implementation(&mut self, block: ExtendId) -> bool {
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
        let mut missing: Vec<FuncId> = Vec::new();
        for method in &methods {
            let name = self.sig(*method).name;
            let own = self.member_of_block(block, ty, name);
            match own.and_then(|m| self.members[m].kind.func().map(|f| (m, f))) {
                Some((_, func)) => {
                    if self.same_signature(block, &args, *method, func) {
                        chosen.push(func);
                    } else {
                        // Reported. The trait's own function keeps the rest consistent.
                        chosen.push(*method);
                    }
                }
                None => {
                    let has_default = self.funcs[*method].source.func();
                    if has_default.is_none_or(|f| f.body.is_none()) {
                        missing.push(*method);
                    }
                    chosen.push(*method);
                }
            }
        }
        for member in &ast.members {
            let name = match member {
                TypeMember::Func(f) => f.name,
                TypeMember::Const { decl: c, .. } => c.name,
                TypeMember::Computed { name, .. } => *name,
            };
            let known = methods.iter().any(|m| self.sig(*m).name == name.name);
            if !known || !matches!(member, TypeMember::Func(_)) {
                let names = list_of_names(methods.iter().map(|m| self.sig(*m).name));
                self.report(
                    Diagnostic::error(
                        "trait.missing_function",
                        name.span,
                        format!("the trait `{trait_name}` has no function `{}`", name.name),
                    )
                    .note(format!(
                        "it has {names}; other members go into an `extend {shown}` without a trait"
                    )),
                );
            }
        }
        if !missing.is_empty() {
            let names = list_of_names(missing.iter().map(|m| self.sig(*m).name));
            let mut diagnostic = Diagnostic::error(
                "trait.missing_function",
                span,
                format!("`{shown}` lacks {names} for the trait `{trait_name}`"),
            )
            .label(self.program.funcs[missing[0]].span, "asked for here");
            if let Some((at, text)) = self.stubs(ast, &missing, &args, ty) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "add what is missing, to be written",
                    at,
                    text,
                );
            }
            self.report(diagnostic);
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
        allowed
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
            })
            .max()
            .unwrap_or(extend.implements.as_ref()?.span.end);
        let close = after as usize + text[after as usize..].find('}')?;
        let mut out = String::new();
        for func in missing {
            let sig = self.sig(*func);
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
        let mut fix = None;
        if problem.is_none() {
            for (a, b) in want.params.iter().zip(&have.params) {
                let ty = self.subst(a.ty, &to, Some(this));
                if a.name != b.name && a.name != Symbol::EMPTY {
                    problem = Some((
                        b.span,
                        format!("this parameter must be called `{}`", a.name),
                    ));
                    break;
                }
                if ty != b.ty && !self.has_error(ty) && !self.has_error(b.ty) {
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
                if let Some(written) = written {
                    fix = Some((written, shown.clone()));
                }
                problem = Some((
                    written.unwrap_or(place),
                    format!("the result of `{}` must be `{shown}`", want.name),
                ));
            }
        }
        let Some((span, message)) = problem else {
            return true;
        };
        let mut diagnostic = Diagnostic::error("trait.missing_function", span, message)
            .label(first, format!("`{trait_name}` is declared here"));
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

    /// Finds blocks that give the same trait to the same type, and adds the later ones to `wrong`.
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
        for ((of, _), group) in groups {
            for (n, second) in group.iter().enumerate() {
                for first in &group[..n] {
                    let a = &self.program.impls[*first as usize];
                    let b = &self.program.impls[*second as usize];
                    let (a_ty, b_ty) = (a.ty, b.ty);
                    let (a_args, b_args) = (a.args.clone(), b.args.clone());
                    let (na, nb) = (a.generics.len(), b.generics.len());
                    if !self.can_be_same(a_ty, na, b_ty, nb) {
                        continue;
                    }
                    let mut same = true;
                    for (a, b) in a_args.iter().zip(&b_args) {
                        same &= self.can_be_same(*a, na, *b, nb);
                    }
                    if !same {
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

    /// Whether two types with type parameters of their own can stand for the same type.
    fn can_be_same(&mut self, a: TyId, a_params: usize, b: TyId, b_params: usize) -> bool {
        let shifted: Vec<TyId> = (0..b_params)
            .map(|i| self.ty(Ty::Param((a_params + i) as u32, Symbol::EMPTY)))
            .collect();
        let b = self.subst(b, &shifted, None);
        let mut bound = vec![None; a_params + b_params];
        self.unify_both(a, b, &mut bound)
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
                bound[i as usize] = Some(b);
                true
            }
            (_, Ty::Param(i, _)) => {
                bound[i as usize] = Some(a);
                true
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

    // Bounds

    fn duty(&mut self, obligation: Obligation) {
        let env = Env {
            generics: obligation.generics.into(),
            ..Env::module(ModuleId(0))
        };
        match obligation.duty {
            Duty::Key(ty, span) => self.must_be_hashable(ty, span, "the keys of a map", &env),
            Duty::Item(ty, span) => self.must_be_hashable(ty, span, "the items of a set", &env),
            Duty::Applied(def, args, spans) => {
                for (i, param) in self.type_params(def).into_iter().enumerate() {
                    for (of, trait_args) in &param.bounds {
                        let trait_args = self.subst_all(trait_args, &args, None);
                        if self.implements(args[i], *of, &trait_args, &env) {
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
                        let how = self.with_trait(
                            diagnostic,
                            args[i],
                            (*of, &trait_args),
                            spans[i],
                            &env,
                        );
                        self.report(how);
                    }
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
        if args.is_empty() {
            return name.to_string();
        }
        let args: Vec<String> = args.iter().map(|a| self.show(*a)).collect();
        format!("{name}<{}>", args.join(", "))
    }

    // Finite types

    fn infinite_types(&mut self) {
        let mut ends = Ends::default();
        let structs = (0..self.structs.len()).map(|i| Head::Struct(StructId(i as u32)));
        let enums = (0..self.enums.len()).map(|i| Head::Enum(EnumId(i as u32)));
        for head in structs.chain(enums).collect::<Vec<_>>() {
            let (ty, ast_name) = match head {
                Head::Struct(id) => (self.struct_type(id), self.structs[id].ast.name),
                Head::Enum(id) => match self.enums[id].ast {
                    Some(ast) => (self.enum_type(id), ast.name),
                    None => continue,
                },
                _ => continue,
            };
            if !ends.reported.contains(&ty) {
                self.finite_type(ty, ast_name, &mut ends);
            }
        }
    }

    /// Reports a type that would never end, for one that is made after the others.
    pub fn has_end(&mut self, ty: TyId, name: ast::Ident) {
        self.finite_type(ty, name, &mut Ends::default());
    }

    fn finite_type(&mut self, ty: TyId, name: ast::Ident, ends: &mut Ends) {
        let parts = self.all_parts(ty, ends);
        if ends.finite.contains(&ty) {
            return;
        }
        // Only types on the circle are reported, and once for all of them.
        let Some(path) = circle(ty, &parts, &ends.finite) else {
            return;
        };
        for (step, _) in &path {
            ends.reported.insert(*step);
        }
        let through: Vec<String> = path.iter().map(|(ty, _)| self.show(*ty)).collect();
        let mut diagnostic = Diagnostic::error(
            "type.infinite",
            name.span,
            if path.len() == 1 {
                format!(
                    "every `{}` would contain another one, without end",
                    name.name
                )
            } else {
                format!(
                    "every `{}` would contain another one, through {}",
                    name.name,
                    list_of_names(through[1..].iter())
                )
            },
        );
        if let Some((_, Some(span))) = path.first() {
            diagnostic = diagnostic
                .label(*span, "this part")
                .note("an optional or a list can be empty, which ends it")
                .fix(
                    FixStatus::Likely,
                    "make this part optional",
                    span.at_end(),
                    "?",
                );
        }
        self.report(diagnostic);
    }

    /// The types that every value of a type contains, with the places where they are written. For an enum these are lists,
    /// of which one is enough.
    fn contained(&mut self, ty: TyId) -> Parts {
        match self.kind(ty).clone() {
            Ty::Struct(id, args) => {
                let ast = self.structs[id].ast;
                let fields: Vec<TyId> = self.program.structs[id]
                    .fields
                    .iter()
                    .map(|f| f.ty)
                    .collect();
                let fields = self.subst_all(&fields, &args, None);
                let spans = ast.fields.iter().map(|f| Some(f.ty.span));
                vec![fields.into_iter().zip(spans).collect()]
            }
            Ty::Enum(id, args) => {
                let ast = self.enums[id].ast;
                let mut cases = Vec::new();
                for i in 0..self.program.enums[id].cases.len() {
                    let payload = &self.program.enums[id].cases[i].payload;
                    let parts: Vec<TyId> = payload.iter().map(|(_, ty)| *ty).collect();
                    let parts = self.subst_all(&parts, &args, None);
                    let written = ast.map_or(&[][..], |ast| &ast.cases[i].payload);
                    let spans = (0..parts.len()).map(|i| written.get(i).map(|part| part.ty.span));
                    cases.push(parts.into_iter().zip(spans).collect());
                }
                if cases.is_empty() {
                    cases.push(Vec::new());
                }
                cases
            }
            Ty::Tuple(parts) => vec![parts.into_iter().map(|p| (p, None)).collect()],
            Ty::Refined(id) => vec![vec![(self.program.refined[id].base, None)]],
            _ => vec![Vec::new()],
        }
    }

    /// Everything that a type contains, also inside of its parts, without what has an end. That is added to what is known.
    ///
    /// A generic type can contain itself with ever larger types, and then there is no end to find. So this stops somewhere.
    fn all_parts(&mut self, ty: TyId, ends: &mut Ends) -> Map<TyId, Parts> {
        const MOST_TYPES: usize = 10_000;
        const DEEPEST: usize = 100;
        let mut all = Map::default();
        let mut order = vec![(ty, 0)];
        let mut next = 0;
        let mut gave_up = false;
        while let Some(&(at, depth)) = order.get(next) {
            next += 1;
            if !matches!(
                self.kind(at),
                Ty::Struct(..) | Ty::Enum(..) | Ty::Tuple(_) | Ty::Refined(_)
            ) {
                ends.finite.insert(at);
            }
            if ends.finite.contains(&at)
                || all.contains_key(&at)
                || at != ty && ends.growing.contains(&at)
            {
                continue;
            }
            if depth > DEEPEST || all.len() == MOST_TYPES {
                gave_up = true;
                continue;
            }
            let parts = self.contained(at);
            order.extend(parts.iter().flatten().map(|(part, _)| (*part, depth + 1)));
            all.insert(at, parts);
        }
        let finite = &mut ends.finite;
        // Most parts come after what contains them.
        loop {
            let before = all.len();
            for (at, _) in order.iter().rev() {
                let has_end = |parts: &Parts| {
                    let mut choices = parts.iter();
                    choices.any(|parts| parts.iter().all(|(part, _)| finite.contains(part)))
                };
                if all.get(at).is_some_and(has_end) {
                    finite.insert(*at);
                    all.remove(at);
                }
            }
            if all.len() == before {
                break;
            }
        }
        if gave_up {
            let is_generic = |ty: &TyId| matches!(self.kind(*ty), Ty::Struct(_, args) | Ty::Enum(_, args) if !args.is_empty());
            ends.growing
                .extend(all.keys().copied().filter(|ty| is_generic(ty)));
        }
        all
    }

    // Names of members

    /// Reports members with the same name, except in the blocks of `wrong`.
    fn member_names_differ(&mut self, wrong: &Set<ExtendId>) {
        self.built_in_names();
        let mut clashes: Vec<(MemberId, MemberId)> = Vec::new();
        for ids in self.by_name.values() {
            if ids.len() < 2 {
                continue;
            }
            for (n, second) in ids.iter().enumerate() {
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
            if a.of != b.of && !self.can_be_same(ty_a, n_a, ty_b, n_b) {
                continue;
            }
            if !own_a && !own_b && a.of != b.of && self.can_tell_apart(&a, &b) {
                continue;
            }
            // The later one is reported, or the one that isn't in the type itself.
            let (first, second) = if own_b && !own_a { (b, a) } else { (a, b) };
            if !reported.insert(second.def) {
                continue;
            }
            if a.of == b.of {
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
                self.report(
                    Diagnostic::error(
                        "extend.clash",
                        second.span,
                        format!(
                            "`{shown}` already has a member with the name `{}`",
                            second.name
                        ),
                    )
                    .label(first.span, "the other one is here"),
                );
            }
        }
    }

    /// Members that the language gives to types can't be declared again.
    fn built_in_names(&mut self) {
        let mut wrong = Vec::new();
        for name in [sym().with, sym().name, sym().cases] {
            for ((head, _), ids) in self.by_name.iter().filter(|((_, n), _)| *n == name) {
                for id in ids {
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
        let (a, b) = (self.sig(a), self.sig(b));
        let least = |s: &crate::decl::Sig| s.params.iter().filter(|p| !p.has_default).count();
        if least(&a) > b.params.len() || least(&b) > a.params.len() {
            return true;
        }
        let has_own_label = |s: &crate::decl::Sig, other: &crate::decl::Sig| {
            s.params.iter().any(|p| {
                !p.has_default
                    && p.name != Symbol::EMPTY
                    && !other.params.iter().any(|q| q.name == p.name)
            })
        };
        has_own_label(&a, &b) || has_own_label(&b, &a)
    }

    /// Whether a function belongs to the standard library.
    pub fn is_std_func(&self, func: FuncId) -> bool {
        self.modules[self.funcs[func].module].package == STD_PACKAGE
    }
}
