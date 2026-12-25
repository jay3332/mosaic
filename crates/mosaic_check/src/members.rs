//! Finding members of types.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, FuncId, GenericParam, StructId, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::Ident;

use crate::body::{COLORS, is_color_name};
use crate::checker::Checker;
use crate::decl::{Def, Head, Member, MemberId, MemberKind, ModuleId, TypeDef, Visibility};
use crate::suggest::{OWN_THEME, Use, foreign, foreign_where};
use crate::syms::sym;
use crate::text::{list_of_names, similar};

/// Where code stands, as far as types and members are concerned.
#[derive(Clone, Debug)]
pub(crate) struct Env {
    pub module: ModuleId,
    /// Type parameters around the code, whose bounds say what they can do.
    pub generics: Arc<[GenericParam]>,
    /// In a trait, that trait: `Self` has its functions.
    pub this_trait: Option<TraitId>,
}

impl Env {
    pub fn module(module: ModuleId) -> Self {
        Self {
            module,
            generics: Arc::from([]),
            this_trait: None,
        }
    }
}

/// How a member is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Written {
    /// `value.name`, `Type.name`
    Dotted,
    /// `name`, in a function of the type
    Alone,
}

/// A member that a name can mean.
#[derive(Clone, Debug)]
pub(crate) enum Candidate {
    Member {
        id: MemberId,
        /// What the type parameters of its block are, as far as the type says.
        args: Vec<Option<TyId>>,
        /// The type it was found for: `T`, or a base of it.
        on: TyId,
    },
    /// A function of a trait that the type has.
    Trait {
        of: TraitId,
        args: Vec<TyId>,
        method: u32,
        on: TyId,
    },
    /// `value.with(…)`
    With(StructId, TyId),
    /// `E.cases`
    AllCases(EnumId),
    /// `value.name`
    CaseName(EnumId, TyId),
}

/// The type that a type member is looked up in.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TypeOrName {
    Type(TyId),
    /// The name of a type with type parameters, without arguments: `Set` in `Set.from(xs)`.
    Name(TypeDef),
}

impl<'a> Checker<'a> {
    pub fn is_visible(&self, seen: Visibility, from: ModuleId) -> bool {
        match seen {
            Visibility::Everywhere => true,
            Visibility::Users(package) => {
                let own = self.modules[from].package;
                own == package || self.project.depends_on(own, package)
            }
            Visibility::Package(package) => self.modules[from].package == package,
            Visibility::Module(module) => module == from,
        }
    }

    /// A function of the library for values of a type, by its name.
    pub fn func_named(&self, ty: TyId, name: &str) -> Option<FuncId> {
        let found = self.by_name.get(&(self.head(ty)?, Symbol::new(name)))?;
        found.iter().find_map(|m| match self.members[*m].kind {
            MemberKind::Func(func) | MemberKind::Mutating(func) if self.is_std_func(func) => {
                Some(func)
            }
            _ => None,
        })
    }

    /// Whether an enum has no payloads, so that it has `all` and `name`.
    pub fn is_plain_enum(&self, id: EnumId) -> bool {
        let cases = &self.program.enums[id].cases;
        cases.iter().all(|c| c.payload.is_empty())
    }

    /// Members for values, as in `e.name`. Several only if they are functions of the same name.
    pub fn value_members(&mut self, ty: TyId, name: Symbol, env: &Env) -> Vec<Candidate> {
        self.members_for_values(ty, name, Written::Dotted, env)
    }

    /// Members of `self` that a name means by itself. What an extension that the module doesn't see gives needs `self.`, so
    /// that no other file changes what a name means.
    pub fn members_alone(&mut self, this: TyId, name: Symbol, env: &Env) -> Vec<Candidate> {
        self.members_for_values(this, name, Written::Alone, env)
    }

