//! What must hold between declarations: implementations are complete and don't overlap, members have different names,
//! types are finite, and exported declarations only name exported types.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, FuncId, Impl, StructId, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ItemKind, TypeKind, TypeMember};

use crate::checker::{Checker, GlobalState};
use crate::decl::{
    Def, ExtendId, Head, Member, MemberId, MemberKind, ModuleId, Owner, Structural, TypeDef,
    TypeParams, Visibility,
};
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;
use crate::project::STD_PACKAGE;
use crate::syms::sym;
use crate::text::list_of_names;
use crate::types::{Duty, Obligation, TypeScope};

impl<'a> Checker<'a> {
    pub fn declarations(&mut self) {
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
                TypeMember::Const(_, c) => c.name,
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
                TypeMember::Const(_, c) => c.value.span.end,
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
            diagnostic =
                diagnostic.fix(FixStatus::Likely, format!("change it to `{text}`"), at, text);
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
                    let (first, second) = (self.impl_blocks[*first as usize], self.impl_blocks[*second as usize]);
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
                        self.report(
                            Diagnostic::error(
                                "generic.bound",
                                spans[i],
                                format!("`{}` must have the trait `{name}`, and `{shown}` doesn't", param.name),
                            )
                            .note(self.how_to_get(args[i], *of)),
                        );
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
        if let Some(part) = self.culprit(ty, Structural::Hashable, env) {
            diagnostic = diagnostic.note(format!("it contains `{}`", self.show(part)));
        }
        if let Ty::Param(_, name) = self.kind(ty) {
            diagnostic = diagnostic.note(format!("a bound asks for it: `{name}: Hashable`"));
        }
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

    /// How a type can get a trait, for a note.
    pub fn how_to_get(&self, ty: TyId, of: TraitId) -> String {
        let name = self.program.traits[of].name;
        match self.kind(ty) {
            Ty::Param(_, param) => format!("a bound asks for it: `{param}: {name}`"),
            _ if Structural::of(of).is_some() => {
                format!("a type has `{name}` when all its parts do; functions, views and handles don't")
            }
            _ => format!("`extend {}: {name} {{ … }}` gives it", self.show(ty)),
        }
    }

    // Finite types

    fn infinite_types(&mut self) {
        let mut finite = Set::default();
        let mut reported: Set<TyId> = Set::default();
        let structs = (0..self.structs.len()).map(|i| Head::Struct(StructId(i as u32)));
        let enums = (0..self.enums.len()).map(|i| Head::Enum(EnumId(i as u32)));
        for head in structs.chain(enums).collect::<Vec<_>>() {
            let (ty, ast_name) = match head {
                Head::Struct(id) => (self.struct_type(id), self.structs[id].ast.name),
                Head::Enum(id) => (self.enum_type(id), self.enums[id].ast.name),
                _ => continue,
            };
            if reported.contains(&ty) || self.is_finite(ty, &mut Vec::new(), &mut finite) {
                continue;
            }
            // Only types on the circle are reported, and once for all of them.
            let mut path = Vec::new();
            if !self.circle(ty, ty, &mut path, &mut finite) {
                continue;
            }
            for (step, _) in &path {
                reported.insert(*step);
            }
            let through: Vec<String> = path.iter().map(|(ty, _)| self.show(*ty)).collect();
            let mut diagnostic = Diagnostic::error(
                "type.infinite",
                ast_name.span,
                if path.len() == 1 {
                    format!("every `{}` would contain another one, without end", ast_name.name)
                } else {
                    format!(
                        "every `{}` would contain another one, through {}",
                        ast_name.name,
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
    }

    /// The types that every value of a type contains, with the places where they are written. For an enum these are lists,
    /// of which one is enough.
    fn contained(&mut self, ty: TyId) -> Vec<Vec<(TyId, Option<Span>)>> {
        match self.kind(ty).clone() {
            Ty::Struct(id, args) => {
                let ast = self.structs[id].ast;
                let fields: Vec<TyId> =
                    self.program.structs[id].fields.iter().map(|f| f.ty).collect();
                let fields = self.subst_all(&fields, &args, None);
                let spans = ast.fields.iter().map(|f| Some(f.ty.span));
                vec![fields.into_iter().zip(spans).collect()]
            }
            Ty::Enum(id, args) => {
                let ast = self.enums[id].ast;
                let mut cases = Vec::new();
                for (i, case) in ast.cases.iter().enumerate() {
                    let payload = &self.program.enums[id].cases[i].payload;
                    let parts: Vec<TyId> = payload.iter().map(|(_, ty)| *ty).collect();
                    let parts = self.subst_all(&parts, &args, None);
                    let spans = case.payload.iter().map(|(_, ty)| Some(ty.span));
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

    fn is_finite(&mut self, ty: TyId, open: &mut Vec<TyId>, finite: &mut Set<TyId>) -> bool {
        if !matches!(
            self.kind(ty),
            Ty::Struct(..) | Ty::Enum(..) | Ty::Tuple(_) | Ty::Refined(_)
        ) || finite.contains(&ty)
        {
            return true;
        }
        if open.contains(&ty) || open.len() > 100 {
            return false;
        }
        open.push(ty);
        let choices = self.contained(ty);
        let result = choices
            .iter()
            .any(|parts| parts.iter().all(|(p, _)| self.is_finite(*p, open, finite)));
        open.pop();
        if result {
            finite.insert(ty);
        }
        result
    }

    /// Finds a way from `at` back to `to` through parts without which there is no value.
    fn circle(
        &mut self,
        at: TyId,
        to: TyId,
        path: &mut Vec<(TyId, Option<Span>)>,
        finite: &mut Set<TyId>,
    ) -> bool {
        if path.len() > 100 || path.iter().any(|(step, _)| *step == at) {
            return false;
        }
        for part in self.contained(at).into_iter().flatten() {
            if part.0 != to && self.is_finite(part.0, &mut Vec::new(), finite) {
                continue;
            }
            path.push((at, part.1));
            if part.0 == to || self.circle(part.0, to, path, finite) {
                return true;
            }
            path.pop();
        }
        false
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
                        format!("`{shown}` already has a member with the name `{}`", second.name),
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
                            values && name == sym().name
                                || !values && name == sym().cases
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

    /// Whether two members can be seen in one place.
    fn can_meet(&self, a: &Member, b: &Member) -> bool {
        use Visibility as V;
        match (self.extends[a.of].seen, self.extends[b.of].seen) {
            (V::Everywhere, _) | (_, V::Everywhere) => true,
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

    // Exports

    fn private_types(&mut self) {
        for module in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            let ast = self.modules[module].ast;
            for item in ast.items.iter().filter(|i| i.exported) {
                self.exported_item(module, &item.kind);
            }
        }
    }

    fn exported_item(&mut self, module: ModuleId, item: &'a ItemKind) {
        let scope = TypeScope::module(module);
        match item {
            ItemKind::Const(c) => {
                if let Some(ty) = &c.ty {
                    self.no_private(ty, &scope, &[]);
                }
            }
            ItemKind::Func(f) => self.no_private_in_func(f, &scope, &[]),
            ItemKind::Struct(s) => {
                self.no_private_bounds(&s.generics, &scope);
                for field in &s.fields {
                    self.no_private(&field.ty, &scope, &s.generics);
                }
                self.no_private_in_members(&s.members, &scope, &s.generics);
            }
            ItemKind::Enum(e) => {
                self.no_private_bounds(&e.generics, &scope);
                for (_, ty) in e.cases.iter().flat_map(|c| &c.payload) {
                    self.no_private(ty, &scope, &e.generics);
                }
                self.no_private_in_members(&e.members, &scope, &e.generics);
            }
            ItemKind::Alias(a) => {
                if let Some(ty) = &a.ty {
                    self.no_private(ty, &scope, &a.generics);
                }
            }
            ItemKind::Trait(t) => {
                self.no_private_bounds(&t.generics, &scope);
                for f in &t.funcs {
                    self.no_private_in_func(f, &scope, &t.generics);
                }
            }
            ItemKind::Extend(e) => {
                self.no_private_bounds(&e.generics, &scope);
                self.no_private_in_members(&e.members, &scope, &e.generics);
            }
            ItemKind::Context(c) => self.no_private(&c.ty, &scope, &[]),
            ItemKind::Service(s) if s.implements.is_none() => {
                for member in &s.members {
                    match &member.kind {
                        ast::MemberKind::Func(f) => self.no_private_in_func(f, &scope, &[]),
                        ast::MemberKind::State(d) | ast::MemberKind::Computed { decl: d, .. } => {
                            if let Some(ty) = &d.ty {
                                self.no_private(ty, &scope, &[]);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn no_private_in_members(
        &mut self,
        members: &'a [TypeMember],
        scope: &TypeScope,
        generics: &[ast::Generic],
    ) {
        for member in members {
            match member {
                TypeMember::Func(f) => self.no_private_in_func(f, scope, generics),
                TypeMember::Const(_, c) => {
                    if let Some(ty) = &c.ty {
                        self.no_private(ty, scope, generics);
                    }
                }
                TypeMember::Computed { ty, .. } => self.no_private(ty, scope, generics),
            }
        }
    }

    fn no_private_bounds(&mut self, generics: &'a [ast::Generic], scope: &TypeScope) {
        for bound in generics.iter().flat_map(|g| &g.bounds) {
            self.no_private(bound, scope, generics);
        }
    }

    fn no_private_in_func(
        &mut self,
        f: &'a ast::Func,
        scope: &TypeScope,
        outer: &[ast::Generic],
    ) {
        self.no_private_bounds(&f.generics, scope);
        let all: Vec<ast::Generic> = outer.iter().chain(&f.generics).cloned().collect();
        for ty in f.params.iter().filter_map(|p| p.ty.as_ref()).chain(&f.ret) {
            self.no_private(ty, scope, &all);
        }
        for need in &f.needs {
            let entry = self.lookup(scope.module, need.name);
            if let Some(entry) = entry
                && entry.import.is_none()
                && !entry.exported
                && matches!(entry.def, Def::Service(_) | Def::Context(_))
            {
                self.private(need.span, need.name, entry.span, entry.def);
            }
        }
    }

    /// Reports types that aren't exported in a type that users of the module see.
    fn no_private(&mut self, ty: &ast::Type, scope: &TypeScope, generics: &[ast::Generic]) {
        match &ty.kind {
            TypeKind::Named(path, args) => {
                for arg in args {
                    self.no_private(arg, scope, generics);
                }
                let [name] = path.parts[..] else {
                    return;
                };
                if generics.iter().any(|g| g.name.name == name.name) {
                    return;
                }
                if let Some(entry) = self.lookup(scope.module, name.name)
                    && entry.import.is_none()
                    && !entry.exported
                    && matches!(entry.def, Def::Type(_) | Def::Trait(_))
                {
                    self.private(name.span, name.name, entry.span, entry.def);
                }
            }
            TypeKind::Optional(inner) => self.no_private(inner, scope, generics),
            TypeKind::Tuple(parts) => {
                for part in parts {
                    self.no_private(part, scope, generics);
                }
            }
            TypeKind::Func { params, ret, .. } => {
                for part in params.iter().chain([&**ret]) {
                    self.no_private(part, scope, generics);
                }
            }
            TypeKind::Error => {}
        }
    }

    fn private(&mut self, span: Span, name: Symbol, declared: Span, def: Def) {
        let what = match def {
            Def::Trait(_) => "trait",
            Def::Service(_) => "service",
            Def::Context(_) => "context",
            _ => "type",
        };
        let mut diagnostic = Diagnostic::error(
            "export.private_type",
            span,
            format!("this is exported, but the {what} `{name}` in it isn't, so others couldn't name it"),
        )
        .label(declared, format!("`{name}` is declared here"));
        let module = self.modules.iter().find(|m| m.file == declared.file);
        let item = module.and_then(|m| {
            m.ast
                .items
                .iter()
                .find(|i| i.span.start <= declared.start && declared.end <= i.span.end)
        });
        if let Some(item) = item {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("export `{name}` too"),
                item.span.at_start(),
                "export ",
            );
        }
        self.report(diagnostic);
    }

    /// Constants without a written type can have one that isn't exported.
    pub fn private_types_of_constants(&mut self) {
        let mut found = Vec::new();
        for (id, info) in self.globals.iter_enumerated() {
            let exported = match info.owner {
                Some(_) => false,
                None => self.modules[info.module]
                    .names
                    .get(&info.ast.name.name)
                    .is_some_and(|e| e.exported),
            };
            if exported && info.ast.ty.is_none() && info.state == GlobalState::Done {
                found.push((info.ast.name.span, self.program.globals[id].ty));
            }
        }
        for (span, ty) in found {
            let mut hidden = None;
            self.each_declared(ty, &mut |def, name, declared, exported| {
                if !exported && hidden.is_none() {
                    hidden = Some((def, name, declared));
                }
            });
            if let Some((def, name, declared)) = hidden {
                self.private(span, name, declared, def);
            }
        }
    }

    /// Calls `f` for the declared types in a type, with name, place and whether they are exported.
    fn each_declared(&self, ty: TyId, f: &mut dyn FnMut(Def, Symbol, Span, bool)) {
        let kind = self.kind(ty);
        match kind {
            Ty::Struct(id, _) => {
                let p = &self.structs[*id];
                f(
                    Def::Type(TypeDef::Struct(*id)),
                    p.ast.name.name,
                    p.ast.name.span,
                    p.exported,
                );
            }
            Ty::Enum(id, _) => {
                let p = &self.enums[*id];
                f(
                    Def::Type(TypeDef::Enum(*id)),
                    p.ast.name.name,
                    p.ast.name.span,
                    p.exported,
                );
            }
            Ty::Refined(id) => {
                let p = &self.refined[*id];
                f(Def::Error, p.ast.name.name, p.ast.name.span, p.exported);
            }
            _ => {}
        }
        crate::checker::each_part(kind, &mut |part| self.each_declared(part, f));
    }

    /// Whether a function belongs to the standard library.
    pub fn is_std_func(&self, func: FuncId) -> bool {
        self.modules[self.funcs[func].module].package == STD_PACKAGE
    }

    /// The names of type parameters that code in a block sees.
    pub fn names_of_owner(&self, owner: Owner) -> TypeParams {
        match owner {
            Owner::Extend(id) => self.extends[id].names.clone(),
            Owner::Trait(id) => self.trait_names[id].clone(),
            _ => TypeParams::from([]),
        }
    }
}
