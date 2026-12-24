//! Computes the constants of C: the values of enums, lengths of arrays, and what macros stand for.

use super::lexer::{Kind as Token, Token as Found};
use super::tree::{Header, Kind, Sizes, Ty};
use super::words::Specifier;

/// How deep parentheses can be.
const DEPTH: u32 = 100;

/// A constant.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Value<'a> {
    /// A whole number of at least 32 bits, as C computes with all smaller ones as `int`.
    Int {
        value: i128,
        bits: u32,
        is_unsigned: bool,
    },
    /// A number with a fraction.
    Float(f64),
    /// A text without its quotes, as it is written: with escapes such as `\\n`, and `""` between its parts.
    Text(String),
    /// A number that is said to be a pointer: `((sqlite3_destructor_type)-1)`.
    Pointer { ty: Ty<'a>, value: i128 },
}

/// Computes an expression as the compiler does. `None` if there is something else in it, such as a call. All tokens have
/// to belong to it.
pub(super) fn compute<'a>(tokens: &[Found<'a>], header: &Header<'a>) -> Option<Value<'a>> {
    // Most are only a number.
    if let [only] = tokens
        && only.kind == Token::Number
    {
        return number(only.text, header.sizes);
    }
    let mut reader = Reader {
        tokens,
        header,
        at: 0,
        depth: 0,
    };
    let value = reader.choice()?;
    (reader.at == tokens.len()).then_some(value)
}

struct Reader<'t, 'a> {
    tokens: &'t [Found<'a>],
    header: &'t Header<'a>,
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

