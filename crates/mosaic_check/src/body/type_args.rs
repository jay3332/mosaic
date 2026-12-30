//! Type arguments of a call: written, missing, and without the traits that they need.

use mosaic_base::{Diagnostic, FixStatus};
use mosaic_ir::{Origin, Ty, TyId, TypeTable};

use super::infer::{Arg, Given};
use super::{Body, Direct};
use crate::decl::{Sig, Structural};
use crate::text::count_of;

impl<'a> Body<'_, 'a> {
    /// Finds the base of a refinement type for a type parameter whose bound only the base has: `twice(percent)` is that of an `int`.
    pub(super) fn below_bounds(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        fixed: &[bool],
    ) {
        for (i, param) in sig.generics.iter().enumerate() {
            let Some(found) = known[i].filter(|_| !fixed[i]) else {
                continue;
            };
            let all: Vec<TyId> = known
                .iter()
                .map(|k| k.unwrap_or(TypeTable::ERROR))
                .collect();
            let Some(base) = self.c.base_with(found, &param.bounds, &all, &self.env) else {
                continue;
            };
            known[i] = Some(base);
            self.not_done(args, types, known.len(), i);
        }
    }

    /// `decode<List<Track>>(…)`
    pub(super) fn written_type_args(
        &mut self,
        sig: &Sig,
        known: &mut [Option<TyId>],
        given: Given<'a>,
        failed: &mut bool,
    ) {
        if given.type_args.is_empty() {
            return;
        }
        let written: Vec<TyId> = given.type_args.iter().map(|t| self.written(t)).collect();
        let is_free = |i: &usize| known[*i].is_none() && sig.generics[*i].is_written();
        let free: Vec<usize> = (0..known.len()).filter(is_free).collect();
        if free.len() != written.len() {
            *failed = true;
            let first = given.type_args[0].span;
            let last = given.type_args[given.type_args.len() - 1].span;
            self.report(Diagnostic::error(
                "type.arguments",
                first.to(last),
                format!(
                    "`{}` has {}, and is given {}",
                    sig.name,
                    count_of(free.len(), "type parameter"),
                    written.len()
                ),
            ));
            return;
        }
        for (slot, ty) in free.into_iter().zip(written) {
            known[slot] = Some(ty);
        }
    }

    /// After `run(() => …)` where an `int?` is expected: `run` takes its type to be `int`, so the lambda can't give `none`.
    /// Says how it can, in one message for all places where it does. `marks` is where the messages of the lambdas start.
    pub(super) fn result_without_none(
        &mut self,
        sig: &Sig,
        want: TyId,
        given: Given<'a>,
        marks: usize,
    ) {
        if !matches!(self.c.kind(want), Ty::Optional(_)) || sig.generics.len() != 1 {
            return;
        }
        // `return none`, `return maybe` and `() => maybe`
        let is_none = |d: &Diagnostic| {
            let text = &self.c.project.sources.file(d.span.file).text;
            let before = text[..d.span.start as usize].trim_end();
            let is_result = before.ends_with("return") || before.ends_with("=>");
            let is_none = match d.code {
                "type.mismatch" => self.c.text(d.span) == "none",
                "type.optional" => true,
                _ => false,
            };
            is_result && is_none
        };
        let Some(first) = self.c.diagnostics[marks..].iter().position(is_none) else {
            return;
        };
        let first = self.c.diagnostics[marks + first].span;
        let others = self.c.diagnostics[marks..].iter().filter(|d| !is_none(d));
        let others: Vec<Diagnostic> = others.cloned().collect();
        self.c.diagnostics.truncate(marks);
        self.c.diagnostics.extend(others);
        let (shown, below) = (self.show(want), self.show(self.c.below_optionals(want)));
        let name = sig.name;
        self.report(
            Diagnostic::error(
                "type.mismatch",
                first,
                format!("`{name}` gives a `{below}` here, which can't be `none`"),
            )
            .note(format!("`{name}<{shown}>(…)` can give `none`, too"))
            .fix(
                FixStatus::Likely,
                format!("write `{name}<{shown}>`"),
                given.name.at_end(),
                format!("<{shown}>"),
            ),
        );
    }

    /// Reports that nothing says what a type parameter is.
    pub(super) fn unknown_type_arg(
        &mut self,
        sig: &Sig,
        missing: usize,
        direct: Direct,
        given: Given<'a>,
    ) {
        if matches!(direct, Direct::To(func) if self.c.lang.asset_value == Some(func)) {
            let message = "nothing says what this file is read as";
            let note = "write the type in `< >`, as in `asset.value<Menu>(…)`, or give the constant one: `const menu: Menu = asset.value(…)`";
            self.report(Diagnostic::error("asset.type", given.name, message).note(note));
            return;
        }
        if matches!(direct, Direct::To(func) if self.c.lang.markdown_files == Some(func)) {
            let message = "nothing says what the heads of these texts are read as";
            let note = "write the type in `< >`, as in `markdown.files<Post>(…)`: a struct with a field for each name that can stand in a head";
            self.report(Diagnostic::error("asset.type", given.name, message).note(note));
            return;
        }
        let name = sig.generics[missing].name;
        let mut diagnostic = Diagnostic::error(
            "type.unknown",
            given.name,
            format!("nothing in this call says what `{name}` is"),
        );
        diagnostic = diagnostic.note(if given.type_args.is_empty() && given.args.is_empty() {
            format!(
                "write it in `< >`, or give the result a type: `let x: … = {}(…)`",
                sig.name
            )
        } else {
            format!(
                "a value with a type for `{name}` does, or a type for the result: `let x: … = …`"
            )
        });
        // `made(params)` with `params: S.Params`
        let of_it = sig.generics.iter().enumerate().find(|(i, generic)| {
            matches!(generic.origin, Origin::Of { param, .. } if param as usize == missing)
                && sig.params.iter().any(|p| self.c.names_param(p.ty, *i))
        });
        if let Some((_, part)) = of_it {
            diagnostic = Diagnostic::error(
                "type.unknown",
                given.name,
                format!("nothing in this call says what `{name}` is"),
            )
            .note(format!(
                "several types can have the same `{}`, so `{name}` doesn't follow from it: write it, as in `{}<…>(…)`",
                part.name, sig.name
            ));
        }
        self.report(diagnostic);
    }

    /// Reports a type argument without a trait that its parameter asks for.
    pub(super) fn check_bounds(&mut self, sig: &Sig, type_args: &[TyId], given: Given<'a>) {
        for (param, arg) in sig.generics.iter().zip(type_args) {
            for (of, args) in &param.bounds {
                let args = self.c.subst_all(args, type_args, None);
                if self.c.implements(*arg, *of, &args, &self.env) {
                    if Structural::of(*of) == Some(Structural::Codable)
                        && !self.must_have_one_rest(*arg, given.name)
                    {
                        return;
                    }
                    continue;
                }
                let not_binary = self.c.not_binary(*arg, *of, given.name, &self.env);
                if let Some(diagnostic) = not_binary {
                    self.report(diagnostic);
                    return;
                }
                let shown = self.show(*arg);
                let name = self.c.show_trait(*of, &args);
                let diagnostic = Diagnostic::error(
                    "generic.bound",
                    given.name,
                    format!(
                        "`{}` needs a type with the trait `{name}` for `{}`, and `{shown}` doesn't have it",
                        sig.name, param.name
                    ),
                );
                let how = self
                    .c
                    .how_to_have(diagnostic, *arg, (*of, &args), given.name, &self.env);
                self.report(how);
                return;
            }
        }
    }
}
