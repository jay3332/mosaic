//! Calls, and functions that every backend has its own version of.

use mosaic_ir::{Expr, FuncBody, FuncId, IntTy, intrinsics};

use super::What;
use super::body::{Body, Known, Val};
use super::expr::with_all_digits;
use crate::shape::Shape;

/// Functions of the standard library that are written for 64 bits. Graphics cards have their own. The optimizer leaves them alone, by
/// [`intrinsics::ON_CARDS`].
const NATIVE: &[(&str, &str)] = &[
    ("float.sin", "mo_sin"),
    ("float.cos", "mo_cos"),
    ("float.tan", "mo_tan"),
    ("float.exp", "mo_exp"),
    ("float.ln", "mo_ln"),
    ("float.log2", "mo_log2"),
    ("float.log10", "mo_log10"),
    ("float.pow", "mo_pow"),
    ("float.cbrt", "mo_cbrt"),
    ("float.hypot", "mo_hypot"),
    ("float.multiply_add", "mo_multiply_add"),
    ("float32.sin", "mo_sin"),
    ("float32.exp", "mo_exp"),
    ("float32.pow", "mo_pow"),
    ("float32.multiply_add", "mo_multiply_add_float32"),
];

/// What CUDA has instead: functions of `float32` that are exact, and more of the card's own, which are faster and closer than what the library
/// computes with 32 bits. Nothing in the library's functions can stop: otherwise the places where a run can stop would have other numbers than
/// in other languages.
const NATIVE_CUDA: &[(&str, &str)] = &[
    ("float32.sin", "mo_sin_float32"),
    ("float32.exp", "mo_exp_float32"),
    ("float32.pow", "mo_pow_float32"),
    ("float.asin", "mo_asin"),
    ("float.acos", "mo_acos"),
    ("float.atan", "mo_atan"),
    ("float.atan2", "mo_atan2"),
];

/// Intrinsics that are one call of a helper.
const HELPERS: &[(&str, &str, Shape)] = &[
    ("float.sqrt", "native_sqrt", Shape::Float),
    ("float.floored", "native_floor", Shape::Float),
    ("color.from_channels", "mo_from_channels", Shape::Color),
    ("color.lightness", "mo_lightness", Shape::Float),
    ("color.chroma", "mo_chroma", Shape::Float),
    ("color.hue", "mo_hue", Shape::Float),
    ("color.contrast", "mo_contrast", Shape::Float),
    ("color.covered", "mo_covered", Shape::Color),
    ("color.mix", "mo_mix", Shape::Color),
    ("oklch", "mo_oklch", Shape::Color),
];

fn call_text(name: &str, args: &[Val]) -> String {
    let args: Vec<_> = args.iter().map(|a| a.text.as_str()).collect();
    format!("{name}({})", args.join(", "))
}

