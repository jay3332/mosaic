//! Values, as the chapter on types says, and their text.

use std::cmp::Ordering;
use std::fmt::Write;
use std::rc::Rc;

use crate::ast::{Dim, Id, IntKind, Lambda, Type};

/// A value of a running program.
#[derive(Clone, Debug)]
#[allow(missing_docs)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(IntKind, i128),
    Float(f64),
    Float32(f32),
    Dim(Dim, f64),
    Bytes(i64),
    Char(char),
    Str(Rc<str>),
    /// `0xrrggbbaa`.
    Color(u32),
    None,
    Some(Rc<Value>),
    List(Rc<Vec<Value>>),
    Set(Rc<Vec<Value>>),
    Map(Rc<Vec<(Value, Value)>>),
    Tuple(Rc<Vec<Value>>),
    /// The type and the fields.
    Struct(usize, Rc<Vec<Value>>),
    /// The type, the case and its payload.
    Enum(usize, usize, Rc<Vec<Value>>),
    Func(Rc<FuncValue>),
    /// A task, by its number.
    Task(usize),
    /// An instance of a service, by its number.
    Service(usize),
}

/// A function value.
#[derive(Clone, Debug)]
pub enum FuncValue {
    /// A lambda, with what it has captured, the types for type parameters, and the instance around
    /// it.
    Lambda {
        /// Its text.
        code: Rc<Lambda>,
        /// Names and their values.
        captured: Vec<(Id, Value)>,
        /// Type parameters and their types.
        types: Vec<(Id, Type)>,
        /// The component or service around it.
        this: Option<usize>,
        /// The block of a view around it. Its names aren't captured: they are cells.
        block: Option<usize>,
    },
    /// A function of the module, or of a component with its instance.
    Named(usize, Option<usize>),
}

impl Value {
    /// An `int`.
    pub fn int(value: impl Into<i128>) -> Self {
        Self::Int(IntKind::Int, value.into())
    }

    /// A text.
    pub fn text(value: &str) -> Self {
        Self::Str(value.into())
    }

    /// A list.
    pub fn list(items: Vec<Self>) -> Self {
        Self::List(Rc::new(items))
    }

    /// An optional.
    pub fn optional(value: Option<Self>) -> Self {
        value.map_or(Self::None, |v| Self::Some(Rc::new(v)))
    }

    /// The number of an integer.
    pub fn as_int(&self) -> i128 {
        match self {
            Self::Int(_, n) => *n,
            _ => panic!("{self:?} is not an integer"),
        }
    }

    /// The number of a value that fits `float`.
    pub fn as_float(&self) -> f64 {
        match self {
            Self::Int(_, n) => *n as f64,
            Self::Float(x) | Self::Dim(_, x) => *x,
            Self::Float32(x) => f64::from(*x),
            Self::Bytes(n) => *n as f64,
            _ => panic!("{self:?} is not a number"),
        }
    }