impl<'a> Reader<'_, 'a> {
    fn eat(&mut self, sign: &str) -> bool {
        let is_it = self.tokens.get(self.at).is_some_and(|t| t.text == sign);
        self.at += usize::from(is_it);
        is_it
    }

    /// `a ? b : c`
    fn choice(&mut self) -> Option<Value<'a>> {
        self.depth += 1;
        if self.depth > DEPTH {
            return None;
        }
        let mut value = self.binary(0)?;
        if self.eat("?") {
            let yes = self.choice()?;
            if !self.eat(":") {
                return None;
            }
            let no = self.choice()?;
            // Both sides decide the type.
            value = match (is_true(&value)?, yes, no) {
                (is_yes, yes @ Value::Int { .. }, no @ Value::Int { .. }) => {
                    let (yes, no, bits, is_unsigned) = common(&yes, &no)?;
                    int(if is_yes { yes } else { no }, bits, is_unsigned)
                }
                (true, yes, _) => yes,
                (false, _, no) => no,
            };
        }
        self.depth -= 1;
        Some(value)
    }

    fn binary(&mut self, level: usize) -> Option<Value<'a>> {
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

    fn unary(&mut self) -> Option<Value<'a>> {
        self.depth += 1;
        if self.depth > DEPTH {
            return None;
        }
        let value = self.operand();
        self.depth -= 1;
        value
    }

    fn operand(&mut self) -> Option<Value<'a>> {
        if self.eat("(") {
            let start = self.at;
            if let Some(ty) = self.ty()
                && self.eat(")")
            {
                let value = self.unary()?;
                return self.cast(ty, value);
            }
            self.at = start;
            let value = self.choice()?;
            return self.eat(")").then_some(value);
        }
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("-") {
            return Some(match self.unary()? {
                Value::Int {
                    value,
                    bits,
                    is_unsigned,
                } => int(-value, bits, is_unsigned),
                Value::Float(value) => Value::Float(-value),
                Value::Text(_) | Value::Pointer { .. } => return None,
            });
        }
        if self.eat("~") {
            let Value::Int {
                value,
                bits,
                is_unsigned,
            } = self.unary()?
            else {
                return None;
            };
            return Some(int(!value, bits, is_unsigned));
        }
        if self.eat("!") {
            let value = is_true(&self.unary()?)?;
            return Some(int(i128::from(!value), 32, false));
        }
        if self.eat("sizeof") || self.eat("_Alignof") || self.eat("alignof") {
            let is_size = self.tokens[self.at - 1].text == "sizeof";
            if !self.eat("(") {
                return None;
            }
            let ty = self.ty()?;
            let bits = bits(self.header, &ty, is_size)?;
            let value = int(i128::from(bits / 8), self.header.sizes.pointer, true);
            return self.eat(")").then_some(value);
        }
        let token = self.tokens.get(self.at)?;
        self.at += 1;
        match token.kind {
            Token::Number => number(token.text, self.header.sizes),
            Token::Char => character(token.text, self.header.sizes),
            // The compiler takes an `int` for them if they fit.
            Token::Word => {
                let value = *self.header.values.get(token.text)?;
                let bits = if i32::try_from(value).is_ok() || u32::try_from(value).is_ok() {
                    32
                } else {
                    64
                };
                Some(int(value, bits, i32::try_from(value).is_err() && value > 0))
            }
            Token::Text => {
                let mut text = String::new();
                self.at -= 1;
                let start = self.at;
                while let Some(part) = self.tokens.get(self.at)
                    && part.kind == Token::Text
                {
                    // `"\0" "1"` isn't `"\01"`.
                    if self.at > start {
                        text.push_str("\"\"");
                    }
                    let part = part.text.strip_prefix("u8").unwrap_or(part.text);
                    text.push_str(part.strip_prefix('"')?.strip_suffix('"')?);
                    self.at += 1;
                }
                Some(Value::Text(text))
            }
            Token::Sign => None,
        }
    }

    /// `unsigned long` or `const T *`, as in casts.
    fn ty(&mut self) -> Option<Ty<'a>> {
        let mut words = Specifier::default();
        let mut is_const = false;
        while let Some(token) = self.tokens.get(self.at)
            && token.kind == Token::Word
        {
            if token.text == "const" {
                is_const = true;
            } else if words.is_empty() && self.header.typedefs.contains_key(token.text) {
                words.base = Some(Kind::Named(token.text));
            } else if !words.add(token.text) {
                break;
            }
            self.at += 1;
        }
        let mut ty = words.kind(self.header.sizes)?.plain();
        ty.is_const = is_const;
        let mut steps = 0;
        while self.eat("*") && steps < DEPTH {
            ty = Kind::Pointer(Box::new(ty)).plain();
            steps += 1;
        }
        Some(ty)
    }

    fn cast(&self, ty: Ty<'a>, value: Value<'a>) -> Option<Value<'a>> {
        let to = self.header.bare(&ty);
        if let Kind::Pointer(_) = to.kind {
            return match value {
                Value::Int { value, .. } | Value::Pointer { value, .. } => {
                    Some(Value::Pointer { ty, value })
                }
                _ => None,
            };
        }
        if let Kind::Float { bits } = to.kind {
            let value = match value {
                Value::Int { value, .. } => value as f64,
                Value::Float(value) => value,
                _ => return None,
            };
            return Some(Value::Float(if *bits == 32 {
                f64::from(value as f32)
            } else {
                value
            }));
        }
        let value = match value {
            Value::Int { value, .. } | Value::Pointer { value, .. } => value,
            Value::Float(value) if value.abs() < 9e18 => value as i128,
            _ => return None,
        };
        let (bits, is_unsigned) = whole(self.header, to.kind)?;
        if *to.kind == Kind::Bool {
            return Some(int(i128::from(value != 0), 32, false));
        }
        let value = wrap(value, bits, is_unsigned);
        // Smaller ones are an `int` in every computation.
        Some(if bits < 32 {
            int(value, 32, false)
        } else {
            int(value, bits, is_unsigned)
        })
    }
}

/// The bits of a whole number, and whether it has no sign.
fn whole(header: &Header<'_>, kind: &Kind<'_>) -> Option<(u32, bool)> {
    Some(match kind {
        Kind::Bool => (8, true),
        Kind::Char => (8, header.sizes.is_char_unsigned),
        Kind::Int { bits, is_signed } | Kind::Long { bits, is_signed } => (*bits, !is_signed),
        Kind::Enum(_) => (32, true),
        _ => return None,
    })
}

/// The size of a type, or how it has to be aligned.
fn bits(header: &Header<'_>, ty: &Ty<'_>, is_size: bool) -> Option<u32> {
    match header.bare(ty).kind {
        Kind::Float { bits } => Some(*bits),
        Kind::Pointer(_) => Some(header.sizes.pointer),
        Kind::Array(of, len) if is_size => {
            bits(header, of, true)?.checked_mul(u32::try_from((*len)?).ok()?)
        }
        kind => whole(header, kind).map(|(bits, _)| bits),
    }
}

