//! Operators that are functions of a type: `price + shipping` calls `func +` of `Money`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, FuncId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op};

use super::call::after;
use super::infer::is_inert;
use super::{Body, Ret, Want};
use crate::checker::{Checker, Mention};
use crate::effects::EffectKind;
use crate::members::Candidate;
use crate::signs::SignFunc;
use crate::text::list_of_names;

/// Operators between two values that a type can define.
const BETWEEN: [Op; 8] = [
    Op::Add,
    Op::Sub,
    Op::Mul,
    Op::Div,
    Op::Rem,
    Op::BitAnd,
    Op::BitOr,
    Op::BitXor,
];

/// `.append`, `!.append`: a member of the type that stands on the other side.
pub(super) fn is_implied(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Implied(_) => true,
        ast::ExprKind::Paren(e) | ast::ExprKind::Unary(_, e) => is_implied(e),
        ast::ExprKind::Member { object, .. } => is_implied(object),
        ast::ExprKind::Call(call) => is_implied(&call.callee),
        _ => false,
    }
}

/// Whether an expression stays what it is beside any operator.
fn is_short(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    matches!(
        e.kind,
        K::Name(_) | K::Number(_) | K::Paren(_) | K::Member { .. } | K::Call(_)
    )
}

impl Checker<'_> {
    /// Writes the body of a function that only applies a sign to its parameters, for a trait that asks for one that the type has
    /// already. False if the type has none with these types.
    pub(crate) fn sign_body(&mut self, id: FuncId, sign: Symbol) -> bool {
        let func = &self.program.funcs[id];
        let (ret, span) = (func.ret, func.span);
        let params: Vec<TyId> = func.locals.iter().map(|l| l.ty).collect();
        let env = self.env_of(id, func.generics.clone().into());
        let info = &self.funcs[id];
        let (names, owner) = (info.names.clone(), info.owner);
        let this = self.this_of(owner);
        let mut body = Body::new(self, env, names, this);
        body.func = Some(id);
        body.enter(Ret::Known(ret), false);
        let count = params.len() as u32;
        let mut values = params.into_iter().map(|ty| {
            let local = body.temporary(ty, span);
            Expr::new(ExprKind::Local(local), ty, span)
        });
        let (first, second) = (values.next(), values.next());
        drop(values);
        body.frame().params = count;
        let Some(first) = first else {
            return false;
        };
        let first = body.without_refinement(first);
        let value = match second {
            None => body.first_sign(sign, first, span, false).ok(),
            Some(second) => {
                let op = BETWEEN.into_iter().find(|op| op.text() == sign.as_str());
                let second = body.without_refinement(second);
                op.and_then(|op| body.operate(op, first, second, span, false).ok())
            }
        };
        match value.filter(|value| value.ty == ret) {
            Some(value) => {
                body.finish(id, value);
                true
            }
            None => false,
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// `-a` and `!a` for a value of a type that isn't built in. Gives the value back if there is no function for it.
    pub(super) fn own_first_sign(
        &mut self,
        sign: Symbol,
        value: Expr,
        span: Span,
        with_traits: bool,
    ) -> Result<Expr, Box<Expr>> {
        let funcs = self.c.sign_funcs(value.ty, sign, 0, with_traits, &self.env);
        match funcs.into_iter().next() {
            Some(func) => Ok(self.call_sign(func, vec![value], span)),
            None => Err(Box::new(value)),
        }
    }

    /// `a ∘ b` as a call of a function of one of the types. Gives the operands back if there is none.
    pub(super) fn own_sign(
        &mut self,
        op: Op,
        left: Expr,
        right: Expr,
        span: Span,
        with_traits: bool,
    ) -> Result<Expr, Box<(Expr, Expr)>> {
        let sign = Symbol::new(op.text());
        let funcs = self.c.sign_funcs(left.ty, sign, 1, with_traits, &self.env);
        if let Some((func, operand)) = self.sign_for(funcs, right.ty) {
            return match self.try_convert(right, operand) {
                Ok(right) => Ok(self.call_sign(func, vec![left, right], span)),
                Err(right) => Err(Box::new((left, right))),
            };
        }
        if !matches!(op, Op::Add | Op::Mul) || !self.c.is_number_or_ratio(left.ty) {
            return Err(Box::new((left, right)));
        }
        // `n * v` means `v * n`, and `n` is still evaluated first.
        let funcs = self.c.sign_funcs(right.ty, sign, 1, with_traits, &self.env);
        let Some((func, operand)) = self.sign_for(funcs, left.ty) else {
            return Err(Box::new((left, right)));
        };
        let left = match self.try_convert(left, operand) {
            Ok(left) => left,
            Err(left) => return Err(Box::new((left, right))),
        };
        let mut before = Vec::new();
        let left = if is_inert(&right) || is_inert(&left) {
            left
        } else {
            self.name_value(left, &mut before)
        };
        let value = self.call_sign(func, vec![right, left], span);
        Ok(after(before, value))
    }

    /// The function whose operand has a type, or the only one that it fits as an `int` fits a `float`.
    fn sign_for(&mut self, funcs: Vec<SignFunc>, ty: TyId) -> Option<(SignFunc, TyId)> {
        if let Some(func) = funcs.iter().find(|f| f.operand == Some(ty)) {
            return Some((func.clone(), ty));
        }
        let is_number = self.c.is_number_or_ratio(ty);
        let mut fitting = funcs.into_iter().filter_map(|func| {
            let operand = func.operand?;
            let fits = self.c.has_error(operand)
                || is_number && self.is_number(operand) && self.fits(ty, operand);
            fits.then_some((func, operand))
        });
        let first = fitting.next()?;
        fitting.next().is_none().then_some(first)
    }

    fn call_sign(&mut self, sign: SignFunc, values: Vec<Expr>, span: Span) -> Expr {
        self.effect(EffectKind::Call(sign.func), span);
        self.mention(Mention::Func(sign.func), span);
        let kind = match sign.from {
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty: on,
                type_args: Vec::new(),
                values,
            },
            Candidate::Member { args, .. } => {
                let args = args.into_iter().map(|a| a.unwrap_or(TypeTable::ERROR));
                ExprKind::Call(sign.func, args.collect(), values)
            }
            _ => ExprKind::Error,
        };
        Expr::new(kind, sign.ret, span)
    }

    /// The number that a literal is beside a value whose type has a function for the sign. There is at most one.
    /// `is_before` is whether the literal stands before the sign.
    pub(super) fn number_beside(&mut self, op: Op, ty: TyId, is_before: bool) -> Want {
        if is_before && !matches!(op, Op::Add | Op::Mul) || !BETWEEN.contains(&op) {
            return None;
        }
        let sign = Symbol::new(op.text());
        let funcs = self.c.sign_funcs(ty, sign, 1, true, &self.env);
        let mut operands = funcs.iter().filter_map(|f| f.operand);
        operands.find(|operand| self.is_number(*operand))
    }

    /// The type of `.append` beside a value.
    pub(super) fn implied_beside(&mut self, op: Op, ty: TyId) -> Want {
        match self.c.kind(ty) {
            Ty::Enum(..) => Some(ty),
            Ty::Struct(..) | Ty::Param(..) | Ty::SelfTy => {
                let sign = Symbol::new(op.text());
                let funcs = self.c.sign_funcs(ty, sign, 1, true, &self.env);
                (!funcs.is_empty()).then_some(ty)
            }
            _ => None,
        }
    }

    // Messages

    /// Whether a type has any function for a sign.
    pub(super) fn has_signs(&mut self, ty: TyId) -> bool {
        !self.c.signs_shown(ty, &self.env).is_empty()
    }

    /// Says which signs a type has, if it has any.
    pub(super) fn with_signs_of(&mut self, diagnostic: Diagnostic, ty: TyId) -> Diagnostic {
        let has = self.c.signs_shown(ty, &self.env);
        if has.is_empty() {
            return diagnostic;
        }
        diagnostic.note(format!(
            "`{}` has {}",
            self.show(ty),
            list_of_names(has.iter())
        ))
    }

    /// Whether an operator on these types is a mistake in the declaration of a sign, which is reported there.
    pub(super) fn is_sign_reported(&mut self, op: Op, types: [TyId; 2]) -> bool {
        let sign = Symbol::new(op.text());
        let mut types = types.into_iter();
        types.any(|ty| {
            self.c.has_wrong_sign(ty, sign, &self.env) || self.c.may_have_more(ty, &self.env)
        })
    }

    /// What can be said about an operator between two values, one of which has a type with signs, or could have one. `None` if
    /// that isn't so.
    pub(super) fn about_own_signs(
        &mut self,
        mut diagnostic: Diagnostic,
        op: Op,
        [(x, a), (y, b)]: [(TyId, &'a ast::Expr); 2],
        span: Span,
    ) -> Option<Diagnostic> {
        let sign = op.text();
        let is_change = self
            .c
            .text(Span::new(span.file, a.span.end, b.span.start))
            .trim_start()
            .starts_with(&format!("{sign}="));
        if x == y
            && let Ty::Enum(id, _) = *self.c.kind(x)
            && matches!(op, Op::BitOr | Op::BitAnd | Op::BitXor)
            && self.c.is_plain_enum(id)
            && self.c.signs_shown(x, &self.env).is_empty()
        {
            let shown = self.show(x);
            let cases = [a, b].map(|e| {
                let text = self.c.text(e.span);
                let name = text.rsplit('.').next().unwrap_or(text);
                let is_case =
                    text.contains('.') && name.chars().all(|c| c.is_alphanumeric() || c == '_');
                is_case.then(|| format!(".{name}"))
            });
            let example = match cases {
                [Some(a), Some(b)] => format!("`[{a}, {b}]`"),
                _ => "`[a, b]`".to_owned(),
            };
            return Some(
                diagnostic.note(format!("a `Set<{shown}>` holds several of them: {example}")),
            );
        }
        let of_x = self.c.signs_shown(x, &self.env);
        let of_y = match x == y {
            true => Vec::new(),
            false => self.c.signs_shown(y, &self.env),
        };
        let (ty, has) = match (of_x.is_empty(), of_y.is_empty()) {
            (false, _) => (x, of_x),
            (true, false) => (y, of_y),
            (true, true) => return self.without_bound(diagnostic, op, [(x, a), (y, b)]),
        };
        let shown = self.show(ty);
        let is_last = ty == y && x != y;
        if x == y {
            diagnostic.message = format!("`{sign}` doesn't work between two `{shown}`");
        } else if is_last && self.c.is_number_or_ratio(x) {
            diagnostic.message = format!("`{shown}` has no `{sign}` with a number in front");
        }
        // `1 - z` is `-z + 1`.
        if is_last
            && !is_change
            && op == Op::Sub
            && is_short(a)
            && is_short(b)
            && has.iter().any(|s| s == "-a")
        {
            let funcs = self.c.sign_funcs(y, Symbol::new("+"), 1, true, &self.env);
            let is_literal = matches!(a.kind, ast::ExprKind::Number(_));
            let number = funcs.iter().filter_map(|f| f.operand);
            let fits = number
                .filter(|o| self.is_number(*o))
                .any(|o| is_literal || o == x);
            if fits {
                let new = format!("-{} + {}", self.c.text(b.span), self.c.text(a.span));
                return Some(diagnostic.fix(
                    FixStatus::Likely,
                    format!("write `{new}`"),
                    span,
                    new,
                ));
            }
        }
        // A type parameter can get more by another bound.
        if let Ty::Param(..) = self.c.kind(ty)
            && !has.iter().any(|s| s.starts_with(&format!("a {sign} ")))
        {
            return self.without_bound(diagnostic, op, [(x, a), (y, b)]);
        }
        Some(diagnostic.note(format!("`{shown}` has {}", list_of_names(has.iter()))))
    }

    /// For `a + b` where a type parameter has no `+`: the bound that gives it one.
    fn without_bound(
        &mut self,
        diagnostic: Diagnostic,
        op: Op,
        [(x, a), (y, _)]: [(TyId, &'a ast::Expr); 2],
    ) -> Option<Diagnostic> {
        let is_param = |s: &Self, ty: TyId| matches!(s.c.kind(ty), Ty::Param(..));
        let (ty, other) = match (is_param(self, x), is_param(self, y)) {
            (true, _) => (x, y),
            (false, true) if matches!(op, Op::Add | Op::Mul) => (y, x),
            _ => return None,
        };
        let sign = Symbol::new(op.text());
        let methods = self.c.trait_methods.get(&sign).cloned();
        let mut methods = methods.unwrap_or_default();
        // One of the program's own goes before one that has to be imported.
        methods.sort_by_key(|(of, _)| {
            let module = self.c.traits[*of].map(|place| place.module);
            module.is_none_or(|module| self.c.modules[module].is_std)
        });
        for (of, method) in methods {
            let asking = &self.c.program.traits[of];
            let (name, func) = (asking.name, asking.methods[method as usize]);
            // `Multiply<float>` of `std.num`: its operand is its only type parameter.
            let written = self.c.written_params(of);
            let args = match written {
                0 if asking.generics.is_empty() => Vec::new(),
                1 if self.c.traits[of].is_some_and(|t| self.c.modules[t.module].is_std) => {
                    vec![other]
                }
                _ => continue,
            };
            let sig = self.c.sig(func);
            let [param] = &sig.params[..] else {
                continue;
            };
            let operand = param.ty;
            let operand = self.c.subst(operand, &args, Some(ty));
            let is_fit = operand == other || self.is_number(operand) && self.is_number(other);
            if !is_fit {
                continue;
            }
            let Some(def) = self.c.traits[of].as_ref().map(|t| t.def) else {
                continue;
            };
            let Some(import) = self.c.reach(self.env.module, name, def) else {
                continue;
            };
            let count = diagnostic.fixes.len();
            // Most code goes on with what comes out as with what went in.
            let shown = self.show(ty);
            let types = self.c.types_of_trait(of);
            let output = types.first().map(|part| format!("{} = {shown}", part.path));
            let given = args.first().filter(|arg| **arg != ty);
            let given = given.map(|arg| self.show(*arg));
            let parts: Vec<String> = given.into_iter().chain(output).collect();
            let wanted = match parts.is_empty() {
                true => name.to_string(),
                false => format!("{name}<{}>", parts.join(", ")),
            };
            let mut diagnostic = self.c.with_bound(diagnostic, ty, &wanted, a.span);
            if let Some(fix) = diagnostic.fixes.get_mut(count) {
                let edits: Vec<Edit> = import;
                fix.edits.extend(edits);
            }
            return Some(diagnostic);
        }
        let shown = self.show(ty);
        let operand = match other == ty {
            true => "Self".to_owned(),
            false => self.show(other),
        };
        Some(diagnostic.note(format!(
            "a type parameter has what its bounds ask for: with `trait Alike {{ func {sign}(other: {operand}) -> Self }}`, that is `{shown}: Alike`"
        )))
    }
}
