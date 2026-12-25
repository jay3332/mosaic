//! Which parameter each argument of a call is for.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::Ty;
use mosaic_syntax::ast::Ident;

use super::Body;
use super::infer::{Arg, Class, Given};
use crate::decl::{ParamSig, Sig};
use crate::text::{count_of, similar};

impl<'a> Body<'_, 'a> {
    /// Finds the parameter of each argument, and gives which parameters have one.
    pub(super) fn match_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        given: Given<'a>,
        failed: &mut bool,
    ) -> Vec<bool> {
        let mut by: Vec<Option<Span>> = vec![None; sig.params.len()];
        let mut next = 0;
        let mut named = false;
        let mut too_many = Vec::new();
        let mut moved = Vec::new();
        let mut in_place_of = None;
        let names: Vec<Symbol> = args.iter().filter_map(|a| a.name).map(|n| n.name).collect();
        for arg in args.iter_mut() {
            let param = match arg.name {
                Some(name) => {
                    named = true;
                    let found = sig.params.iter().position(|p| p.name == name.name);
                    let Some(found) = found else {
                        *failed = true;
                        self.unknown_argument(sig, name, &by);
                        continue;
                    };
                    found
                }
                None if named => {
                    *failed = true;
                    let mut diagnostic = Diagnostic::error(
                        "call.order",
                        arg.span,
                        "an argument without a name can't follow one with a name",
                    );
                    if let Some(free) = by.iter().position(Option::is_none)
                        && sig.params[free].name != Symbol::EMPTY
                    {
                        let name = sig.params[free].name;
                        diagnostic = diagnostic.fix(
                            FixStatus::Likely,
                            format!("name it `{name}`"),
                            arg.span.at_start(),
                            format!("{name}: "),
                        );
                    }
                    self.report(diagnostic);
                    continue;
                }
                None => {
                    next += 1;
                    if next > sig.params.len() {
                        too_many.push(arg.span);
                        continue;
                    }
                    let place = next - 1;
                    if let Some(meant) = self.is_for_later(sig, &names, place, arg) {
                        next = meant + 1;
                        in_place_of.get_or_insert(place);
                    }
                    // From there on, all need names.
                    if in_place_of.is_some() {
                        moved.push((arg.span, next - 1));
                    }
                    next - 1
                }
            };
            if let Some(first) = by[param] {
                *failed = true;
                let name = sig.params[param].name;
                self.report(
                    Diagnostic::error(
                        "call.arguments",
                        arg.span,
                        format!("`{name}` is given twice"),
                    )
                    .label(first, "the first time here"),
                );
                continue;
            }
            by[param] = Some(arg.span);
            arg.param = Some(param);
            let at = arg.name.map_or(arg.value.span, |name| name.span);
            self.c
                .index
                .argument(at, arg.name.is_some(), &sig.params[param]);
        }
        self.arguments_here(sig, given, &by);
        if let Some(place) = in_place_of {
            self.misplaced(sig, place, &moved);
        }
        if let (Some(first), Some(last)) = (too_many.first(), too_many.last()) {
            *failed = true;
            let takes = count_of(sig.params.len(), "argument");
            let mut diagnostic = Diagnostic::error(
                "call.arguments",
                first.to(*last),
                format!("`{}` takes {takes}, and is given {}", sig.name, args.len()),
            );
            if !sig.params.is_empty() {
                diagnostic =
                    diagnostic.note(format!("its parameters: {}", self.c.show_params(sig)));
            }
            self.report(diagnostic);
        }
        let missing: Vec<&ParamSig> = sig
            .params
            .iter()
            .zip(&by)
            .filter(|(p, by)| by.is_none() && !p.has_default)
            .map(|(p, _)| p)
            .collect();
        // An argument with a wrong name is most likely one of those.
        if !missing.is_empty() && !*failed {
            *failed = true;
            let shown: Vec<String> = missing
                .iter()
                .map(|p| {
                    let ty = self.show(p.ty);
                    if p.name == Symbol::EMPTY {
                        format!("a `{ty}`")
                    } else {
                        format!("`{}: {ty}`", p.name)
                    }
                })
                .collect();
            let shown = match &shown[..] {
                [one] => one.clone(),
                [first @ .., last] => format!("{} and {last}", first.join(", ")),
                [] => String::new(),
            };
            let at = match given.parens {
                Some(parens) => Span::new(
                    parens.file,
                    parens.end.saturating_sub(1).max(parens.start),
                    parens.end,
                ),
                None => given.name,
            };
            let mut diagnostic = Diagnostic::error(
                "call.arguments",
                at,
                format!("`{}` also needs {shown}", sig.name),
            );
            // Some are part of the language.
            if missing[0].span != Span::default() {
                diagnostic = diagnostic.label(missing[0].span, "declared here");
            }
            self.report(diagnostic);
        }
        by.iter().map(Option::is_some).collect()
    }

    /// For a lambda in the place of a parameter that isn't a function: a later one that is, and that must be given.
    fn is_for_later(
        &mut self,
        sig: &Sig,
        names: &[Symbol],
        at: usize,
        arg: &Arg<'a>,
    ) -> Option<usize> {
        if !matches!(self.class_of(arg.value), Class::Lambda) {
            return None;
        }
        let takes = |param: &ParamSig| {
            let ty = self.c.below_optionals(param.ty);
            matches!(self.c.kind(ty), Ty::Func { .. } | Ty::Param(..) | Ty::Error)
        };
        if takes(&sig.params[at]) {
            return None;
        }
        let mut later = sig.params.iter().enumerate().skip(at + 1);
        let is_free = |p: &ParamSig| p.name != Symbol::EMPTY && !names.contains(&p.name);
        later
            .find(|(_, p)| !p.has_default && is_free(p) && takes(p))
            .map(|(i, _)| i)
    }

    /// Reports an argument that stands in the place of another parameter, and names it and those after it.
    fn misplaced(&mut self, sig: &Sig, place: usize, moved: &[(Span, usize)]) {
        let name_of = |param: usize| sig.params[param].name;
        let edits = moved.iter().map(|(at, param)| Edit {
            span: at.at_start(),
            text: format!("{}: ", name_of(*param)),
        });
        let (at, meant) = moved[0];
        self.report(
            Diagnostic::error(
                "call.arguments",
                at,
                format!(
                    "without a name, this is for `{}`, which isn't a function",
                    name_of(place)
                ),
            )
            .fix_edits(
                FixStatus::Likely,
                format!("name it `{}`", name_of(meant)),
                edits.collect(),
            ),
        );
    }

    fn unknown_argument(&mut self, sig: &Sig, name: Ident, given: &[Option<Span>]) {
        let free = sig.params.iter().zip(given).filter(|(_, g)| g.is_none());
        let free: Vec<&str> = free
            .map(|(p, _)| p.name.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        let mut diagnostic = Diagnostic::error(
            "call.unknown_name",
            name.span,
            format!("`{}` has no parameter `{}`", sig.name, name.name),
        );
        let better = similar(name.name.as_str(), free.iter().copied());
        match (better, &free[..]) {
            (Some(better), _) => {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    name.span,
                    better,
                );
            }
            (None, [one]) => {
                diagnostic = diagnostic.note(format!("the one that isn't given yet is `{one}`"));
            }
            _ if sig.params.is_empty() => diagnostic = diagnostic.note("it has no parameters"),
            _ => {
                diagnostic =
                    diagnostic.note(format!("its parameters: {}", self.c.show_params(sig)));
            }
        }
        self.report(diagnostic);
    }
}
