//! Operators.

use mosaic_ir::{BinaryOp, Const, Conversion, Dim, Expr, ExprKind, IntTy, Ty, TyId, UnaryOp};

use super::Fun;
use super::args::Want;
use super::value::{Fx, Own, Stops, Val, prec};
use crate::items::Op;
use crate::types::layout::{Repr, int_name, int_suffix};

/// What an operator is in C, and how tightly it binds.
const fn sign(op: BinaryOp) -> (&'static str, u8) {
    match op {
        BinaryOp::Eq => ("==", prec::EQUAL),
        BinaryOp::Ne => ("!=", prec::EQUAL),
        BinaryOp::Lt => ("<", prec::LESS),
        BinaryOp::Le => ("<=", prec::LESS),
        BinaryOp::Gt => (">", prec::LESS),
        BinaryOp::Ge => (">=", prec::LESS),
        BinaryOp::Add => ("+", prec::ADD),
        BinaryOp::Sub => ("-", prec::ADD),
        BinaryOp::Mul => ("*", prec::MUL),
        BinaryOp::Div => ("/", prec::MUL),
        BinaryOp::Rem => ("%", prec::MUL),
        BinaryOp::BitAnd => ("&", prec::BITS),
        BinaryOp::BitOr => ("|", prec::BITS),
        BinaryOp::BitXor => ("^", prec::BITS),
        BinaryOp::Shl => ("<<", prec::SHIFT),
        BinaryOp::Shr => (">>", prec::SHIFT),
    }
}

/// `a op b`, with parentheses where C or its compilers want them.
pub(crate) fn join(a: &Val, op: BinaryOp, b: &Val) -> Val {
    let (text, level) = sign(op);
    let (left, right) = match op {
        BinaryOp::Add | BinaryOp::Mul => (level, level + 1),
        BinaryOp::Sub | BinaryOp::Div => (level, level + 1),
        BinaryOp::Rem => (prec::UNARY, prec::UNARY),
        BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Shl | BinaryOp::Shr => {
            (prec::UNARY, prec::UNARY)
        }
        _ => (prec::ADD, prec::ADD),
    };
    let right = if b.text.starts_with('-') {
        prec::ONE
    } else {
        right
    };
    Val::new(
        format!("{} {text} {}", a.at(left), b.at(right)),
        level,
        a.fx.and(b.fx),
    )
}

/// The type without a sign that has the same size.
const fn unsigned(ty: IntTy) -> IntTy {
    match ty {
        IntTy::I8 | IntTy::U8 => IntTy::U8,
        IntTy::I16 | IntTy::U16 => IntTy::U16,
        IntTy::I32 | IntTy::U32 => IntTy::U32,
        IntTy::I64 | IntTy::U64 => IntTy::U64,
    }
}

/// Integers that C calculates with as `int`, so that results have to be made small again.
const fn is_small(ty: IntTy) -> bool {
    ty.bits() < 32
}

