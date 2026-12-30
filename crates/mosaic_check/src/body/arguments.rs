//! Which parameter each argument of a call is for.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId};
use mosaic_syntax::ast::{self, Ident};

use super::Body;
use super::infer::{Arg, Class, Given};
use crate::decl::{ParamSig, Sig};
use crate::text::{count_of, list_of_names, similar};

impl<'a> Body<'_, 'a> {
    /// `min(a, b, c)` is `[a, b, c].min()`.
    fn of_a_list(&self, sig: &Sig, args: &[Arg<'a>], given: Given<'a>) -> Option<Vec<Edit>> {
        let name = sig.name.as_str();
        let is_ours = self.c.project.is_std(sig.params.first()?.span.file);
        if !is_ours || !matches!(name, "min" | "max") || args.iter().any(|a| a.name.is_some()) {
            return None;
        }
        let parens = given.parens?;
        let open = Span::new(parens.file, given.name.start, parens.start + 1);
        let close = self.c.closing(parens, ')');
        (self.c.text(open) == format!("{name}(")).then(|| {
            vec![
                Edit {
                    span: open,
                    text: "[".into(),
                },
                Edit {
                    span: close,
                    text: format!("].{name}()"),
                },
            ]
        })
    }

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
        let mut late = Vec::new();
        for (i, arg) in args.iter_mut().enumerate() {
            let param = match arg.name {
                Some(name) => {
                    named = true;
                    let found = sig.params.iter().position(|p| p.name == name.name);
                    let Some(found) = found else {
                        *failed = true;
                        self.unknown_argument(sig, name, &by, given);
                        continue;
                    };
                    found
                }
                None if named => {
                    *failed = true;
                    late.push(i);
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
                let diagnostic = Diagnostic::error(
                    "call.arguments",
                    arg.span,
                    format!("`{name}` is given twice"),
                )
                .label(first, "the first time here");
                // The first time, its place said that it is this one.
                self.report(match param < next {
                    true => diagnostic.note(format!("its parameters: {}", self.c.show_params(sig))),
                    false => diagnostic,
                });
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
        if !late.is_empty() {
            self.late_arguments(sig, args, &late, &mut by, &mut too_many);
        }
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
            if let Some(fix) = self.of_a_list(sig, args, given) {
                diagnostic = diagnostic.fix_edits(FixStatus::Certain, "ask a list of them", fix);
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

    /// Reports the arguments without a name that follow one with a name, and names all of them at once.
    fn late_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        late: &[usize],
        by: &mut [Option<Span>],
        too_many: &mut Vec<Span>,
    ) {
        let mut named = Vec::new();
        let mut last = None;
        for (i, arg) in args.iter_mut().enumerate() {
            if !late.contains(&i) {
                last = arg.param.or(last);
                continue;
            }
            // Most likely it has the name of its parameter, or its place behind the argument before.
            let next = last.map_or(0, |last| last + 1);
            let free = (next..by.len()).chain(0..next);
            let mut free = free.filter(|p| by[*p].is_none()).peekable();
            let first = free.peek().copied();
            let is_lambda = matches!(self.class_of(arg.value), Class::Lambda);
            let meant = free.find(|p| match arg.value.kind {
                ast::ExprKind::Name(name) => sig.params[*p].name == name,
                _ => is_lambda && self.takes_function(&sig.params[*p]),
            });
            let Some(param) = meant.or(first) else {
                too_many.push(arg.span);
                continue;
            };
            by[param] = Some(arg.span);
            // A value has a type of its own, and may be for another parameter.
            if arg.class != Class::Plain {
                arg.param = Some(param);
            }
            last = Some(param);
            named.push((arg.span, sig.params[param].name));
        }
        let Some((first, _)) = named.first() else {
            return;
        };
        let message = match named.len() {
            1 => "an argument without a name can't follow one with a name",
            _ => "arguments without a name can't follow one with a name",
        };
        let diagnostic = Diagnostic::error("call.order", *first, message);
        let diagnostic = name_them(diagnostic, FixStatus::Likely, &named);
        self.report(diagnostic);
    }

    /// Whether a lambda can be the argument for a parameter.
    fn takes_function(&self, param: &ParamSig) -> bool {
        let ty = self.c.below_optionals(param.ty);
        matches!(self.c.kind(ty), Ty::Func { .. } | Ty::Param(..) | Ty::Error)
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
        if self.takes_function(&sig.params[at]) {
            return None;
        }
        let mut later = sig.params.iter().enumerate().skip(at + 1);
        let is_free = |p: &ParamSig| p.name != Symbol::EMPTY && !names.contains(&p.name);
        later
            .find(|(_, p)| !p.has_default && is_free(p) && self.takes_function(p))
            .map(|(i, _)| i)
    }

    /// Says in one message that some arguments stand in another order than the parameters, if each of them fits just one of
    /// the others' places: `Border(2px, color.text)`, as in CSS. `marks` is where the messages about the arguments start.
    pub(super) fn other_order(
        &mut self,
        sig: &Sig,
        args: &[Arg<'a>],
        types: &[TyId],
        marks: usize,
    ) {
        let messages = &self.c.diagnostics[marks..];
        let is_wrong =
            |d: &Diagnostic, arg: &Arg| d.code == "type.mismatch" && d.span == arg.value.span;
        let wrong = args.iter().filter(|arg| {
            arg.name.is_none() && arg.param.is_some() && messages.iter().any(|d| is_wrong(d, arg))
        });
        let wrong: Vec<&Arg> = wrong.collect();
        if !(2..=4).contains(&wrong.len()) {
            return;
        }
        let places: Vec<usize> = wrong.iter().filter_map(|arg| arg.param).collect();
        // For each argument, the only one of these places that it fits.
        let mut right = Vec::new();
        for arg in &wrong {
            let found = self.quietly_expr(arg.value).ty;
            if self.c.has_error(found) {
                return;
            }
            let mut fits = places.iter().filter(|p| self.fits(found, types[**p]));
            let (Some(place), None) = (fits.next().copied(), fits.next()) else {
                return;
            };
            if right.contains(&place) {
                return;
            }
            right.push(place);
        }
        let spans: Vec<Span> = wrong.iter().map(|arg| arg.value.span).collect();
        let edits = places.iter().zip(&spans).filter_map(|(place, span)| {
            let from = right.iter().position(|p| p == place)?;
            Some(Edit {
                span: *span,
                text: self.c.text(spans[from]).to_owned(),
            })
        });
        let edits = edits.collect();
        let mut names = places.clone();
        names.sort_unstable();
        let names = names.iter().map(|p| format!("`{}`", sig.params[*p].name));
        let names: Vec<String> = names.collect();
        let message = match &names[..] {
            [first, second] => format!("`{}` takes {first} before {second}", sig.name),
            _ => format!("`{}` takes {} in this order", sig.name, names.join(", ")),
        };
        let mut place = 0;
        self.c.diagnostics.retain(|d| {
            place += 1;
            place <= marks || !(d.code == "type.mismatch" && spans.contains(&d.span))
        });
        self.report(
            Diagnostic::error("type.mismatch", spans[0], message).fix_edits(
                FixStatus::Certain,
                "put them in this order",
                edits,
            ),
        );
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

    fn unknown_argument(
        &mut self,
        sig: &Sig,
        name: Ident,
        given: &[Option<Span>],
        call: Given<'a>,
    ) {
        if let Some(diagnostic) = self.motion_of_property(sig, name) {
            return self.report(diagnostic);
        }
        if let Some(diagnostic) = self.sorted_downwards(sig, name, call) {
            return self.report(diagnostic);
        }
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

/// The fix that writes the names of arguments in front of them.
pub(super) fn name_them(
    diagnostic: Diagnostic,
    status: FixStatus,
    named: &[(Span, Symbol)],
) -> Diagnostic {
    if named.is_empty() || named.iter().any(|(_, name)| *name == Symbol::EMPTY) {
        return diagnostic;
    }
    let names = list_of_names(named.iter().map(|(_, name)| name));
    let title = match named.len() {
        1 => format!("name it {names}"),
        _ => format!("name them {names}"),
    };
    let edits = named.iter().map(|(at, name)| Edit {
        span: at.at_start(),
        text: format!("{name}: "),
    });
    diagnostic.fix_edits(status, title, edits.collect())
}