    /// A `bool`.
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            _ => panic!("{self:?} is not a bool"),
        }
    }

    /// A text.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s,
            _ => panic!("{self:?} is not a text"),
        }
    }

    /// The items of a list or set.
    pub fn items(&self) -> &Rc<Vec<Self>> {
        match self {
            Self::List(items) | Self::Set(items) => items,
            _ => panic!("{self:?} is not a list"),
        }
    }

    /// The entries of a map.
    pub fn entries(&self) -> &Rc<Vec<(Self, Self)>> {
        match self {
            Self::Map(entries) => entries,
            _ => panic!("{self:?} is not a map"),
        }
    }

    /// `a == b`.
    pub fn equals(&self, other: &Self) -> bool {
        self.same(other, &|a, b| a == b, false)
    }

    /// Whether two values are the same key.
    pub fn same_key(&self, other: &Self) -> bool {
        self.same(other, &|a, b| a == b || a.is_nan() && b.is_nan(), false)
    }

    /// Whether nothing can tell two values apart, so that a change from one to the other isn't one.
    pub fn is_identical(&self, other: &Self) -> bool {
        self.same(
            other,
            &|a, b| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
            true,
        )
    }

    fn same(&self, other: &Self, number: &dyn Fn(f64, f64) -> bool, ordered: bool) -> bool {
        let all = |a: &[Self], b: &[Self]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b, number, ordered))
        };
        let key = |a: &Self, b: &Self| {
            if ordered {
                a.is_identical(b)
            } else {
                a.same_key(b)
            }
        };
        match (self, other) {
            (Self::Unit, Self::Unit) | (Self::None, Self::None) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(_, a), Self::Int(_, b)) => a == b,
            (Self::Float(a), Self::Float(b)) | (Self::Dim(_, a), Self::Dim(_, b)) => number(*a, *b),
            (Self::Dim(_, a), Self::Float(b)) | (Self::Float(a), Self::Dim(_, b)) => number(*a, *b),
            (Self::Float32(a), Self::Float32(b)) => number((*a).into(), (*b).into()),
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::Char(a), Self::Char(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::Some(a), Self::Some(b)) => a.same(b, number, ordered),
            (Self::List(a), Self::List(b)) | (Self::Tuple(a), Self::Tuple(b)) => all(a, b),
            (Self::Struct(_, a), Self::Struct(_, b)) => all(a, b),
            (Self::Enum(_, c, a), Self::Enum(_, d, b)) => c == d && all(a, b),
            (Self::Set(a), Self::Set(b)) if ordered => all(a, b),
            (Self::Set(a), Self::Set(b)) => {
                a.len() == b.len() && a.iter().all(|a| b.iter().any(|b| key(a, b)))
            }
            (Self::Map(a), Self::Map(b)) if ordered => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(a, b)| key(&a.0, &b.0) && a.1.same(&b.1, number, ordered))
            }
            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len()
                    && a.iter().all(|a| {
                        b.iter()
                            .any(|b| key(&a.0, &b.0) && a.1.same(&b.1, number, ordered))
                    })
            }
            (Self::Task(a), Self::Task(b)) | (Self::Service(a), Self::Service(b)) => a == b,
            _ => false,
        }
    }

    /// `compare` of the types that have it by themselves. NaN is above everything else.
    pub fn compare(&self, other: &Self) -> Option<Ordering> {
        Some(match (self, other) {
            (Self::Int(_, a), Self::Int(_, b)) => a.cmp(b),
            (Self::Bytes(a), Self::Bytes(b)) => a.cmp(b),
            (Self::Bool(a), Self::Bool(b)) => a.cmp(b),
            (Self::Char(a), Self::Char(b)) => a.cmp(b),
            (Self::Str(a), Self::Str(b)) => a.chars().cmp(b.chars()),
            (
                Self::Float(_) | Self::Float32(_) | Self::Dim(..),
                Self::Float(_) | Self::Float32(_) | Self::Dim(..),
            ) => {
                let (a, b) = (self.as_float(), other.as_float());
                a.partial_cmp(&b)
                    .unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
            }
            _ => return None,
        })
    }

    /// The text of a value in an interpolation, if its type has one by itself.
    pub fn describe(&self) -> Option<String> {
        Some(match self {
            Self::Bool(b) => b.to_string(),
            Self::Int(_, n) => n.to_string(),
            Self::Float(x) => float_text(*x),
            Self::Float32(x) => float32_text(*x),
            Self::Dim(Dim::Ratio, x) => format!("{}%", shifted_text(*x, 2)),
            Self::Dim(dim, x) => {
                let unit = match dim {
                    Dim::Px => "px",
                    Dim::Fr => "fr",
                    Dim::Deg => "deg",
                    Dim::Time | Dim::Ratio => "ms",
                };
                format!("{}{unit}", float_text(*x))
            }
            Self::Bytes(n) => format!("{n}b"),
            Self::Char(c) => c.to_string(),
            Self::Str(s) => s.to_string(),
            _ => return None,
        })
    }
}

/// The digits of a number without `.`, and the position of the `.` in them. `shortest` is a text that identifies it.
fn digits(x: f64, shortest: &str) -> (String, i32) {
    let parts = |text: String| {
        let (digits, exponent) = text.split_once('e').expect("`{:e}` writes an exponent");
        let exponent: i32 = exponent.parse().expect("the exponent is a number");
        (digits.replace('.', ""), exponent + 1)
    };
    let (mut digits, point) = parts(shortest.trim_start_matches('-').to_string());
    // The specification doesn't say what happens if two texts are equally near. All parts of Mosaic
    // take the even digit, as JavaScript does, and Rust the larger one.
    let last = digits.pop().expect("there is a digit");
    let (exact, at) = parts(format!("{:.800e}", x.abs()));
    let is_half = at == point
        && exact.starts_with(&digits)
        && exact[digits.len() + 1..].starts_with('5')
        && exact[digits.len() + 2..].bytes().all(|d| d == b'0');
    let below = exact.as_bytes()[digits.len()];
    digits.push(if is_half && below % 2 == 0 {
        char::from(below)
    } else {
        last
    });
    let text = format!("0.{digits}e{point}");
    debug_assert!(
        text.parse() == Ok(x.abs()) || text.parse() == Ok(x.abs() as f32),
        "{digits}"
    );
    (digits, point)
}