impl<'a> Body<'a, '_> {
    pub fn call(&mut self, func: FuncId, args: &'a [Expr]) -> Val {
        if let (FuncBody::Intrinsic(name), [message]) = (&self.cx.program.funcs[func].body, args)
            && name.as_str() == "panic"
        {
            return self.panic(message);
        }
        let mut args = self.operands(&args.iter().collect::<Vec<_>>());
        let span = self.span;
        if !Body::can_call(self.cx, func, span) {
            return Val::error();
        }
        if let Some(bad) = args.iter().find(|a| !a.is_there()) {
            return bad.clone();
        }
        let program = self.cx.program;
        let decl = &program.funcs[func];
        let func = match decl.body {
            FuncBody::Kernel(kernel) => program.kernels[kernel].reference,
            _ => func,
        };
        let own = if self.cx.has_own { NATIVE_CUDA } else { &[] };
        let mut natives = own.iter().chain(NATIVE);
        if let Some((_, native)) = natives.find(|(name, _)| *name == decl.name.as_str())
            && intrinsics::is_from_library(decl)
            && args.iter().all(|a| a.shape == Shape::Float)
        {
            // The exponent is a `float`, which has more digits on the processor.
            if *native == "mo_pow_float32"
                && let Some(Known::Float(exponent)) = args[1].known
            {
                args[1] = with_all_digits(exponent);
            }
            let all: Vec<_> = args.iter().collect();
            return Val::of(call_text(native, &args), Shape::Float, &all);
        }
        if let FuncBody::Intrinsic(name) = decl.body {
            return self.intrinsic(name.as_str(), args);
        }
        let shapes = args.iter().map(|a| a.shape).collect();
        match self.cx.instance(What::Func(func), shapes, span) {
            Some(made) => self.call_made(&made, args),
            None => Val::error(),
        }
    }

    /// `wrapping_add` and the others like it. Numbers with less than 32 bits are an `int` in a shader.
    fn fitting(&mut self, name: &str, a: &Val, b: &Val) -> Val {
        let Shape::Int(ty) = a.shape else {
            return Val::error();
        };
        let is_product = name.ends_with("_mul");
        let (symbol, args) = match name.rsplit('_').next() {
            Some("add") => ("+", [a.clone(), b.clone()]),
            Some("sub") => ("-", [a.clone(), b.clone()]),
            _ => ("*", self.factors(a, b)),
        };
        let [a, b] = &args;
        let of = |text: String| Val {
            is_data: is_product && a.is_data && b.is_data,
            ..Val::of(text, a.shape, &[a, b])
        };
        match (ty, name.starts_with("wrapping")) {
            (IntTy::I32, _) => of(call_text(&format!("mo_{name}"), &args)),
            (IntTy::U32, true) => of(format!("({} {symbol} {})", a.text, b.text)),
            (IntTy::U32, false) => of(call_text(&format!("mo_{name}_uint"), &args)),
            // The upper bits don't count.
            (_, true) => {
                let value = of(call_text(&format!("mo_{name}"), &args));
                self.wrapped(value, ty)
            }
            (_, false) => {
                let (least, most) = ty.range();
                of(format!(
                    "mo_clamp(({} {symbol} {}), {least}, {most})",
                    a.text, b.text
                ))
            }
        }
    }

    fn intrinsic(&mut self, name: &str, args: Vec<Val>) -> Val {
        let name = intrinsics::normalized(name);
        let all: Vec<_> = args.iter().collect();
        if let Some((_, helper, shape)) = HELPERS.iter().find(|(n, ..)| *n == name) {
            return Val::of(call_text(helper, &args), *shape, &all);
        }
        const INT: Shape = Shape::Int(IntTy::I32);
        match (name.as_str(), &args[..]) {
            ("float.to_float32", [x]) => x.clone(),
            ("float.round" | "float.floor" | "float.ceil" | "float.truncate", [x]) => {
                let helper = match name.as_str() {
                    "float.round" => "mo_rounded",
                    "float.floor" => "native_floor",
                    "float.ceil" => "mo_ceiling",
                    _ => "native_trunc",
                };
                let site = self.site(None);
                let text = format!("mo_whole(RUN, {helper}({}), {site})", x.text);
                self.pin(Val::new(text, INT))
            }
            (
                "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "saturating_add"
                | "saturating_sub",
                [a, b],
            ) => self.fitting(&name, a, b),
            ("uint8.clamped", [x]) => {
                Val::of(format!("mo_clamp({}, 0, 255)", x.text), Shape::Int(IntTy::U8), &all)
            }
            ("color.red" | "color.green" | "color.blue" | "color.alpha", [color]) => {
                let by = match name.as_str() {
                    "color.red" => 24,
                    "color.green" => 16,
                    "color.blue" => 8,
                    _ => 0,
                };
                Val {
                    is_data: color.is_data,
                    ..Val::of(format!("int(({} >> {by}u) & 255u)", color.text), INT, &all)
                }
            }
            ("layer.at", [_, at]) => {
                let fields: Vec<_> = (0..2)
                    .filter_map(|i| Some(self.cx.shapes.field(at.shape, i)?.0.to_owned()))
                    .collect();
                let [x, y] = &fields[..] else {
                    return Val::error();
                };
                let text = format!("mo_behind(RUN, {0}.{x}, {0}.{y})", at.text);
                self.pin(Val::new(text, Shape::Color))
            }
            ("image.at", [picture, x, y, smooth]) => {
                let args = [picture, x, y, smooth].map(|arg| arg.text.as_str());
                let text = format!("mo_picture(RUN, {})", args.join(", "));
                self.pin(Val::new(text, Shape::Color))
            }
            ("image.value", [picture, x, y, smooth]) => {
                let args = [picture, x, y, smooth].map(|arg| arg.text.as_str());
                let text = format!("mo_value(RUN, {})", args.join(", "));
                self.pin(Val::new(text, Shape::Float))
            }
            ("list.at", [list, position]) => self.item(list.clone(), position),
            ("list.count", [list]) if let Shape::Buffer(number) = list.shape => {
                Val::new(format!("int(run.mo_n{number})"), INT)
            }
            ("list.count", [list]) => match self.cx.shapes.as_list(list.shape) {
                Some((_, count)) => super::expr::int(count.into(), IntTy::I32),
                None => Val::error(),
            },
            ("list.filled", [count, item]) => {
                let span = self.span;
                if self.cx.is_no_part(item.shape, span) {
                    return Val::error();
                }
                match count.known {
                    Some(Known::Int(count @ 0..=65_536)) => {
                        let shape = self.cx.shapes.list(item.shape, count as u32);
                        let name = self.cx.shapes.name(shape);
                        let text = format!("make_{name}({})", self.given(item));
                        self.pin(Val::new(text, shape))
                    }
                    _ => self.unsupported(
                        "a list whose number of items isn't a constant",
                        "It has no memory that grows, and only a little that doesn't.",
                    ),
                }
            }
            _ if name.starts_with("list.") => self.unsupported(
                &format!("`{name}`"),
                "It has no memory that grows, so a list there always keeps its number of items.",
            ),
            _ if name.starts_with("lanes.") => self.unsupported(
                &format!("`{name}`"),
                "Lanes belong to the processor. A graphics card runs the `reference` of a kernel.",
            ),
            _ => self.unsupported(
                &format!("`{name}`"),
                "Shaders have numbers, `bool`, `Color`, structs and tuples of these, and lists of a fixed length.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{NATIVE, NATIVE_CUDA, intrinsics};

    #[test]
    fn the_optimizer_knows_the_same_functions() {
        let here = NATIVE.iter().chain(NATIVE_CUDA).map(|(name, _)| *name);
        assert_eq!(
            here.collect::<BTreeSet<_>>(),
            BTreeSet::from(intrinsics::ON_CARDS)
        );
    }
}
