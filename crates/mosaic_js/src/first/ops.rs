//! Operators, and what values become for them.

use std::rc::Rc;

use mosaic_base::Symbol;

use super::run::{Browser, Result, asks, type_error};
use super::value::{Kind, V, int32, number_text};
use crate::js::tree::{Binary, Unary};

impl<'a> Browser<'a> {
    pub fn unary_of(&self, op: Unary, v: &V<'a>) -> Result<'a> {
        if v.is_secret() {
            return self.unary_secret(op, v);
        }
        Ok(match (op, v) {
            (Unary::Neg, V::Big(n)) => V::Big(-n),
            (Unary::BitNot, V::Big(n)) => V::Big(!n),
            (Unary::Not, _) => V::Bool(!self.is_true(v)?),
            (Unary::Neg, _) => V::Num(-self.number(v)?),
            (Unary::Plus, _) => V::Num(self.number(v)?),
            (Unary::BitNot, _) => V::Num(f64::from(!int32(self.number(v)?))),
            (Unary::Typeof, _) => V::str(v.type_name()),
            (Unary::Void | Unary::Delete, _) => V::Undefined,
        })
    }

    pub fn binary(&self, op: Binary, a: &V<'a>, b: &V<'a>) -> Result<'a> {
        if a.is_secret() || b.is_secret() {
            return self.binary_secret(op, a, b);
        }
        if let (V::Big(a), V::Big(b)) = (a, b) {
            return big(op, *a, *b);
        }
        let numbers = || Ok((self.number(a)?, self.number(b)?));
        let whole = |f: fn(i32, i32) -> i32| {
            let (a, b) = numbers()?;
            Ok(V::Num(f64::from(f(int32(a), int32(b)))))
        };
        let compare = |f: fn(std::cmp::Ordering) -> bool| {
            if let (V::Str(a), V::Str(b)) = (a, b) {
                return Ok(V::Bool(f(a.encode_utf16().cmp(b.encode_utf16()))));
            }
            // Bigger numbers than those of a `float` aren't exact any more, but still on the same side of it.
            let side = |v: &V<'a>| match v {
                V::Big(n) => Ok(*n as f64),
                _ => self.number(v),
            };
            Ok(V::Bool(side(a)?.partial_cmp(&side(b)?).is_some_and(f)))
        };
        match op {
            Binary::Add => {
                let is_text = |v: &V| matches!(v, V::Str(_) | V::Obj(_));
                if is_text(a) || is_text(b) {
                    let text = self.text(a)?.to_string() + &self.text(b)?;
                    self.go_through(text.len())?;
                    return Ok(V::str(text));
                }
                numbers().map(|(a, b)| V::Num(a + b))
            }
            Binary::Sub => numbers().map(|(a, b)| V::Num(a - b)),
            Binary::Mul => numbers().map(|(a, b)| V::Num(a * b)),
            Binary::Div => numbers().map(|(a, b)| V::Num(a / b)),
            Binary::Rem => numbers().map(|(a, b)| V::Num(a % b)),
            Binary::Pow => numbers().map(|(a, b)| V::Num(a.powf(b))),
            Binary::BitAnd => whole(|a, b| a & b),
            Binary::BitOr => whole(|a, b| a | b),
            Binary::BitXor => whole(|a, b| a ^ b),
            Binary::Shl => whole(|a, b| a.wrapping_shl(b as u32)),
            Binary::Shr => whole(|a, b| a.wrapping_shr(b as u32)),
            Binary::UShr => {
                let (a, b) = numbers()?;
                let shifted = (int32(a) as u32).wrapping_shr(int32(b) as u32);
                Ok(V::Num(f64::from(shifted)))
            }
            Binary::Eq => Ok(V::Bool(a.is(b))),
            Binary::Ne => Ok(V::Bool(!a.is(b))),
            Binary::LooseEq => self.is_like(a, b).map(V::Bool),
            Binary::LooseNe => self.is_like(a, b).map(|is| V::Bool(!is)),
            Binary::Lt => compare(std::cmp::Ordering::is_lt),
            Binary::Le => compare(std::cmp::Ordering::is_le),
            Binary::Gt => compare(std::cmp::Ordering::is_gt),
            Binary::Ge => compare(std::cmp::Ordering::is_ge),
            Binary::In => {
                let name = self.key(a)?;
                Ok(V::Bool(self.own(b, name)?.is_some()))
            }
            Binary::InstanceOf => {
                let Some(Kind::Global(class)) = b.kind() else {
                    return asks("`instanceof`");
                };
                let class = class.as_str();
                Ok(V::Bool(match a.kind() {
                    None => false,
                    Some(Kind::Error(own)) => *own == class || class == "Error",
                    Some(Kind::List(_)) => class == "Array",
                    Some(Kind::Bytes(..)) => class == "Uint8Array",
                    Some(Kind::Map(_)) => class == "Map",
                    Some(Kind::Set(_)) => class == "Set",
                    Some(Kind::Plain) => false,
                    _ => return asks("`instanceof`"),
                }))
            }
            Binary::And | Binary::Or | Binary::Else => {
                unreachable!("those don't need both sides")
            }
        }
    }

    /// `==`
    fn is_like(&self, a: &V<'a>, b: &V<'a>) -> Result<'a, bool> {
        Ok(match (a, b) {
            _ if a.is_nothing() || b.is_nothing() => a.is_nothing() && b.is_nothing(),
            (V::Str(_), V::Str(_)) | (V::Obj(_), V::Obj(_)) => a.is(b),
            (V::Obj(_), _) | (_, V::Obj(_)) => return asks("whether an object is a number"),
            (V::Big(_), _) | (_, V::Big(_)) => {
                return asks("whether two kinds of numbers are the same");
            }
            _ => self.number(a)? == self.number(b)?,
        })
    }

    // Conversions

    pub fn is_true(&self, v: &V<'a>) -> Result<'a, bool> {
        match v.truth() {
            Some(is_true) => Ok(is_true),
            None => Ok(self.seen(v)?.truth() == Some(true)),
        }
    }

    pub fn number(&self, v: &V<'a>) -> Result<'a, f64> {
        let v = self.seen(v)?;
        match (v.number(), v.kind()) {
            (Some(x), _) => Ok(x),
            (None, Some(Kind::List(list))) => {
                let has_objects = list.borrow().iter().any(|item| matches!(item, V::Obj(_)));
                let text = if has_objects {
                    "NaN".to_owned()
                } else {
                    self.join(&v, ",")?
                };
                Ok(V::str(text).number().unwrap_or(f64::NAN))
            }
            (None, Some(Kind::Plain)) => Ok(f64::NAN),
            _ => asks("an object as a number"),
        }
    }

    pub fn text(&self, v: &V<'a>) -> Result<'a, Rc<str>> {
        Ok(match v {
            V::Undefined => "undefined".into(),
            V::Null => "null".into(),
            V::Bool(b) => b.to_string().into(),
            V::Num(x) => number_text(*x).into(),
            V::Big(n) => n.to_string().into(),
            V::Str(text) => text.clone(),
            V::Obj(o) => match &o.kind {
                Kind::List(_) | Kind::Bytes(..) => self.join(v, ",")?.into(),
                Kind::Regex(text) => text.as_str().into(),
                Kind::Either(..) | Kind::Secret(_) => return self.text(&self.seen(v)?),
                _ => return asks("an object as text"),
            },
        })
    }

    pub fn join(&self, list: &V<'a>, between: &str) -> Result<'a, String> {
        let mut out = String::new();
        for (i, item) in self.items(list)?.iter().enumerate() {
            if i > 0 {
                out.push_str(between);
            }
            if !item.is_nothing() {
                out.push_str(&self.text(item)?);
            }
        }
        Ok(out)
    }

    /// The name of a property.
    pub fn key(&self, v: &V<'a>) -> Result<'a, Symbol> {
        self.text(v).map(|text| Symbol::new(&text))
    }
}

/// An operator for two BigInts.
fn big<'a>(op: Binary, a: i128, b: i128) -> Result<'a> {
    // More than the 128 bits that two numbers of 64 bits can give.
    let some = |n: Option<i128>| {
        n.map_or_else(
            || asks("whole numbers of more than 128 bits"),
            |n| Ok(V::Big(n)),
        )
    };
    let bits = |b: i128| u32::try_from(b).ok().filter(|b| *b < 128);
    match op {
        Binary::Add => some(a.checked_add(b)),
        Binary::Sub => some(a.checked_sub(b)),
        Binary::Mul => some(a.checked_mul(b)),
        Binary::Div | Binary::Rem if b == 0 => type_error("division by zero"),
        Binary::Div => some(a.checked_div(b)),
        Binary::Rem => some(a.checked_rem(b)),
        Binary::Pow => some(u32::try_from(b).ok().and_then(|b| a.checked_pow(b))),
        Binary::BitAnd => Ok(V::Big(a & b)),
        Binary::BitOr => Ok(V::Big(a | b)),
        Binary::BitXor => Ok(V::Big(a ^ b)),
        Binary::Shl => {
            some(bits(b).and_then(|b| a.checked_mul(1i128.checked_shl(b).filter(|n| *n > 0)?)))
        }
        Binary::Shr => some(bits(b).map(|b| a >> b)),
        Binary::Eq | Binary::LooseEq => Ok(V::Bool(a == b)),
        Binary::Ne | Binary::LooseNe => Ok(V::Bool(a != b)),
        Binary::Lt => Ok(V::Bool(a < b)),
        Binary::Le => Ok(V::Bool(a <= b)),
        Binary::Gt => Ok(V::Bool(a > b)),
        Binary::Ge => Ok(V::Bool(a >= b)),
        Binary::UShr
        | Binary::In
        | Binary::InstanceOf
        | Binary::And
        | Binary::Or
        | Binary::Else => type_error("BigInts don't have this operator"),
    }
}