/// The text of a `float`.
pub fn float_text(x: f64) -> String {
    shifted_text(x, 0)
}

/// The text of a `float32`, with the digits that identify it among those.
fn float32_text(x: f32) -> String {
    let text = text_of(x.into(), &format!("{x:e}"), 0);
    debug_assert!(x.is_nan() || text.parse() == Ok(x), "{text}");
    text
}

/// The text of a `float` whose `.` is moved to the right by some places.
fn shifted_text(x: f64, by: i32) -> String {
    text_of(x, &format!("{x:e}"), by)
}

fn text_of(x: f64, shortest: &str, by: i32) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x == 0.0 {
        return "0".into();
    }
    let (digits, point) = digits(x, shortest);
    let n = point + by;
    let count = digits.len() as i32;
    let mut out = String::new();
    if x < 0.0 {
        out.push('-');
    }
    if count <= n && n <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (n - count) as usize));
    } else if 0 < n && n <= 21 {
        let _ = write!(out, "{}.{}", &digits[..n as usize], &digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', -n as usize));
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if count > 1 {
            let _ = write!(out, ".{}", &digits[1..]);
        }
        let _ = write!(out, "e{}{}", if n > 0 { '+' } else { '-' }, (n - 1).abs());
    }
    out
}

/// `x.fixed(d)`: the exact value with `d` decimals, halves away from zero.
pub fn fixed(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return float_text(x);
    }
    // A float has at most 1074 decimals, so this is exact.
    let exact = format!("{:.1100}", x.abs());
    let (whole, rest) = exact.split_once('.').expect("there are decimals");
    let mut all: Vec<u8> = whole.bytes().chain(rest.bytes().take(decimals)).collect();
    if rest.as_bytes()[decimals] >= b'5' {
        let mut at = all.len();
        loop {
            if at == 0 {
                all.insert(0, b'1');
                break;
            }
            at -= 1;
            if all[at] == b'9' {
                all[at] = b'0';
            } else {
                all[at] += 1;
                break;
            }
        }
    }
    let mut out = String::from_utf8(all).expect("these are digits");
    let is_zero = out.bytes().all(|b| b == b'0');
    if decimals > 0 {
        out.insert(out.len() - decimals, '.');
    }
    if x < 0.0 && !is_zero {
        format!("-{out}")
    } else {
        out
    }
}

/// The text of a color: `#rrggbb`, and two more digits if it isn't opaque.
pub fn color_text(color: u32) -> String {
    if color & 0xff == 0xff {
        format!("#{:06x}", color >> 8)
    } else {
        format!("#{color:08x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_the_text_of_the_specification() {
        for (x, text) in [
            (1200.0, "1200"),
            (12.5, "12.5"),
            (0.05, "0.05"),
            (1.5e21, "1.5e+21"),
            (1e-7, "1e-7"),
            (1e21, "1e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (-0.0, "0"),
            (0.000001, "0.000001"),
            (f64::from(0.1f32), "0.10000000149011612"),
            (5e-324, "5e-324"),
            // In the middle of two texts, as in JavaScript.
            (-692.0 - 5461.0 / 16384.0, "-692.3333129882812"),
            (692.0 + 5463.0 / 16384.0, "692.3334350585938"),
            (2.747_474_670_410_156_3, "2.7474746704101562"),
            (900_719_925_474_099.3, "900719925474099.2"),
            (-0.5, "-0.5"),
        ] {
            assert_eq!(float_text(x), text);
        }
        for (x, text) in [
            (0.1, "0.1"),
            (-3.144_531_3, "-3.1445312"),
            (3.144_531_7, "3.1445317"),
            (f32::MAX, "3.4028235e+38"),
        ] {
            assert_eq!(Value::Float32(x).describe().unwrap(), text);
        }
        assert_eq!(Value::Dim(Dim::Ratio, 0.07).describe().unwrap(), "7%");
        assert_eq!(Value::Dim(Dim::Time, 1500.0).describe().unwrap(), "1500ms");
        assert_eq!(fixed(0.125, 2), "0.13");
        assert_eq!(fixed(-0.004, 2), "0.00");
        assert_eq!(fixed(999.995, 1), "1000.0");
        assert_eq!(fixed(2.5, 0), "3");
    }
}
