//! Computes the constants of C: the values of enums, lengths of arrays, and what macros stand for.

use super::lexer::{Kind, Token};

/// A constant.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Value {
    /// A whole number, and whether its type has no sign and how many bits it has at least: 32 or 64.
    Int {
        value: i128,
        is_unsigned: bool,
        bits: u32,
    },
    /// A number with a fraction.
    Float(f64),
    /// A text without its quotes. Escapes such as `\\n` stay.
    Text(String),
}

/// Computes an expression. `known` gives the value of a name. `None` if there is something else in it, such as a cast or
/// a call. All tokens have to belong to it.
pub(super) fn compute(tokens: &[Token<'_>], known: &dyn Fn(&str) -> Option<i128>) -> Option<Value> {
    // `"a" "b"`
    if !tokens.is_empty()
        && tokens
            .iter()
            .all(|t| t.kind == Kind::Text && t.text.starts_with('"'))
    {
        let parts = tokens.iter().map(|t| t.text.trim_matches('"'));
        return Some(Value::Text(parts.collect()));
    }
    let mut reader = Reader {
        tokens,
        known,
        at: 0,
        depth: 0,
    };
    let value = reader.binary(0)?;
    (reader.at == tokens.len()).then_some(value)
}

struct Reader<'t, 'a> {
    tokens: &'t [Token<'a>],
    known: &'t dyn Fn(&str) -> Option<i128>,
    at: usize,
    depth: u32,
}

/// The operators with two sides, weakest first.
const BINARY: &[&[&str]] = &[
    &["||"],
    &["&&"],
    &["|"],
    &["^"],
    &["&"],
    &["==", "!="],
    &["<", ">", "<=", ">="],
    &["<<", ">>"],
    &["+", "-"],
    &["*", "/", "%"],
];

impl Reader<'_, '_> {
    fn eat(&mut self, sign: &str) -> bool {
        let is_it = self.tokens.get(self.at).is_some_and(|t| t.text == sign);
        self.at += usize::from(is_it);
        is_it
    }