/// A number after it was stored in a type.
fn wrap(value: i128, bits: u32, is_unsigned: bool) -> i128 {
    match (bits, is_unsigned) {
        (8, true) => i128::from(value as u8),
        (8, false) => i128::from(value as i8),
        (16, true) => i128::from(value as u16),
        (16, false) => i128::from(value as i16),
        (32, true) => i128::from(value as u32),
        (32, false) => i128::from(value as i32),
        (64, true) => i128::from(value as u64),
        (64, false) => i128::from(value as i64),
        _ => value,
    }
}

fn int<'a>(value: i128, bits: u32, is_unsigned: bool) -> Value<'a> {
    Value::Int {
        value: wrap(value, bits, is_unsigned),
        bits,
        is_unsigned,
    }
}

fn is_true(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Int { value, .. } | Value::Pointer { value, .. } => Some(*value != 0),
        Value::Float(value) => Some(*value != 0.0),
        Value::Text(_) => None,
    }
}

/// Two whole numbers in the type that C computes in, with its bits and whether it has no sign.
fn common(left: &Value<'_>, right: &Value<'_>) -> Option<(i128, i128, u32, bool)> {
    let (
        Value::Int {
            value: a,
            bits: a_bits,
            is_unsigned: a_unsigned,
        },
        Value::Int {
            value: b,
            bits: b_bits,
            is_unsigned: b_unsigned,
        },
    ) = (left, right)
    else {
        return None;
    };
    let (bits, is_unsigned) = match a_bits.cmp(b_bits) {
        std::cmp::Ordering::Less => (*b_bits, *b_unsigned),
        std::cmp::Ordering::Equal => (*a_bits, *a_unsigned || *b_unsigned),
        std::cmp::Ordering::Greater => (*a_bits, *a_unsigned),
    };
    let into = |value| wrap(value, bits, is_unsigned);
    Some((into(*a), into(*b), bits, is_unsigned))
}

fn apply<'a>(sign: &str, left: &Value<'a>, right: &Value<'a>) -> Option<Value<'a>> {
    if let "||" | "&&" = sign {
        let (a, b) = (is_true(left)?, is_true(right)?);
        let value = if sign == "||" { a || b } else { a && b };
        return Some(int(i128::from(value), 32, false));
    }
    if let (
        Value::Int {
            value: a,
            bits,
            is_unsigned,
        },
        "<<" | ">>",
        Value::Int { value: b, .. },
    ) = (left, sign, right)
    {
        // The type is that of the left side. More bits than it has mean nothing.
        let shift = u32::try_from(*b).ok().filter(|b| b < bits)?;
        let value = if sign == "<<" { a << shift } else { a >> shift };
        return Some(int(value, *bits, *is_unsigned));
    }
    let Some((a, b, bits, is_unsigned)) = common(left, right) else {
        let number = |value: &Value<'_>| match value {
            Value::Int { value, .. } => Some(*value as f64),
            Value::Float(value) => Some(*value),
            Value::Text(_) | Value::Pointer { .. } => None,
        };
        let (a, b) = (number(left)?, number(right)?);
        let truth = |value| Some(int(i128::from(value), 32, false));
        return Some(Value::Float(match sign {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            "<" => return truth(a < b),
            ">" => return truth(a > b),
            "<=" => return truth(a <= b),
            ">=" => return truth(a >= b),
            _ => return None,
        }));
    };
    let truth = match sign {
        "==" => Some(a == b),
        "!=" => Some(a != b),
        "<" => Some(a < b),
        ">" => Some(a > b),
        "<=" => Some(a <= b),
        ">=" => Some(a >= b),
        _ => None,
    };
    if let Some(truth) = truth {
        return Some(int(i128::from(truth), 32, false));
    }
    let value = match sign {
        "|" => a | b,
        "^" => a ^ b,
        "&" => a & b,
        "+" => a + b,
        "-" => a - b,
        "*" => a.checked_mul(b)?,
        "/" => a.checked_div(b)?,
        _ => a.checked_rem(b)?,
    };
    // Without a sign it starts again at 0, and with one it means nothing.
    let out = int(value, bits, is_unsigned);
    let fits = matches!(out, Value::Int { value: it, .. } if it == value);
    (is_unsigned || fits).then_some(out)
}