impl<'p> Fun<'_, 'p> {
    pub(crate) fn unary(&mut self, op: UnaryOp, a: &'p Expr, whole: &'p Expr) -> Val {
        let val = self.expr(a);
        let at_line = self.cx.at(whole.span);
        match (op, &self.cx.layouts.get(a.ty).repr) {
            (UnaryOp::Not, Repr::Bool) => val.without_not().unwrap_or_else(|| {
                Val::new(format!("!{}", val.at(prec::UNARY)), prec::UNARY, val.fx)
            }),
            (UnaryOp::Not, Repr::Int(ty)) => {
                let text = format!("~{}", val.at(prec::UNARY));
                let text = if is_small(*ty) {
                    format!("({}){text}", int_name(*ty))
                } else {
                    text
                };
                Val::new(text, prec::UNARY, val.fx)
            }
            (_, Repr::Int(ty))
                if ty.signed()
                    && (self.cx.proofs.is_safe(whole) || self.is_above_least(a, *ty)) =>
            {
                let text = format!("-{}", val.at(prec::ONE));
                let text = if is_small(*ty) {
                    format!("({})({text})", int_name(*ty))
                } else {
                    text
                };
                Val::new(text, prec::UNARY, val.fx.and(Fx::RELIES))
            }
            (_, Repr::Int(ty)) => {
                let fx = val.fx.and(self.stop("int.overflow", whole));
                Val::one(
                    format!("mos_neg_{}({}, {at_line})", int_suffix(*ty), val.text),
                    fx,
                )
            }
            _ => Val::new(format!("-{}", val.at(prec::ONE)), prec::UNARY, val.fx),
        }
    }

    /// Stopping with a code at the line of an expression.
    pub(crate) fn stop(&self, code: &'static str, e: &Expr) -> Fx {
        Fx::stop(
            code,
            self.cx
                .line(e.span)
                .map_or(0, |(file, line)| file << 20 | line),
        )
    }

    fn is_above_least(&self, e: &Expr, ty: IntTy) -> bool {
        self.cx
            .proofs
            .range(e)
            .is_some_and(|r| r.least > ty.range().0)
    }

    pub(crate) fn binary(
        &mut self,
        op: BinaryOp,
        a: &'p Expr,
        b: &'p Expr,
        whole: &'p Expr,
    ) -> Val {
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne)
            && let Some(val) = self.compare_with_none(op, a, b)
        {
            return val;
        }
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne)
            && let Some(val) = self.compare_part(op, a, b)
        {
            return val;
        }
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne)
            && let Some(ty) = self.held(a).or_else(|| self.held(b))
            && self.fits(a, ty)
            && self.fits(b, ty)
        {
            let vals = self.operands(&[(a, Want::Held(ty)), (b, Want::Held(ty))]);
            return self.equal(op, &vals[0], &vals[1], ty);
        }
        let vals = self.operands(&[(a, Want::Lent), (b, Want::Lent)]);
        self.operate(op, &vals[0], a.ty, &vals[1], b, whole)
    }

    /// `text.slice(start, end) == other` makes no text of the part.
    fn compare_part(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr) -> Option<Val> {
        if self.cx.layouts.get(a.ty).repr != Repr::Str {
            return None;
        }
        let part = |e: &'p Expr| match &e.kind {
            ExprKind::Call(func, _, args) if self.cx.is_intrinsic(*func, "string.slice") => {
                Some(args)
            }
            _ => None,
        };
        let (args, is_first) = match (part(a), part(b)) {
            (Some(args), _) => (args, true),
            (None, Some(args)) => (args, false),
            (None, None) => return None,
        };
        // They are evaluated in the order of the program.
        let mut wants: Vec<_> = args.iter().map(|e| (e, Want::Lent)).collect();
        wants.insert(
            if is_first { args.len() } else { 0 },
            (if is_first { b } else { a }, Want::Lent),
        );
        let mut vals = self.operands(&wants);
        if !is_first {
            vals.rotate_left(1);
        }
        let texts: Vec<&str> = vals.iter().map(|val| val.text.as_str()).collect();
        let text = format!("mos_str_part_is({})", texts.join(", "));
        let fx = vals.iter().fold(Fx::NONE, |fx, val| fx.and(val.fx));
        Some(if op == BinaryOp::Eq {
            Val::one(text, fx)
        } else {
            Val::new(format!("!{text}"), prec::UNARY, fx)
        })
    }

    /// `x == none` needs no value to compare with.
    fn compare_with_none(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr) -> Option<Val> {
        let of = match (&a.kind, &b.kind) {
            (_, ExprKind::None) => a,
            (ExprKind::None, _) => b,
            _ => return None,
        };
        let val = self.wanted(of, Want::Lent);
        Some(self.has_value(&val, of.ty, op == BinaryOp::Ne))
    }

    /// Asks whether an optional has a value, or, when `wanted` is false, whether it has none.
    pub(crate) fn has_value(&mut self, val: &Val, ty: TyId, wanted: bool) -> Val {
        if let Some(pointer) = &val.pointer {
            let op = if wanted { "!=" } else { "==" };
            return Val::new(format!("{pointer} {op} NULL"), prec::EQUAL, val.fx);
        }
        let own = Val {
            own: Own::Plain,
            is_place: false,
            pointer: None,
            ..val.clone()
        };
        match &self.cx.layouts.get(ty).repr {
            Repr::Opt(_) => {
                let has = Val::one(val.member("has"), val.fx);
                if wanted {
                    has
                } else {
                    Val::new(format!("!{}", has.text), prec::UNARY, val.fx)
                }
            }
            Repr::OptView => {
                let kind = Val::one(val.member("kind"), val.fx);
                join(
                    &kind,
                    if wanted { BinaryOp::Ne } else { BinaryOp::Eq },
                    &Val::one("NULL", Fx::NONE),
                )
            }
            // Never `!pointer`: without its `!`, that is a pointer and no `bool`.
            Repr::OptPointer(_) | Repr::OptBox(_) => Val {
                prec: prec::EQUAL,
                text: format!(
                    "{} {} NULL",
                    own.at(prec::ADD),
                    if wanted { "!=" } else { "==" }
                ),
                ..own
            },
            _ => {
                let none = Val::one(self.cx.none(ty), Fx::NONE);
                join(
                    &own,
                    if wanted { BinaryOp::Ne } else { BinaryOp::Eq },
                    &none,
                )
            }
        }
    }

    /// `a op b` for two values, of which the first has type `ty`. `right` is where the second comes from.
    pub(crate) fn operate(
        &mut self,
        op: BinaryOp,
        a: &Val,
        ty: TyId,
        b: &Val,
        right: &Expr,
        whole: &Expr,
    ) -> Val {
        let fx = a.fx.and(b.fx);
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
            return self.equal(op, a, b, ty);
        }
        if matches!(
            op,
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
        ) {
            return self.order(op, a, b, ty);
        }
        let base = self.cx.layouts.base(ty);
        let is_bytes = matches!(self.cx.program.types.get(base), Ty::Dim(Dim::Bytes));
        match &self.cx.layouts.get(ty).repr {
            Repr::Int(_)
                if is_bytes && !matches!(self.cx.layouts.get(right.ty).repr, Repr::Int(_)) =>
            {
                let fx = fx.and(Fx {
                    stops: Stops::Any,
                    ..Fx::NONE
                });
                let text = format!(
                    "mos_bytes_scale({}, {}, {}, {})",
                    a.text,
                    b.text,
                    op == BinaryOp::Div,
                    self.cx.at(whole.span)
                );
                Val::one(text, fx)
            }
            Repr::Int(_) if is_bytes && op == BinaryOp::Div => Val::new(
                format!(
                    "(double){} / (double){}",
                    a.at(prec::UNARY),
                    b.at(prec::UNARY)
                ),
                prec::MUL,
                fx,
            ),
            Repr::Int(int) => {
                let is_safe = if let ExprKind::Binary(..) = whole.kind {
                    self.cx.proofs.is_safe(whole)
                } else {
                    false
                };
                self.int_op(op, *int, a, b, right, whole, is_safe)
            }
            Repr::F32 if op == BinaryOp::Rem => Val::new(
                format!("(float)mos_fmod({}, {})", a.text, b.text),
                prec::UNARY,
                fx,
            ),
            Repr::F32 => Val::new(format!("(float)({})", join(a, op, b).text), prec::UNARY, fx),
            Repr::F64 if op == BinaryOp::Rem => {
                Val::one(format!("mos_fmod({}, {})", a.text, b.text), fx)
            }
            _ => join(a, op, b),
        }
    }

    /// An operation on integers, checked unless `is_safe`.
    #[expect(
        clippy::too_many_arguments,
        reason = "both sides are needed as text and as what they come from"
    )]
    pub(crate) fn int_op(
        &mut self,
        op: BinaryOp,
        ty: IntTy,
        a: &Val,
        b: &Val,
        right: &Expr,
        whole: &Expr,
        is_safe: bool,
    ) -> Val {
        let both = a.fx.and(b.fx);
        let name = int_name(ty);
        let range = self.cx.proofs.range(right);
        // What is known about a number that stands there needs nothing before it.
        let is_constant = matches!(right.kind, ExprKind::Const(_))
            && matches!(
                op,
                BinaryOp::Div | BinaryOp::Rem | BinaryOp::Shl | BinaryOp::Shr
            );
        let fx = if is_constant {
            both
        } else {
            both.and(Fx::RELIES)
        };
        let small = |val: Val| {
            if is_small(ty) {
                Val::new(format!("({name})({})", val.text), prec::UNARY, fx)
            } else {
                Val { fx, ..val }
            }
        };
        let is_other =
            |number: i128| range.is_some_and(|r| number < r.least || number > r.greatest);
        let divides = is_other(0) && (!ty.signed() || is_other(-1));
        let shifts = range.is_some_and(|r| r.is_within(0, i128::from(ty.bits()) - 1));
        match op {
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => join(a, op, b),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul if is_safe => small(join(a, op, b)),
            BinaryOp::Div | BinaryOp::Rem if divides => small(join(a, op, b)),
            BinaryOp::Div if is_safe => small(join(a, op, b)),
            BinaryOp::Shl if is_safe || shifts => {
                let text = if ty.signed() || is_small(ty) {
                    let unsigned = int_name(unsigned(ty));
                    let wide = if is_small(ty) { "uint32_t" } else { unsigned };
                    let cut = if is_small(ty) && ty.signed() {
                        format!("({name})({unsigned})")
                    } else {
                        format!("({name})")
                    };
                    format!(
                        "{cut}(({wide}){} << {})",
                        a.at(prec::UNARY),
                        b.at(prec::UNARY)
                    )
                } else {
                    return Val {
                        fx,
                        ..join(a, op, b)
                    };
                };
                Val::new(text, prec::UNARY, fx)
            }
            BinaryOp::Shr if is_safe || shifts => small(join(a, op, b)),
            _ => {
                let fx = both;
                let (function, fx) = match op {
                    BinaryOp::Add => ("add", fx.and(self.stop("int.overflow", whole))),
                    BinaryOp::Sub => ("sub", fx.and(self.stop("int.overflow", whole))),
                    BinaryOp::Mul => ("mul", fx.and(self.stop("int.overflow", whole))),
                    BinaryOp::Div if !ty.signed() || is_other(-1) => {
                        ("div", fx.and(self.stop("int.divide_by_zero", whole)))
                    }
                    BinaryOp::Div if is_other(0) => {
                        ("div", fx.and(self.stop("int.overflow", whole)))
                    }
                    BinaryOp::Div => (
                        "div",
                        fx.and(Fx {
                            stops: Stops::Any,
                            ..Fx::NONE
                        }),
                    ),
                    BinaryOp::Rem if is_other(0) => ("rem", fx.and(Fx::RELIES)),
                    BinaryOp::Rem => ("rem", fx.and(self.stop("int.divide_by_zero", whole))),
                    BinaryOp::Shl => ("shl", fx.and(self.stop("int.shift", whole))),
                    _ => ("shr", fx.and(self.stop("int.shift", whole))),
                };
                let sure = if self.is_sure(whole) { "sure_" } else { "" };
                Val::one(
                    format!(
                        "mos_{sure}{function}_{}({}, {}, {})",
                        int_suffix(ty),
                        a.text,
                        b.text,
                        self.cx.at(whole.span)
                    ),
                    fx,
                )
            }
        }
    }

    fn equal(&mut self, op: BinaryOp, a: &Val, b: &Val, ty: TyId) -> Val {
        let layout = self.cx.layouts.get(ty);
        let fx = a.fx.and(b.fx);
        match layout.repr {
            Repr::Unit | Repr::Nothing => {
                Val::one(if op == BinaryOp::Eq { "true" } else { "false" }, fx)
            }
            _ if !layout.counted && !layout.is_aggregate() => {
                // `x == true`
                match (op, a.text.as_str(), b.text.as_str()) {
                    (BinaryOp::Eq, _, "true") | (BinaryOp::Ne, _, "false")
                        if layout.repr == Repr::Bool =>
                    {
                        a.clone().owned_by(Own::Plain)
                    }
                    _ => join(a, op, b),
                }
            }
            Repr::Str if b.text == "MOS_EMPTY" => {
                let not = if op == BinaryOp::Eq { "" } else { "!" };
                Val::new(
                    format!("{not}mos_str_is_empty({})", a.text),
                    if not.is_empty() {
                        prec::ONE
                    } else {
                        prec::UNARY
                    },
                    fx,
                )
            }
            _ => {
                let (a, b) = if layout.is_aggregate() {
                    (self.placed(a.clone(), ty), self.placed(b.clone(), ty))
                } else {
                    (a.clone(), b.clone())
                };
                let text = self.cx.op(&mut self.needs, Op::Eq, ty, &a.text, &b.text);
                if op == BinaryOp::Eq {
                    Val::one(text, fx)
                } else {
                    Val::new(format!("!{text}"), prec::UNARY, fx)
                }
            }
        }
    }

    fn order(&mut self, op: BinaryOp, a: &Val, b: &Val, ty: TyId) -> Val {
        let layout = self.cx.layouts.get(ty);
        let fx = a.fx.and(b.fx);
        let zero = Val::one("0", Fx::NONE);
        match layout.repr {
            Repr::Str => join(
                &Val::one(format!("mos_str_compare({}, {})", a.text, b.text), fx),
                op,
                &zero,
            ),
            Repr::Int(int)
                if !int.signed()
                    && b.text.trim_end_matches('u') == "0"
                    && a.is_fixed()
                    && matches!(op, BinaryOp::Lt | BinaryOp::Ge) =>
            {
                Val::one(if op == BinaryOp::Lt { "false" } else { "true" }, fx)
            }
            _ if !layout.is_aggregate() => join(a, op, b),
            _ => {
                let (a, b) = (self.placed(a.clone(), ty), self.placed(b.clone(), ty));
                let order = Val::one(
                    self.cx.op(&mut self.needs, Op::Order, ty, &a.text, &b.text),
                    fx,
                );
                // 2 is neither before nor after.
                match op {
                    BinaryOp::Lt | BinaryOp::Le => join(&order, op, &zero),
                    BinaryOp::Gt => join(&order, BinaryOp::Eq, &Val::one("1", Fx::NONE)),
                    _ => Val::new(format!("(unsigned){} <= 1", order.text), prec::LESS, fx),
                }
            }
        }
    }

    /// `&&` and `||`. The right side is only evaluated when the left one doesn't decide.
    pub(crate) fn logic(&mut self, is_and: bool, a: &'p Expr, b: &'p Expr) -> Val {
        let left = self.wanted(a, Want::Lent);
        if self.is_dead {
            return left;
        }
        let before = self.slots.len();
        let alive = self.alive();
        let (right, aside) = self.inside(|f| f.complete(b.ty, |f| f.wanted(b, Want::Lent)));
        let (sign, level) = if is_and {
            ("&&", prec::AND)
        } else {
            ("||", prec::OR)
        };
        if aside.is_empty() && !aside.is_dead && self.alive()[..before] == alive[..before] {
            // Compilers want parentheses where the two are mixed.
            let part = |val: &Val| {
                if val.prec == prec::AND && !is_and {
                    format!("({})", val.text)
                } else {
                    val.at(level)
                }
            };
            return Val::new(
                format!("{} {sign} {}", part(&left), part(&right)),
                level,
                left.fx.and(right.fx),
            );
        }
        let after = self.alive();
        self.set_alive(&alive);
        let result = self.spill(
            Val {
                own: Own::Plain,
                is_place: false,
                ..left
            },
            a.ty,
        );
        let head = if is_and {
            format!("if ({})", result.text)
        } else {
            format!("if (!{})", result.text)
        };
        let ((), aside) = self.inside(|f| {
            f.put(&aside);
            f.stmt(&format!("{} = {}", result.text, right.text), right.fx);
        });
        let mut branches = [(aside, after), (super::Aside::default(), alive)];
        self.join(before, &mut branches);
        self.braces(&head, &branches[0].0);
        if !branches[1].0.is_empty() {
            self.braces("else", &branches[1].0);
        }
        Val::place(result.text, Own::Plain, Fx::NONE)
    }

    pub(crate) fn convert(&mut self, how: Conversion, a: &'p Expr, whole: &'p Expr) -> Val {
        match how {
            Conversion::ToString => return self.text_of(a),
            Conversion::Wrap => return self.some(a, whole.ty),
            Conversion::FromNever => {
                self.expr(a);
                self.is_dead = true;
                return Val::constant("0", Own::Plain);
            }
            Conversion::TextView => {
                let val = self.wanted(a, Want::Own);
                return Val::given(format!("mos_view_text({})", val.text), val.fx);
            }
            _ => {}
        }
        let to = &self.cx.layouts.get(whole.ty).repr;
        let from = &self.cx.layouts.get(a.ty).repr;
        if let (ExprKind::Const(value), true) = (&a.kind, how != Conversion::Refine) {
            match (value, to) {
                (Const::Int(v), Repr::Int(int)) => {
                    return Val::constant(super::constant::int(*v, *int), Own::Plain);
                }
                (Const::Int(v), Repr::F64) => {
                    return Val::constant(super::constant::float(*v as f64), Own::Plain);
                }
                _ => {}
            }
        }
        let val = self.expr(a);
        if to == from {
            return val;
        }
        let name = match to {
            Repr::Int(int) => int_name(*int),
            Repr::F32 => "float",
            Repr::F64 => "double",
            _ => return val,
        };
        Val::new(
            format!("({name}){}", val.at(prec::UNARY)),
            prec::UNARY,
            val.fx,
        )
    }
}
