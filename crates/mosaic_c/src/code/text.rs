//! Text made of parts.

use mosaic_ir::{Const, Conversion, Dim, Expr, ExprKind, IntTy, Ty, TyId};

use super::Fun;
use super::args::Want;
use super::value::{Fx, Own, Val, in_macro};
use crate::types::layout::Repr;

impl<'p> Fun<'_, 'p> {
    /// The macro that makes a part of a text out of a value of a primitive type.
    fn part_of(&self, ty: TyId) -> Option<&'static str> {
        Some(match self.cx.program.types.get(self.cx.layouts.base(ty)) {
            Ty::Str => "MOS_S",
            Ty::Int(IntTy::U64) => "MOS_U",
            Ty::Int(_) => "MOS_I",
            Ty::Float => "MOS_F",
            Ty::Float32 => "MOS_F32",
            Ty::Bool => "MOS_B",
            Ty::Char => "MOS_C",
            Ty::Dim(dim) => match dim {
                Dim::Px => "MOS_PX",
                Dim::Fr => "MOS_FR",
                Dim::Deg => "MOS_DEG",
                Dim::Duration => "MOS_MS",
                Dim::Ratio => "MOS_RATIO",
                Dim::Bytes => "MOS_BYTES",
            },
            _ => return None,
        })
    }

    /// `"$a"` for one value.
    pub(crate) fn text_of(&mut self, a: &'p Expr) -> Val {
        let val = self.wanted(a, Want::Lent);
        let ty = self.cx.program.types.get(self.cx.layouts.base(a.ty));
        match (ty, self.part_of(a.ty)) {
            (Ty::Str, _) => val,
            (Ty::Color, _) => Val::given(format!("mos_color_hex({})", val.text), val.fx),
            (Ty::Char, _) => Val::given(format!("mos_str_of_char({})", val.text), val.fx),
            (Ty::Int(int), _) if *int != IntTy::U64 => {
                Val::given(format!("mos_str_of_i64({})", val.text), val.fx)
            }
            (_, Some(part)) => Val::given(
                format!("MOS_FORMAT({part}({}))", in_macro(&val.text)),
                val.fx,
            ),
            _ => val,
        }
    }

    /// The parts of a text, without conversions that the runtime does itself, and without empty ones.
    fn text_parts(parts: &'p [Expr], cx: &crate::context::Cx) -> Vec<&'p Expr> {
        let mut out = Vec::new();
        for part in parts {
            match &part.kind {
                ExprKind::Const(Const::Str(text)) if text.as_str().is_empty() => {}
                ExprKind::Concat(inner) => out.extend(Self::text_parts(inner, cx)),
                ExprKind::Convert(Conversion::ToString, of)
                    if !matches!(cx.layouts.get(of.ty).repr, Repr::Color) =>
                {
                    out.push(of)
                }
                _ => out.push(part),
            }
        }
        out
    }

    /// `MOS_S(name), MOS_C('\n')`
    fn part_list(&mut self, parts: &[&'p Expr]) -> (String, Fx) {
        // Single characters are written as such, and need no strings.
        let wants: Vec<_> = (parts.iter())
            .filter(|p| single(p).is_none())
            .map(|p| (*p, Want::Lent))
            .collect();
        let mut vals = self.operands(&wants).into_iter();
        let mut texts = Vec::new();
        let mut fx = Fx::NONE;
        for part in parts {
            if let Some(c) = single(part) {
                texts.push(format!("MOS_C({})", super::constant::char(c)));
                continue;
            }
            // There are fewer when one of them never gives a value.
            let Some(val) = vals.next() else { break };
            let of = self.part_of(part.ty).unwrap_or("MOS_S");
            texts.push(format!("{of}({})", in_macro(&val.text)));
            fx = fx.and(val.fx);
        }
        (texts.join(", "), fx)
    }

    /// A string built from parts.
    pub(crate) fn concat(&mut self, parts: &'p [Expr], ty: TyId) -> Val {
        let parts = Self::text_parts(parts, self.cx);
        match parts.as_slice() {
            [] => Val::constant("MOS_EMPTY", Own::Static),
            [one] if matches!(self.cx.layouts.get(one.ty).repr, Repr::Str) => {
                let val = self.expr(one);
                self.want(val, ty, Want::Own)
            }
            [one] => self.text_of(one),
            _ => {
                let (text, fx) = self.part_list(&parts);
                Val::given(format!("MOS_FORMAT({text})"), fx)
            }
        }
    }

    /// `s = "$s…"` for a place that has a string: adds the other parts behind it. False when the text doesn't start with `s`.
    pub(crate) fn extend(
        &mut self,
        slot: &str,
        is_same: impl Fn(&Expr) -> bool,
        value: &'p Expr,
    ) -> Option<(String, Fx)> {
        let ExprKind::Concat(parts) = &value.kind else {
            return None;
        };
        let parts = Self::text_parts(parts, self.cx);
        let (first, rest) = parts.split_first()?;
        if !is_same(first) || rest.iter().any(|e| self.flow.leaves(e)) {
            return None;
        }
        match rest {
            [] => Some((String::new(), Fx::NONE)),
            [one]
                if matches!(self.cx.layouts.get(one.ty).repr, Repr::Str)
                    && single(one).is_none() =>
            {
                let val = self.wanted(one, Want::Lent);
                Some((format!("mos_str_append({slot}, {})", val.text), val.fx))
            }
            _ => {
                let (text, fx) = self.part_list(rest);
                Some((format!("MOS_EXTEND({slot}, {text})"), fx))
            }
        }
    }
}

/// The character that a constant text has, if it is exactly one.
fn single(e: &Expr) -> Option<char> {
    let ExprKind::Const(Const::Str(text)) = &e.kind else {
        return None;
    };
    let mut chars = text.as_str().chars();
    chars.next().filter(|_| chars.next().is_none())
}