/// `0x1fUL`, `017`, `1.5f`
fn number<'a>(text: &str, sizes: Sizes) -> Option<Value<'a>> {
    let lower = text.to_ascii_lowercase().replace('\'', "");
    let (digits, base) = match lower.strip_prefix("0x") {
        Some(rest) => (rest, 16),
        None => match lower.strip_prefix("0b") {
            Some(rest) => (rest, 2),
            None => (lower.as_str(), if lower.starts_with('0') { 8 } else { 10 }),
        },
    };
    let whole = digits.trim_end_matches(['u', 'l', 'z']);
    // Visual Studio's compiler also has `1ui64`.
    let (whole, suffix) = match digits.find("ui").or_else(|| digits.find('i')) {
        Some(at) if digits[at..].ends_with("64") => (
            &digits[..at],
            if digits[at..].starts_with('u') {
                "ull"
            } else {
                "ll"
            },
        ),
        _ => (whole, &digits[whole.len()..]),
    };
    if let Ok(value) = u64::from_str_radix(whole, base) {
        // The first type that is large enough: `int`, `long`, `long long`. In between are those without a sign, but only
        // for a number that isn't decimal, or that ends with `u`.
        let least = match suffix.matches('l').count() {
            0 => 32,
            1 => sizes.long,
            _ => 64,
        };
        let has_u = suffix.contains('u');
        for bits in [32, 64] {
            if bits < least {
                continue;
            }
            let (signed, unsigned) = if bits == 32 {
                (i32::try_from(value).is_ok(), u32::try_from(value).is_ok())
            } else {
                (i64::try_from(value).is_ok(), true)
            };
            if signed && !has_u {
                return Some(int(i128::from(value), bits, false));
            }
            if unsigned && (has_u || base != 10 || bits == 64) {
                return Some(int(i128::from(value), bits, true));
            }
        }
    }
    if base == 16 {
        return hex_float(digits);
    }
    // Nothing in Mosaic is as exact as a `long double`.
    if lower.ends_with('l') {
        return None;
    }
    let (digits, is_32) = match lower.strip_suffix('f') {
        Some(digits) => (digits, true),
        None => (lower.as_str(), false),
    };
    if is_32 {
        digits
            .parse()
            .ok()
            .map(|value: f32| Value::Float(f64::from(value)))
    } else {
        digits.parse().ok().map(Value::Float)
    }
}

/// `1.8p-3`, behind `0x`.
fn hex_float<'a>(digits: &str) -> Option<Value<'a>> {
    let (digits, power) = digits.split_once('p')?;
    let power: i32 = power.strip_suffix('f').unwrap_or(power).parse().ok()?;
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let value = u64::from_str_radix(&format!("{whole}{fraction}"), 16).ok()?;
    let shift = power - 4 * i32::try_from(fraction.len()).ok()?;
    Some(Value::Float(value as f64 * 2f64.powi(shift)))
}

