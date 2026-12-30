//! What to say about a member that a type doesn't have.

use crate::body::{COLORS, is_color_name};
use crate::checker::Checker;
use crate::decl::{Def, MemberId, MemberKind, Source, TypeDef};
use crate::members::{Candidate, Env, Unfit, Written};
use crate::suggest::{OWN_THEME, Use, foreign, foreign_where};
use crate::text::{list_of_names, similar};
use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::Ident;

impl<'a> Checker<'a> {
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
                _ if self.has_const_of_trait(ty, name.name, env) => "a constant",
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
            if values && shown == "Date" && name.name == "at" {
                diagnostic = diagnostic
                    .note("it gives the day of a moment; a moment of this day is `d.start() + 9h`");
            } else if of_type {
                let title = format!("use `{shown}.{}`", name.name);
                diagnostic = diagnostic.fix(FixStatus::Likely, title, object, shown);
            }
            self.report(diagnostic);
            return;
        }
        match self.why_unfit(ty, name.name, values, env) {
            Some(WhyUnfit::Lacks(arg, of)) => {
                let diagnostic = self.lacks_trait(ty, name, arg, of, env);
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
        let of_module = match module {
            "json" => &["encode", "decode"][..],
            "url" => &["encode", "decode", "full", "slug"],
            _ => &[],
        };
        if of_module.contains(&name.name.as_str()) {
            self.report(diagnostic.note(format!(
                "a value here has the name `{module}`, so the module `std.{module}` can't be reached: give the value another name"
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
            let mut edits = vec![Edit {
                span: before,
                text: String::new(),
            }];
            edits.extend(
                self.reach_library(env.module, name.name.as_str())
                    .unwrap_or_default(),
            );
            self.report(diagnostic.fix_edits(FixStatus::Certain, title, edits));
            return;
        }
        // `Color.hsl(10, 50%, 50%)`
        if !values
            && ty == TypeTable::COLOR
            && let Some(found) = foreign(name.name.as_str(), Use::Value)
            && found.write.starts_with("oklch(")
        {
            self.report(diagnostic.note(found.hint));
            return;
        }
        if let Some(of) = self.trait_with(ty, name.name, values, env) {
            let wanted = self.program.traits[of].name;
            let diagnostic = diagnostic.note(format!("the trait `{wanted}` has it"));
            let edits = self.reach(
                env.module,
                wanted,
                self.definition_of(Def::Trait(of)).expect("declared"),
            );
            self.report(self.with_bound_and(
                diagnostic,
                ty,
                wanted.as_str(),
                name.span,
                edits.unwrap_or_default(),
            ));
            return;
        }
        // `view.click()` for `view.find(.button, "Add").click()`
        if values && shown.starts_with("TestView<") && self.has_a_found_view(name.name, env) {
            self.report(diagnostic.note(format!(
                "one view in it has that: `v.find(.button, \"Add\").{0}`, or `v.by_id(\"add\").{0}`",
                name.name
            )));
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

    /// The only trait that a module can name whose types have a member, for a type parameter that doesn't ask for it.
    fn trait_with(&mut self, ty: TyId, name: Symbol, values: bool, env: &Env) -> Option<TraitId> {
        if !matches!(self.kind(ty), Ty::Param(..)) {
            return None;
        }
        let mut found = None;
        let all: Vec<TraitId> = self
            .program
            .traits
            .iter_enumerated()
            .map(|(of, _)| of)
            .collect();
        for of in all {
            let decl = &self.program.traits[of];
            let (shown, needs_types) = (decl.name, decl.generics.iter().any(|g| g.is_written()));
            let methods = decl.methods.clone();
            let has_it = methods.iter().any(|method| {
                let sig = self.sig(*method);
                sig.name == name && sig.this.is_some() == values
            });
            let place = self.definition_of(Def::Trait(of));
            if !has_it
                || needs_types
                || place.is_none_or(|p| self.reach(env.module, shown, p).is_none())
            {
                continue;
            }
            if found.replace(of).is_some() {
                return None;
            }
        }
        found
    }

    /// Whether a trait of a type parameter has a constant with this name.
    fn has_const_of_trait(&mut self, ty: TyId, name: Symbol, env: &Env) -> bool {
        let Ty::Param(i, _) = *self.kind(ty) else {
            return false;
        };
        let bounds = env.generics.get(i as usize).map(|g| g.bounds.clone());
        bounds.unwrap_or_default().iter().any(|(of, _)| {
            let methods = self.program.traits[*of].methods.clone();
            methods.iter().any(|method| {
                self.sig(*method).name == name
                    && matches!(self.funcs[*method].source, Source::Value(_))
            })
        })
    }

    /// Whether a view that a test has found has this member.
    fn has_a_found_view(&mut self, name: Symbol, env: &Env) -> bool {
        let Some(Def::Type(TypeDef::Opaque(found))) =
            self.library_item("Found").map(|entry| entry.def)
        else {
            return false;
        };
        let found = self.opaque(found, Vec::new());
        !self.value_members(found, name, env).is_empty()
    }

    /// Whether a function that stands by itself in the library has this name and gives a type.
    fn is_made_by(&self, ty: TyId, name: Symbol) -> bool {
        match self.library.get(&name).map(|entry| entry.def) {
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
    pub fn case_of_result(&self, shown: &str, name: Ident) -> Option<Diagnostic> {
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

    /// Says that a function of `ty` can't be used because the type argument `arg` lacks a trait.
    fn lacks_trait(
        &mut self,
        ty: TyId,
        name: Ident,
        arg: TyId,
        of: TraitId,
        env: &Env,
    ) -> Diagnostic {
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
        let diagnostic = self.how_to_have(diagnostic, arg, (of, &[]), name.span, env);
        if name.name == "sum" {
            return match &self.parts_with(arg, (of, &[]), name.span, env)[..] {
                [] => diagnostic,
                [one] => diagnostic.note(format!(
                    "`map(x => x.{one}).sum()` adds up one part of each"
                )),
                _ => diagnostic.note("`map(x => …).sum()` adds up one part of each"),
            };
        }
        // `max_by` for `max`.
        let by = Symbol::new(&format!("{}_by", name.name));
        if self.value_members(ty, by, env).is_empty() {
            return diagnostic;
        }
        let key = match &self.parts_with(arg, (of, &[]), name.span, env)[..] {
            [one] => format!("x.{one}"),
            _ => "…".to_owned(),
        };
        diagnostic.note(format!("`{by}(x => {key})` works without it"))
    }

    /// For `items.sorted()`, if only `items.sorted(by: …)` can be used because the items can't be compared.
    pub fn lacks_without_arguments(
        &mut self,
        ty: TyId,
        name: Ident,
        env: &Env,
    ) -> Option<Diagnostic> {
        match self.why_unfit(ty, name.name, true, env) {
            Some(WhyUnfit::Lacks(arg, of)) => Some(self.lacks_trait(ty, name, arg, of, env)),
            _ => None,
        }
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