    fn binary(&mut self, level: usize) -> Option<Value> {
        let Some(signs) = BINARY.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(sign) = signs.iter().find(|sign| self.eat(sign)) {
            let right = self.binary(level + 1)?;
            left = apply(sign, &left, &right)?;
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Value> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let value = self.operand();
        self.depth -= 1;
        value
    }

    fn operand(&mut self) -> Option<Value> {
        if self.eat("(") {
            let value = self.binary(0)?;
            return self.eat(")").then_some(value);
        }
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("-") {
            return Some(match self.unary()? {
                Value::Int {
                    value,
                    is_unsigned,
                    bits,
                } => int(-value, is_unsigned, bits),
                Value::Float(value) => Value::Float(-value),
                Value::Text(_) => return None,
            });
        }
        if self.eat("~") {
            let Value::Int {
                value,
                is_unsigned,
                bits,
            } = self.unary()?
            else {
                return None;
            };
            return Some(int(!value, is_unsigned, bits));
        }
        if self.eat("!") {
            let Value::Int { value, .. } = self.unary()? else {
                return None;
            };
            return Some(int(i128::from(value == 0), false, 32));
        }
        let token = self.tokens.get(self.at)?;
        self.at += 1;
        match token.kind {
            Kind::Number => number(token.text),
            Kind::Char => character(token.text).map(|c| int(c, false, 32)),
            Kind::Word => (self.known)(token.text).map(|value| int(value, false, 32)),
            Kind::Text | Kind::Sign => None,
        }
    }
}

/// A whole number that wraps like in C. One that is too large for 32 bits has 64.
fn int(value: i128, is_unsigned: bool, bits: u32) -> Value {
    let bits = if is_unsigned || i32::try_from(value).is_ok() {
        bits
    } else {
        64
    };
    let value = match (is_unsigned, bits) {
        (true, 32) => i128::from(value as u32),
        (true, _) => i128::from(value as u64),
        (false, _) => i128::from(value as i64),
    };
    Value::Int {
        value,
        is_unsigned,
        bits,
    }
}

fn apply(sign: &str, left: &Value, right: &Value) -> Option<Value> {
    let (
        Value::Int {
            value: a,
            is_unsigned,
            bits,
        },
        Value::Int {
            value: b,
            is_unsigned: other,
            bits: more,
        },
    ) = (left, right)
    else {
        let number = |value: &Value| match value {
            Value::Int { value, .. } => Some(*value as f64),
            Value::Float(value) => Some(*value),
            Value::Text(_) => None,
        };
        let (a, b) = (number(left)?, number(right)?);
        return Some(Value::Float(match sign {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            _ => return None,
        }));
    };
    let (a, b) = (*a, *b);
    let shift = u32::try_from(b).ok().filter(|b| *b < 64);
    let value = match sign {
        "||" => i128::from(a != 0 || b != 0),
        "&&" => i128::from(a != 0 && b != 0),
        "==" => i128::from(a == b),
        "!=" => i128::from(a != b),
        "<" => i128::from(a < b),
        ">" => i128::from(a > b),
        "<=" => i128::from(a <= b),
        ">=" => i128::from(a >= b),
        "|" => a | b,
        "^" => a ^ b,
        "&" => a & b,
        "<<" => a.checked_mul(1 << shift?)?,
        ">>" => a >> shift?,
        "+" => a + b,
        "-" => a - b,
        "*" => a.checked_mul(b)?,
        "/" => a.checked_div(b)?,
        _ => a.checked_rem(b)?,
    };
    // The type of a shift is that of its left side.
    let (is_unsigned, bits) = match sign {
        "<<" | ">>" => (*is_unsigned, *bits),
        _ => (*is_unsigned || *other, *bits.max(more)),
    };
    Some(int(value, is_unsigned, bits))
}

/// `0x1fUL`, `017`, `1.5f`
fn number(text: &str) -> Option<Value> {
    let lower = text.to_ascii_lowercase();
    let (digits, base) = match lower.strip_prefix("0x") {
        Some(rest) => (rest, 16),
        None => match lower.strip_prefix("0b") {
            Some(rest) => (rest, 2),
            None => (lower.as_str(), if lower.starts_with('0') { 8 } else { 10 }),
        },
    };
    let whole = digits.trim_end_matches(['u', 'l']);
    if let Ok(value) = u64::from_str_radix(whole, base) {
        let suffix = &digits[whole.len()..];
        // `long` has 64 bits on most systems. A number that fits into 32 doesn't need them.
        let is_large = suffix.contains("ll")
            || if suffix.contains('u') {
                u32::try_from(value).is_err()
            } else {
                i32::try_from(value).is_err()
            };
        let is_hex_unsigned =
            base != 10 && i32::try_from(value).is_err() && u32::try_from(value).is_ok();
        return Some(int(
            i128::from(value),
            suffix.contains('u') || is_hex_unsigned || i64::try_from(value).is_err(),
            if is_large && !is_hex_unsigned { 64 } else { 32 },
        ));
    }
    if base == 16 {
        return None;
    }
    lower
        .trim_end_matches(['f', 'l'])
        .parse()
        .ok()
        .map(Value::Float)
}

/// `'a'`, `'\n'`, `'\x1b'`
fn character(text: &str) -> Option<i128> {
    let inside = text.strip_prefix('\'')?.strip_suffix('\'')?;
    let Some(escape) = inside.strip_prefix('\\') else {
        let mut chars = inside.chars();
        let c = chars.next()?;
        return (chars.next().is_none() && c.is_ascii()).then_some(i128::from(u32::from(c)));
    };
    Some(match escape {
        "n" => 10,
        "t" => 9,
        "r" => 13,
        "a" => 7,
        "b" => 8,
        "v" => 11,
        "f" => 12,
        "e" => 27,
        "'" => 39,
        "\"" => 34,
        "\\" => 92,
        "?" => 63,
        _ => match escape.strip_prefix('x') {
            Some(hex) => i128::from(u8::from_str_radix(hex, 16).ok()?),
            None => i128::from(u8::from_str_radix(escape, 8).ok()?),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::lexer::Tokens;
    use super::*;

    fn value(text: &str) -> String {
        let read = Tokens::read(text);
        match compute(&read.tokens, &|name| (name == "A").then_some(7)) {
            Some(Value::Int {
                value,
                is_unsigned,
                bits,
            }) => {
                format!("{value}{}{bits}", if is_unsigned { "u" } else { "i" })
            }
            Some(Value::Float(value)) => format!("{value}f"),
            Some(Value::Text(text)) => format!("\"{text}\""),
            None => "?".into(),
        }
    }

    #[test]
    fn values() {
        for (text, wanted) in [
            ("0", "0i32"),
            ("(1 << 3) | A", "15i32"),
            ("-1", "-1i32"),
            ("~0u", "4294967295u32"),
            ("0x80000000", "2147483648u32"),
            ("2147483648", "2147483648i64"),
            ("0xFFFFFFFFFFFFFFFF", "18446744073709551615u64"),
            ("017", "15i32"),
            ("10 - 4 - 3", "3i32"),
            ("1 + 2 * 3 == 7 && !0", "1i32"),
            ("'a'", "97i32"),
            ("'\\x1b' + '\\0'", "27i32"),
            ("1.5f", "1.5f"),
            ("-1e3 * 2", "-2000f"),
            ("0b101", "5i32"),
            ("5 / 0", "?"),
            ("1 << 99", "?"),
            ("\"a\" \"\\n\"", "\"a\\n\""),
            ("(int)1", "?"),
            ("f(1)", "?"),
            ("1 +", "?"),
            ("", "?"),
            ("B", "?"),
            ("L\"a\"", "?"),
        ] {
            assert_eq!(value(text), wanted, "{text}");
        }
    }
}