/// `'a'`, `'\n'`, `'\x1b'`, `'RIFF'`
fn character<'a>(text: &str, sizes: Sizes) -> Option<Value<'a>> {
    let (prefix, inside) = text.strip_suffix('\'')?.split_once('\'')?;
    let mut codes = Vec::new();
    let mut rest = inside;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '\\' {
            codes.push(u32::from(c));
            continue;
        }
        let escape = rest.chars().next()?;
        rest = &rest[escape.len_utf8()..];
        codes.push(match escape {
            'n' => 10,
            't' => 9,
            'r' => 13,
            'a' => 7,
            'b' => 8,
            'v' => 11,
            'f' => 12,
            'e' => 27,
            '\'' | '"' | '\\' | '?' => u32::from(escape),
            'x' => {
                let end = rest
                    .find(|c: char| !c.is_ascii_hexdigit())
                    .unwrap_or(rest.len());
                let code = u32::from_str_radix(&rest[..end], 16).ok()?;
                rest = &rest[end..];
                code
            }
            '0'..='7' => {
                let more = rest
                    .bytes()
                    .take(2)
                    .take_while(|c| (b'0'..b'8').contains(c));
                let end = more.count();
                let code = u32::from_str_radix(&format!("{escape}{}", &rest[..end]), 8).ok()?;
                rest = &rest[end..];
                code
            }
            _ => return None,
        });
    }
    let is_plain = codes.iter().all(|code| *code < 256) && prefix.is_empty();
    match codes.as_slice() {
        // Its type is `int`, so one above 127 is negative where `char` has a sign.
        [one] if is_plain => {
            let value = wrap(i128::from(*one), 8, sizes.is_char_unsigned);
            Some(int(value, 32, false))
        }
        [one] if !prefix.is_empty() => Some(int(i128::from(*one), 32, false)),
        // `'RIFF'`: gcc and clang put the first one highest.
        [_, _, ..] if is_plain && codes.len() <= 4 => {
            let value = codes
                .iter()
                .fold(0, |value, code| value << 8 | i128::from(*code));
            Some(int(value, 32, false))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::lexer::Tokens;
    use super::super::parse::parse;
    use super::*;

    fn value(text: &str) -> String {
        let read = Tokens::read(
            "typedef unsigned char Byte; typedef void (*Done)(void *); enum { A = 7 };",
        );
        let mut header = parse(&read);
        header.sizes.long = 64;
        header.sizes.pointer = 64;
        let read = Tokens::read(text);
        match compute(&read.tokens, &header) {
            Some(Value::Int {
                value,
                is_unsigned,
                bits,
            }) => {
                format!("{value}{}{bits}", if is_unsigned { "u" } else { "i" })
            }
            Some(Value::Float(value)) => format!("{value}f"),
            Some(Value::Text(text)) => format!("\"{text}\""),
            Some(Value::Pointer { value, .. }) => format!("&{value}"),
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
            ("1 << 31", "-2147483648i32"),
            ("0xFFFFFFFFFFFFFFFF", "18446744073709551615u64"),
            ("017", "15i32"),
            ("1L", "1i64"),
            ("1u + 1LL", "2i64"),
            ("-1 + 0u", "4294967295u32"),
            ("-1 < 0u", "0i32"),
            ("10 - 4 - 3", "3i32"),
            ("1 + 2 * 3 == 7 && !0", "1i32"),
            ("2147483647 + 1", "?"),
            ("A > 3 ? 1 : 2u", "1u32"),
            ("0 ? 1 : 1 ? 5 : 6", "5i32"),
            ("'a'", "97i32"),
            ("'\\x1b' + '\\0'", "27i32"),
            ("'\\377'", "-1i32"),
            ("'ab'", "24930i32"),
            ("L'\u{e9}'", "233i32"),
            ("1.5f", "1.5f"),
            ("0.1f", "0.10000000149011612f"),
            ("-1e3 * 2", "-2000f"),
            ("0x1.8p1", "3f"),
            ("0b101", "5i32"),
            ("1'000", "1000i32"),
            ("7ui64", "7u64"),
            ("5 / 0", "?"),
            ("1 << 99", "?"),
            ("\"a\" \"\\n\"", "\"a\"\"\\n\""),
            ("(\"a\")", "\"a\""),
            ("(int)1", "1i32"),
            ("(Byte)300", "44i32"),
            ("((unsigned long)-1)", "18446744073709551615u64"),
            ("(float)0.1", "0.10000000149011612f"),
            ("(A)", "7i32"),
            ("(A) - 1", "6i32"),
            ("((Done)-1)", "&-1"),
            ("((void *)0)", "&0"),
            ("sizeof(int *) * 2", "16u64"),
            ("sizeof(struct x)", "?"),
            ("f(1)", "?"),
            ("1 +", "?"),
            ("", "?"),
            ("B", "?"),
            ("L\"a\"", "?"),
        ] {
            assert_eq!(value(text), wanted, "{text}");
        }
    }

    #[test]
    fn deep_and_broken() {
        for text in [
            "(".repeat(100_000),
            "-".repeat(100_000),
            "1?".repeat(50_000),
            "'".into(),
            "'\\".into(),
            "0x".into(),
            "\"".into(),
        ] {
            assert_eq!(value(&text), "?");
        }
    }
}
