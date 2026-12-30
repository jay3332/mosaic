//! Something with a name that is used as a value, without calling it.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{EnumId, Expr, ExprKind, FuncId, Ty, TyId, TypeTable};

use super::members::Target;
use super::{Body, Passing, Want};
use crate::checker::Mention;
use crate::decl::Def;
use crate::effects::EffectKind;
use crate::members::TypeOrName;
use crate::text::list_of_names;

impl<'a> Body<'_, 'a> {
    /// A function that changes what it is called on, used as a value.
    fn changing_func(&mut self, func: FuncId, span: Span) -> Expr {
        let name = self.c.sig(func).name;
        self.report(
            Diagnostic::error(
                "name.not_a_value",
                span,
                format!("`{name}` changes the value it is called on, so it can only be called"),
            )
            .note(format!(
                "a lambda can call it: `() => {}(…)`",
                self.shorten(span)
            )),
        );
        self.error(span)
    }

    // Using a name without calling it

    pub(super) fn use_target(&mut self, target: Target<'a>, want: Want, span: Span) -> Expr {
        let passing = self.passing.take();
        let function = want.map(|w| self.c.below_optionals(w));
        match target {
            Target::Value(value) => self.pass_value(value, passing, span),
            Target::Error => self.error(span),
            Target::Func { func, known, this } => {
                // A constant of a type with type parameters.
                if let crate::decl::Source::Value(_) = self.c.funcs[func].source
                    && this.is_none()
                {
                    return self.generic_const(func, &known, want, span);
                }
                if self.is_lending(func, span) {
                    return self.error(span);
                }
                if self.is_out_of_place(func, span)
                    || this.is_none() && self.is_uncalled(func, function, span)
                {
                    return self.error(span);
                }
                self.func_value(
                    super::func_value::Named::Func(func),
                    known,
                    this,
                    function,
                    passing,
                    span,
                )
            }
            Target::Several {
                funcs,
                this,
                mutating,
                ..
            } => {
                let sigs: Vec<_> = funcs.iter().map(|(f, _)| self.c.sig(*f)).collect();
                let fitting: Vec<usize> = match function.map(|w| self.c.kind(w)) {
                    Some(Ty::Func { params, .. }) => {
                        let fits = |i: &usize| sigs[*i].params.len() == params.len();
                        (0..sigs.len()).filter(fits).collect()
                    }
                    None | Some(Ty::Infer(_)) => (0..sigs.len()).collect(),
                    Some(_) => Vec::new(),
                };
                let first = fitting.first().copied().unwrap_or(0);
                let meant = |i: &usize| *i == first || sigs[first].can_tell_apart(&sigs[*i]);
                let meant: Vec<usize> = fitting.into_iter().filter(meant).collect();
                if meant.len() > 1 {
                    let heads = meant.iter().map(|i| self.c.show_head(&sigs[*i]));
                    let message = format!(
                        "there are {}, and nothing here says which one is meant",
                        list_of_names(heads)
                    );
                    self.report(Diagnostic::error("type.unknown", span, message).note(
                        "a call says it with its arguments, and so does a lambda with such a call",
                    ));
                    return self.error(span);
                }
                let (func, known) = funcs[first].clone();
                if mutating.contains(&func) {
                    return self.changing_func(func, span);
                }
                self.func_value(
                    super::func_value::Named::Func(func),
                    known,
                    this,
                    function,
                    passing,
                    span,
                )
            }
            Target::Trait {
                of,
                args,
                method,
                on,
                this,
            } => {
                let known = args.iter().map(|a| Some(*a)).collect();
                let named = super::func_value::Named::Trait {
                    of,
                    args,
                    method,
                    on,
                };
                self.func_value(named, known, this, function, passing, span)
            }
            Target::Service(id, method) => self.func_value(
                super::func_value::Named::Service(id, method),
                Vec::new(),
                None,
                function,
                passing,
                span,
            ),
            Target::Event(number, sig) => self.event_value(number, &sig, span),
            Target::Reload(cell) => self.reload_value(cell, span),
            Target::Over(kernel, _) => self.over_as_value(kernel, span),
            Target::Relation(value, name) => self.relation_alone(&value, name),
            Target::Case(id, case, known) => self.case_value(id, case, known, want, span),
            Target::Type(of) => {
                let shown = self.shorten(span);
                let mut diagnostic = Diagnostic::error(
                    "name.not_a_value",
                    span,
                    format!("`{shown}` is a type, not a value"),
                );
                if let TypeOrName::Type(ty) = of
                    && let Ty::Struct(id, _) = self.c.kind(ty)
                {
                    let fields = self.c.program.structs[*id].fields.iter();
                    let fields: Vec<&str> = fields.map(|f| f.name.as_str()).collect();
                    diagnostic = diagnostic.note(format!(
                        "a value is made with `{shown}({})`",
                        fields.join(": …, ") + if fields.is_empty() { "" } else { ": …" }
                    ));
                }
                self.report(diagnostic);
                self.error(span)
            }
            Target::Mutating { func, .. } => self.changing_func(func, span),
            Target::With(..) | Target::From(_) | Target::Clamp(_) => {
                let shown = self.shorten(span);
                self.report(
                    Diagnostic::error(
                        "name.not_a_value",
                        span,
                        format!("`{shown}` can only be called"),
                    )
                    .note(format!("a lambda can call it: `x => {shown}(x)`")),
                );
                self.error(span)
            }
            Target::Other(id) => {
                self.not_a_value(Def::Other(id), span);
                self.error(span)
            }
            Target::NotAValue(crate::decl::Def::Service(id))
                if let Some(value) = self.stand_in(id, span) =>
            {
                value
            }
            Target::NotAValue(def) => {
                self.not_a_value(def, span);
                self.error(span)
            }
        }
    }

    /// A function value with effects goes where only functions without them may go.
    fn pass_value(&mut self, value: Expr, passing: Option<Passing>, span: Span) -> Expr {
        if let Some(passing) = passing
            && passing.must_be_pure
            && self.c.is_action(value.ty)
        {
            let shown = self.show(value.ty);
            self.report(
                Diagnostic::error(
                    "effect.hidden",
                    span,
                    format!("a `{shown}` can have effects, and the function called here promises that its parameter has none"),
                )
                .note("only parameters with a type such as `() -> void` take functions with effects"),
            );
        }
        value
    }

    /// `Map.empty` and the like: a constant whose type has type parameters.
    fn generic_const(
        &mut self,
        func: FuncId,
        known: &[Option<TyId>],
        want: Want,
        span: Span,
    ) -> Expr {
        let sig = self.c.sig(func);
        let mut known = known.to_vec();
        known.resize(sig.generics.len(), None);
        if let Some(want) = want {
            let want = self.c.below_optionals(want);
            let mut found = known.clone();
            if self.c.unify(sig.ret, want, &mut found) {
                known = found;
            }
        }
        if known.iter().any(Option::is_none) {
            let shown = self.shorten(span);
            self.unknown_type(span, &format!("`{shown}` has"), "`let x: … = …`");
            return self.error(span);
        }
        let args = known_types(&known);
        let ty = self.c.subst(sig.ret, &args, None);
        self.effect(EffectKind::Call(func), span);
        self.mention(Mention::Func(func), span);
        Expr::new(ExprKind::Call(func, args, Vec::new()), ty, span)
    }

    /// Reports a function such as `Motions.spring` that stands where what it gives is expected.
    fn is_uncalled(&mut self, func: FuncId, want: Want, span: Span) -> bool {
        let Some(want) = want else {
            return false;
        };
        let sig = self.c.sig(func);
        let is_made = matches!(self.c.kind(want), Ty::Struct(..)) && sig.ret == want;
        if !is_made || sig.params.is_empty() {
            return false;
        }
        let made = self.show(want);
        let shown = self.c.show_params(&sig);
        self.report(
            Diagnostic::error(
                "name.not_a_value",
                span,
                format!(
                    "`{}` makes a `{made}` out of what it is given, so it needs that here",
                    sig.name
                ),
            )
            .label(sig.params[0].span, "declared here")
            .note(format!("it takes {shown}")),
        );
        true
    }

    /// A case that is used without parentheses.
    fn case_value(
        &mut self,
        id: EnumId,
        case: u32,
        known: Vec<Option<TyId>>,
        want: Want,
        span: Span,
    ) -> Expr {
        let sig = self.c.case_sig(id, case);
        let count = sig.generics.len();
        let mut known = known;
        known.resize(count, None);
        if let Some(want) = want {
            let below = self.c.below_optionals(want);
            let below = self.c.underlying(below);
            let mut found = known.clone();
            if self.c.unify(sig.ret, below, &mut found) {
                known = found;
            }
        }
        let args = known_types(&known);
        let mut payload = Vec::new();
        for param in &sig.params {
            let ty = self.c.subst(param.ty, &args, None);
            if ty != TypeTable::VOID {
                let name = self.c.program.enums[id].name;
                let shown = self.c.show_params(&sig);
                self.report(
                    Diagnostic::error(
                        "name.not_a_value",
                        span,
                        format!(
                            "the case `{}` of `{name}` has a payload, so it needs one here",
                            sig.name
                        ),
                    )
                    .label(param.span, "declared here")
                    .note(format!("it takes {shown}")),
                );
                return self.error(span);
            }
            payload.push(self.void(span));
        }
        if known.iter().any(Option::is_none) {
            let shown = self.shorten(span);
            let name = self.c.program.enums[id].name;
            self.unknown_type(
                span,
                &format!("`{shown}` has"),
                &format!("`let x: {name}<…> = …`"),
            );
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Enum(id, args));
        Expr::new(ExprKind::Variant(case, payload), ty, span)
    }
}

/// Type arguments, with errors for those that nobody knows.
pub(super) fn known_types(known: &[Option<TyId>]) -> Vec<TyId> {
    known
        .iter()
        .map(|k| k.unwrap_or(TypeTable::ERROR))
        .collect()
}