    fn members_for_values(
        &mut self,
        mut ty: TyId,
        name: Symbol,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        loop {
            let found = self.members_on(ty, name, true, written, env);
            if !found.is_empty() {
                return found;
            }
            ty = match self.kind(ty) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ if ty == TypeTable::RATIO => TypeTable::FLOAT,
                _ => return found,
            };
        }
    }

    fn members_on(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        match *self.kind(ty) {
            Ty::Struct(id, _) if values && name == sym().with => {
                return vec![Candidate::With(id, ty)];
            }
            Ty::Enum(id, _) if values && name == sym().name && self.is_plain_enum(id) => {
                return vec![Candidate::CaseName(id, ty)];
            }
            Ty::Enum(id, _) if !values && name == sym().cases && self.is_plain_enum(id) => {
                return vec![Candidate::AllCases(id)];
            }
            _ => {}
        }
        let mut found = Vec::new();
        if let Some(head) = self.head(ty) {
            for id in self.by_name.get(&(head, name)).cloned().unwrap_or_default() {
                let member = self.members[id];
                if member.kind.is_for_values() != values {
                    continue;
                }
                if let Ok(args) = self.applies(&member, Some(ty), written, env) {
                    found.push(Candidate::Member { id, args, on: ty });
                }
            }
            self.keep_most_specific(&mut found);
        }
        if found.is_empty() {
            found = self.trait_members(ty, name, values, written, env);
        }
        found
    }

    /// Of `extend List<string>` and `extend<T> List<T>`, the first one is meant for a `List<string>`.
    fn keep_most_specific(&self, found: &mut Vec<Candidate>) {
        if found.len() < 2 {
            return;
        }
        let params = |c: &Candidate| match c {
            Candidate::Member { args, .. } => args.len(),
            _ => 0,
        };
        // Blocks for the same types, with other bounds, give functions that the arguments tell apart.
        let least = found.iter().map(params).min().unwrap_or(0);
        found.retain(|c| params(c) == least);
    }

    /// Whether a member can be used on a type in some code: gives what the type parameters of its block are.
    fn applies(
        &mut self,
        member: &Member,
        ty: Option<TyId>,
        written: Written,
        env: &Env,
    ) -> Result<Vec<Option<TyId>>, Unfit> {
        let extend = &self.extends[member.of];
        let seen = match written {
            Written::Dotted => extend.seen,
            Written::Alone => extend.seen_alone,
        };
        if !self.is_visible(seen, env.module) {
            return Err(Unfit::Hidden);
        }
        if member.is_private && extend.module != env.module {
            return Err(Unfit::Private);
        }
        let mut args = vec![None; extend.generics.len()];
        let Some(ty) = ty else {
            return Ok(args);
        };
        if !self.unify(extend.ty, ty, &mut args) {
            return Err(Unfit::OtherArguments);
        }
        if self.has_error(self.extends[member.of].ty) {
            // A part of `extend<T> Cache<Wrong>` that nobody knows could have been the one with `T`.
            for arg in &mut args {
                arg.get_or_insert(TypeTable::ERROR);
            }
        }
        let extend = &self.extends[member.of];
        if extend.own || extend.generics.iter().all(|g| g.bounds.is_empty()) {
            return Ok(args);
        }
        let bounds: Vec<_> = extend.generics.iter().map(|g| g.bounds.clone()).collect();
        let known: Vec<TyId> = args.iter().map(|a| a.unwrap_or(TypeTable::ERROR)).collect();
        for (arg, bounds) in known.iter().zip(&bounds) {
            for (of, trait_args) in bounds {
                let trait_args = self.subst_all(trait_args, &known, None);
                if !self.implements(*arg, *of, &trait_args, env) {
                    return Err(Unfit::Bound(*arg, *of));
                }
            }
        }
        Ok(args)
    }

    /// Functions that a type has from a trait: by the bounds of a type parameter, by a default, or built in.
    fn trait_members(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Candidate> {
        let mut found = Vec::new();
        for (of, method) in self.trait_methods.get(&name).cloned().unwrap_or_default() {
            let func = self.program.traits[of].methods[method as usize];
            if self.sig(func).this.is_some() != values {
                continue;
            }
            if !self.is_trait_known(ty, of, written, env) {
                continue;
            }
            for args in self.trait_args(ty, of, env) {
                found.push(Candidate::Trait {
                    of,
                    args,
                    method,
                    on: ty,
                });
            }
        }
        found
    }

    /// Whether code can see that a type has a trait, if it has it. By a bound or built in, it always can.
    fn is_trait_known(&self, ty: TyId, of: TraitId, written: Written, env: &Env) -> bool {
        if matches!(self.kind(ty), Ty::Param(..) | Ty::SelfTy) {
            return true;
        }
        let mut is_written = false;
        for extend in &self.extends {
            let of_it = extend.implements.as_ref().map(|(of, _)| *of);
            let mut args = vec![None; extend.generics.len()];
            if of_it != Some(of) || !self.unify(extend.ty, ty, &mut args) {
                continue;
            }
            let seen = match written {
                Written::Dotted => extend.seen,
                Written::Alone => extend.seen_alone,
            };
            if self.is_visible(seen, env.module) {
                return true;
            }
            is_written = true;
        }
        !is_written
    }

    /// The type arguments of a trait for each time that a type has it, by itself or by the base of a refinement type.
    pub fn every_implementation(&mut self, ty: TyId, of: TraitId, env: &Env) -> Vec<Vec<TyId>> {
        let mut all = Vec::new();
        let mut at = Some(ty);
        while let Some(ty) = at {
            for args in self.trait_args(ty, of, env) {
                if !all.contains(&args) && self.implements(ty, of, &args, env) {
                    all.push(args);
                }
            }
            at = match self.kind(ty) {
                Ty::Refined(id) => Some(self.program.refined[*id].base),
                _ => None,
            };
        }
        all
    }

    /// The type arguments with which a type has a trait: none if it doesn't have it.
    fn trait_args(&mut self, ty: TyId, of: TraitId, env: &Env) -> Vec<Vec<TyId>> {
        match *self.kind(ty) {
            Ty::Param(i, _) => {
                let bounds = env.generics.get(i as usize).map(|g| &g.bounds[..]);
                let bounds = bounds.unwrap_or_default().iter();
                return bounds
                    .filter(|(id, _)| *id == of)
                    .map(|(_, args)| args.clone())
                    .collect();
            }
            Ty::SelfTy => {
                if env.this_trait != Some(of) {
                    return Vec::new();
                }
                let own = crate::types::params_of(&self.program.traits[of].generics);
                return vec![own.into_iter().map(|t| self.ty(t)).collect()];
            }
            Ty::Error | Ty::Never => return Vec::new(),
            _ => {}
        }
        if self.program.traits[of].generics.is_empty() {
            return if self.implements(ty, of, &[], env) {
                vec![Vec::new()]
            } else {
                Vec::new()
            };
        }
        let mut all = Vec::new();
        for index in self.impls.get(&of).cloned().unwrap_or_default() {
            let implementation = &self.program.impls[index as usize];
            let mut found = vec![None; implementation.generics.len()];
            if self.unify(implementation.ty, ty, &mut found)
                && let Some(params) = found.into_iter().collect::<Option<Vec<_>>>()
            {
                let args = implementation.args.clone();
                all.push(self.subst_all(&args, &params, None));
            }
        }
        all
    }

    /// Members of the type itself, as in `T.name`.
    pub fn type_members(&mut self, of: TypeOrName, name: Symbol, env: &Env) -> Vec<Candidate> {
        let mut ty = match of {
            TypeOrName::Type(ty) => ty,
            TypeOrName::Name(def) => return self.members_of_name(def, name, env),
        };
        loop {
            let found = self.members_on(ty, name, false, Written::Dotted, env);
            if !found.is_empty() {
                return found;
            }
            ty = match self.kind(ty) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ => return found,
            };
        }
    }

    fn members_of_name(&mut self, def: TypeDef, name: Symbol, env: &Env) -> Vec<Candidate> {
        let Some(head) = self.head_of_name(def) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for id in self.by_name.get(&(head, name)).cloned().unwrap_or_default() {
            let member = self.members[id];
            if !member.kind.is_for_values()
                && let Ok(args) = self.applies(&member, None, Written::Dotted, env)
            {
                let on = self.extends[member.of].ty;
                found.push(Candidate::Member { id, args, on });
            }
        }
        found
    }

    /// The head that a name without type arguments stands for.
    pub fn head_of_name(&mut self, def: TypeDef) -> Option<Head> {
        Some(match def {
            TypeDef::Struct(id) => Head::Struct(id),
            TypeDef::Enum(id) => Head::Enum(id),
            TypeDef::Opaque(id) => Head::Opaque(id),
            TypeDef::List => Head::List,
            TypeDef::Map => Head::Map,
            TypeDef::Set => Head::Set,
            TypeDef::Component => return None,
            TypeDef::Plain(ty) => return self.head(ty),
            TypeDef::Alias(id) => {
                let (_, ty) = self.alias(id);
                return self.head(ty);
            }
        })
    }

    // Messages

    /// Reports that there is no such member, with the best help there is. `object` is what stands before the `.`,
    /// and `needs_value` says that the member can't be `none` where it stands.
    pub fn unknown_member(
        &mut self,
        ty: TyId,
        name: Ident,
        values: bool,
        object: Span,
        needs_value: bool,
        env: &Env,
    ) {
        if self.has_error(ty)
            || name.name == Symbol::EMPTY
            || self.homeless.contains(&name.name)
            || self.may_have_more(ty, env)
        {
            return;
        }
        let shown = self.show(ty);
        // Below a `?`?
        if let Ty::Optional(_) = self.kind(ty) {
            let below = self.below_optionals(ty);
            let found = if values {
                self.value_members(below, name.name, env)
            } else {
                Vec::new()
            };
            if let Some(first) = found.first() {
                let diagnostic = Diagnostic::error(
                    "type.optional",
                    name.span,
                    format!(
                        "this is a `{shown}`, which can be `none` and then has no `{}`",
                        name.name
                    ),
                );
                let mutates = self.changes_value(first);
                self.report(if needs_value && !mutates {
                    diagnostic.note(format!(
                        "`?.{0}` gives `none` in that case; `?.{0} ?? …` gives another value, and `if let` can do something else",
                        name.name
                    ))
                } else if mutates {
                    diagnostic
                        .note(format!(
                            "`?.{}` changes the value if there is one, and does nothing otherwise",
                            name.name
                        ))
                        .fix(
                            FixStatus::Likely,
                            format!("use `?.{}`", name.name),
                            self.dot_before(name),
                            "?.",
                        )
                } else {
                    diagnostic
                        .note(format!(
                            "`?.{0}` gives `none` in that case; `if let` or `??` say what else to do",
                            name.name
                        ))
                        .fix(
                            FixStatus::Likely,
                            format!("use `?.{}`", name.name),
                            self.dot_before(name),
                            "?.",
                        )
                });
                return;
            }
        }
        let mut diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("`{shown}` has no member `{}`", name.name),
        );
        if values
            && matches!(self.kind(ty), Ty::Enum(id, _) if Some(*id) == self.lang.result)
            && let Some(diagnostic) = self.case_of_result(&shown, name)
        {
            self.report(diagnostic);
            return;
        }
        // In the other group?
        let others = self.members_in_group(ty, name.name, !values, env);
        if let Some(first) = others.first() {
            let what = match first {
                Candidate::Member { id, .. } => self.members[*id].kind.what(),
                _ => "a function",
            };
            let of_type = values && !shown.contains(['<', '(', '?']);
            let message = if values {
                format!(
                    "`{}` is {what} of the type, and is written `{shown}.{}`",
                    name.name, name.name
                )
            } else {
                format!(
                    "`{}` is {what} of values, and `{shown}` is the type",
                    name.name
                )
            };
            diagnostic = Diagnostic::error("type.unknown_member", name.span, message);
            if !values && ty == TypeTable::COLOR && is_color_name(name.name.as_str()) {
                diagnostic = diagnostic.note(COLORS);
            }
            if of_type {
                let title = format!("use `{shown}.{}`", name.name);
                diagnostic = diagnostic.fix(FixStatus::Likely, title, object, shown);
            }
            self.report(diagnostic);
            return;
        }
        match self.why_unfit(ty, name.name, values, env) {
            Some(WhyUnfit::Lacks(arg, of)) => {
                let diagnostic = self.lacks_trait(name, arg, of, env);
                self.report(diagnostic);
                return;
            }
            Some(WhyUnfit::Private(id)) => {
                let member = self.members[id];
                let module = self.extends[member.of].module;
                let diagnostic = self.private_member(name, &shown, member.span, module);
                self.report(diagnostic);
                return;
            }
            Some(WhyUnfit::Other(reason)) => {
                self.report(diagnostic.note(reason));
                return;
            }
            None => {}
        }
        // `url.encode(url)`: the value has the name of the module, and the nearer name counts.
        let module = self.text(object);
        if ["json", "url"].contains(&module) && [sym().encode, sym().decode].contains(&name.name) {
            self.report(diagnostic.note(format!(
                "a value here has the name `{module}`, so the `{module}` of the library can't be reached: give the value another name"
            )));
            return;
        }
        if values
            && self.is_key(ty)
            && let Some(meant) = self.meant_of_key(&diagnostic, object, name)
        {
            self.report(meant);
            return;
        }
        if values && let Some(meant) = self.meant_elsewhere(&diagnostic, ty, name, object, env) {
            self.report(meant);
            return;
        }
        if !values
            && name.name == "cases"
            && let Ty::Enum(id, _) = self.kind(ty)
        {
            let cases = self.program.enums[*id].cases.iter();
            let with = cases.filter(|case| !case.payload.is_empty());
            let with = list_of_names(with.map(|case| case.name));
            self.report(diagnostic.note(format!(
                "only an enum whose cases all stand alone has `cases`, and {with} has something in it"
            )));
            return;
        }
        // `Color.rgb(0, 0, 0)`
        if !values && self.is_made_by(ty, name.name) {
            let text = &self.project.sources.file(name.span.file).text;
            let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
            let start = text[..name.span.start as usize].trim_end_matches(is_part);
            let before = Span::new(name.span.file, start.len() as u32, name.span.start);
            let title = format!("use `{}` alone", name.name);
            self.report(diagnostic.fix(FixStatus::Certain, title, before, ""));
            return;
        }
        let names = self.member_names(ty, values, Written::Dotted, env);
        let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        let is_tested =
            shown.starts_with("TestView<") || matches!(shown.as_str(), "Found" | "TestClock");
        let used = match values {
            true if is_tested => Use::Tested,
            true => Use::Member,
            false => Use::Constant,
        };
        let exists = |write: &str| has_what_is_written(write, &names);
        if let Some(foreign) = foreign_where(name.name.as_str(), used, exists)
            && exists(foreign.write)
        {
            if !foreign.hint.is_empty() {
                diagnostic = diagnostic.note(foreign.hint);
            }
            if let Some(status) = foreign.fix {
                let title = format!("use `{}`", foreign.write);
                let mut edits = self.renamed(name.span, foreign.write);
                edits[0].span = self.with_empty_call(ty, name.span, foreign.write, values, env);
                diagnostic = diagnostic.fix_edits(status, title, edits);
            } else if !foreign.write.is_empty() && foreign.hint.is_empty() {
                diagnostic = diagnostic.note(format!("in Mosaic, this is `{}`", foreign.write));
            }
        } else if let Some(better) = similar(name.name.as_str(), names.iter().copied()) {
            let better = better.to_owned();
            let title = format!("use `{better}`");
            let whole = self.with_empty_call(ty, name.span, &better, values, env);
            diagnostic = diagnostic.fix(FixStatus::Likely, title, whole, better);
        } else if !values
            && foreign(name.name.as_str(), used).is_some_and(|f| f.write == "greatest")
            && matches!(self.kind(ty), Ty::Float | Ty::Float32)
        {
            diagnostic = diagnostic.note("`float.infinity` is greater than every other number");
        } else if !values
            && let Ty::Int(int) = self.kind(ty)
            && foreign(name.name.as_str(), used)
                .is_some_and(|f| matches!(f.write, "greatest" | "least"))
        {
            let (least, greatest) = int.range();
            diagnostic = diagnostic.note(format!("`{shown}` goes from {least} to {greatest}"));
        } else if shown.starts_with("TestView<") {
            let how = "a test sees what somebody sees: `v.text`, `v.events`, and single views by their role, as in `v.find(.button, \"Add\").click()`";
            diagnostic = diagnostic.note(how);
        } else if shown == "Theme" {
            diagnostic = diagnostic.note(OWN_THEME);
        } else if matches!(shown.as_str(), "float2" | "float3" | "float4") {
            let has = "`float2` has the parts `x` and `y`, `float3` also `z`, and `float4` also `w`; each stands alone, as in `float2(v.x, v.y)`";
            diagnostic = diagnostic.note(has);
        } else if names.is_empty() {
            diagnostic = diagnostic.note(match self.kind(ty) {
                Ty::Param(_, p) => {
                    format!(
                        "nothing is known about `{p}`, except what a bound says: `{p}: Comparable`"
                    )
                }
                // `func wide(v: View) -> bool = v.width >= 44px`
                _ if shown == "View" && crate::body::is_fact(name.name) => {
                    "a function that says something about a finished view has a parameter of the type `ViewFacts`, and a `spec` calls it".to_owned()
                }
                _ if shown == "View" => {
                    "a view is only shown; in a `test`, `render` makes one that can be looked at"
                        .to_owned()
                }
                Ty::Tuple(parts) if values => {
                    let last = parts.len().saturating_sub(1);
                    format!("the parts of a tuple have numbers, from `.0` to `.{last}`, and `let (a, b) = …` gives them names")
                }
                _ => format!(
                    "`{shown}` has no members{}",
                    if values { "" } else { " of the type itself" }
                ),
            });
        }
        self.report(diagnostic);
    }

    /// Whether a function that stands by itself in the library has this name and gives a type.
    fn is_made_by(&self, ty: TyId, name: Symbol) -> bool {
        match self.prelude.get(&name).map(|entry| entry.def) {
            Some(Def::Func(func)) => self.sig(func).ret == ty,
            _ => false,
        }
    }

    /// The place of a name, with the `()` after it if `better`, which is meant, is a value and no function.
    fn with_empty_call(
        &mut self,
        ty: TyId,
        name: Span,
        better: &str,
        values: bool,
        env: &Env,
    ) -> Span {
        let text = &self.project.sources.file(name.file).text;
        if !text[name.end as usize..].starts_with("()") {
            return name;
        }
        let found = self.members_in_group(ty, Symbol::new(better), values, env);
        let is_function = |found: &Candidate| match found {
            Candidate::Member { id, on, .. } => match (self.members[*id].kind, self.kind(*on)) {
                (MemberKind::Field(at), Ty::Struct(of, _)) => {
                    let ty = self.program.structs[*of].fields[at as usize].ty;
                    matches!(self.kind(ty), Ty::Func { .. })
                }
                (kind, _) => matches!(
                    kind,
                    MemberKind::Func(_) | MemberKind::Mutating(_) | MemberKind::Static(_)
                ),
            },
            Candidate::Trait { .. } | Candidate::With(..) => true,
            Candidate::AllCases(_) | Candidate::CaseName(..) => false,
        };
        let end = if found.iter().any(is_function) {
            name.end
        } else {
            name.end + 2
        };
        Span::new(name.file, name.start, end)
    }

    /// What to say about `.ok()` and `.error` on a `Result`, which are its cases and not its members.
    fn case_of_result(&self, shown: &str, name: Ident) -> Option<Diagnostic> {
        let text = &self.project.sources.file(name.span.file).text;
        let is_called = text[name.span.end as usize..].starts_with("()");
        let whole = Span::new(
            name.span.file,
            name.span.start,
            name.span.end + if is_called { 2 } else { 0 },
        );
        let is_ok = match name.name.as_str() {
            "ok" => true,
            "error" | "err" => false,
            _ => return None,
        };
        let diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("`{shown}` has no member `{}`", name.name),
        );
        Some(match is_ok {
            true => {
                let status = match is_called {
                    true => FixStatus::Certain,
                    false => FixStatus::Likely,
                };
                diagnostic
                    .note("`value` is what it holds, or `none` after a failure")
                    .fix(status, "use `value`", whole, "value")
            }
            false => diagnostic.note("`if let .error(reason) = … { … }` takes the error out of it"),
        })
    }

    /// Whether a member is a mutating function.
    pub fn changes_value(&self, member: &Candidate) -> bool {
        match member {
            Candidate::Member { id, .. } => {
                matches!(self.members[*id].kind, MemberKind::Mutating(_))
            }
            Candidate::Trait { of, method, .. } => {
                let func = self.program.traits[*of].methods[*method as usize];
                self.program.funcs[func].inout_self
            }
            _ => false,
        }
    }

    fn members_in_group(
        &mut self,
        ty: TyId,
        name: Symbol,
        values: bool,
        env: &Env,
    ) -> Vec<Candidate> {
        if values {
            self.value_members(ty, name, env)
        } else {
            self.type_members(TypeOrName::Type(ty), name, env)
        }
    }

    /// Says that a function can't be used because the type argument `arg` lacks a trait.
    fn lacks_trait(&mut self, name: Ident, arg: TyId, of: TraitId, env: &Env) -> Diagnostic {
        let shown = self.show(arg);
        let wanted = self.program.traits[of].name;
        let diagnostic = Diagnostic::error(
            "generic.missing",
            name.span,
            format!(
                "`{}` needs the trait `{wanted}`, which `{shown}` doesn't have",
                name.name
            ),
        );
        self.with_trait(diagnostic, arg, (of, &[]), name.span, env)
    }

    /// For `items.sorted()`, if only `items.sorted(by: …)` can be used because the items can't be compared.
    pub fn lacks_without_arguments(
        &mut self,
        ty: TyId,
        name: Ident,
        env: &Env,
    ) -> Option<Diagnostic> {
        match self.why_unfit(ty, name.name, true, env) {
            Some(WhyUnfit::Lacks(arg, of)) => Some(self.lacks_trait(name, arg, of, env)),
            _ => None,
        }
    }

    /// The `.` or `?.` before a member.
    pub fn dot_before(&self, name: Ident) -> Span {
        let text = &self.project.sources.file(name.span.file).text;
        let before = &text[..name.span.start as usize];
        let start = before.rfind('.').unwrap_or(before.len());
        Span::new(name.span.file, start as u32, name.span.start)
    }

    /// Why a member that exists can't be used on this type here.
    fn why_unfit(&mut self, ty: TyId, name: Symbol, values: bool, env: &Env) -> Option<WhyUnfit> {
        let mut ty = ty;
        loop {
            if let Some(head) = self.head(ty) {
                for id in self.by_name.get(&(head, name)).cloned().unwrap_or_default() {
                    let member = self.members[id];
                    if member.kind.is_for_values() != values {
                        continue;
                    }
                    let extend = &self.extends[member.of];
                    let (on, module) = (extend.ty, extend.module);
                    match self.applies(&member, Some(ty), Written::Dotted, env) {
                        Err(Unfit::Bound(arg, of)) => {
                            return Some(WhyUnfit::Lacks(arg, of));
                        }
                        Err(Unfit::OtherArguments) => {
                            let reason = format!("only `{}` has it", self.show(on));
                            return Some(WhyUnfit::Other(reason));
                        }
                        Err(Unfit::Hidden) => {
                            let path = &self.modules[module].path;
                            return Some(WhyUnfit::Other(format!(
                                "the module `{path}` adds it, only for itself; `export extend` shares it"
                            )));
                        }
                        Err(Unfit::Private) => return Some(WhyUnfit::Private(id)),
                        Ok(_) => {}
                    }
                }
            }
            match self.kind(ty) {
                Ty::Refined(id) => ty = self.program.refined[*id].base,
                _ => return None,
            }
        }
    }

    /// Every name that could stand after the dot, or alone, for suggestions and completion.
    pub fn member_names(
        &mut self,
        ty: TyId,
        values: bool,
        written: Written,
        env: &Env,
    ) -> Vec<Symbol> {
        let mut names = Vec::new();
        let mut at = ty;
        loop {
            if let Some(head) = self.head(at) {
                for id in self.by_head.get(&head).cloned().unwrap_or_default() {
                    let member = self.members[id];
                    if member.kind.is_for_values() != values {
                        continue;
                    }
                    let is_for = match self.applies(&member, Some(at), written, env) {
                        Ok(_) => true,
                        // `Map` alone says nothing about its keys.
                        Err(Unfit::Bound(arg, _)) => {
                            !values && matches!(self.kind(arg), Ty::Param(..))
                        }
                        Err(_) => false,
                    };
                    if is_for {
                        names.push(member.name);
                    }
                }
            }
            match *self.kind(at) {
                Ty::Struct(..) if values => names.push(sym().with),
                Ty::Enum(id, _) if self.is_plain_enum(id) => {
                    names.push(if values { sym().name } else { sym().cases });
                }
                Ty::Param(i, _) => {
                    let bounds = env.generics.get(i as usize).map(|g| g.bounds.clone());
                    for (of, _) in bounds.unwrap_or_default() {
                        for func in self.program.traits[of].methods.clone() {
                            let sig = self.sig(func);
                            if sig.this.is_some() == values {
                                names.push(sig.name);
                            }
                        }
                    }
                }
                _ => {}
            }
            at = match self.kind(at) {
                Ty::Refined(id) => self.program.refined[*id].base,
                _ if at == TypeTable::RATIO && values => TypeTable::FLOAT,
                _ => break,
            };
        }
        names.sort_unstable_by_key(|n| n.as_str());
        names.dedup();
        names
    }
}

/// What to say about a member that isn't for a type.
enum WhyUnfit {
    /// This type argument lacks a trait.
    Lacks(TyId, TraitId),
    /// It is private in another module.
    Private(MemberId),
    /// Something that a note says.
    Other(String),
}

/// Why a member isn't for a type.
enum Unfit {
    /// Its block is for another module or package.
    Hidden,
    /// The member itself is for another module.
    Private,
    /// It is for other type arguments: `extend List<string>`.
    OtherArguments,
    /// This type argument lacks a trait.
    Bound(TyId, TraitId),
}

/// Whether the member that is written in place of a name from elsewhere is one of `names`.
fn has_what_is_written(write: &str, names: &[&str]) -> bool {
    let end = write.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    let (word, rest) = write.split_at(end.unwrap_or(write.len()));
    let is_member = rest.is_empty() || rest.starts_with(['(', '[', '.']);
    !is_member
        || word.is_empty()
        || names.contains(&word)
        || matches!(word, "if" | "x" | "int" | "float" | "min" | "max")
}
