//! Numbers with units, and the values of number and color tokens.

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus};

use super::Lexer;
use crate::ast::{Number, NumberValue, Unit};
use crate::token::TokenKind as T;

/// Splits a number token into digits and suffix.
fn split(text: &str) -> (&str, &str) {
    let bytes = text.as_bytes();
    let radix = match bytes {
        [b'0', b'x', d, ..] if d.is_ascii_hexdigit() => 16,
        [b'0', b'b', b'0' | b'1', ..] => 2,
        _ => 10,
    };
    let mut i = 0;
    if radix != 10 {
        i = 2;
        while i < bytes.len() && ((bytes[i] as char).is_digit(radix) || bytes[i] == b'_') {
            i += 1;
        }
        return text.split_at(i);
    }
    let digits = |i: &mut usize| {
        while *i < bytes.len() && (bytes[*i].is_ascii_digit() || bytes[*i] == b'_') {
            *i += 1;
        }
    };
    digits(&mut i);
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits(&mut i);
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
        if bytes.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
            i += 1 + sign;
            digits(&mut i);
        }
    }
    text.split_at(i)
}

/// `0XFF`, `0B101` and `0o17`, without the first `0`: what is wrong with it and how the number is written.
#[cold]
fn in_another_base(suffix: &str) -> Option<(FixStatus, &'static str, String)> {
    let digits = suffix.get(1..)?;
    let only = |base: u32| {
        let is_digit = |c: char| c == '_' || c.is_digit(base);
        digits.starts_with(|c: char| c.is_digit(base)) && digits.chars().all(is_digit)
    };
    match suffix.as_bytes()[0] {
        b'X' if only(16) => {
            let message = "a hexadecimal number begins with `0x`, in small letters";
            Some((FixStatus::Certain, message, format!("0x{digits}")))
        }
        b'B' if only(2) => {
            let message = "a binary number begins with `0b`, in small letters";
            Some((FixStatus::Certain, message, format!("0b{digits}")))
        }
        b'o' | b'O' if only(8) => {
            let value = u64::from_str_radix(&digits.replace('_', ""), 8).ok()?;
            let message = "there are no octal numbers, only `0xff` and `0b101`";
            Some((FixStatus::Likely, message, value.to_string()))
        }
        _ => None,
    }
}

pub(crate) fn unit(suffix: &str) -> Option<Unit> {
    Some(match suffix {
        "px" => Unit::Px,
        "fr" => Unit::Fr,
        "deg" => Unit::Deg,
        "ms" => Unit::Ms,
        "s" => Unit::S,
        "min" => Unit::Min,
        "h" => Unit::H,
        "%" => Unit::Percent,
        "x" => Unit::Times,
        "b" => Unit::B,
        "kb" => Unit::Kb,
        "mb" => Unit::Mb,
        "gb" => Unit::Gb,
        _ => return None,
    })
}

/// The value of a number token. Unknown suffixes are left out and values that are too large become 0; the lexer
/// has reported both.
pub fn number_value(text: &str) -> Number {
    // Most numbers are a few plain digits.
    let bytes = text.as_bytes();
    if bytes.len() < 10 {
        let mut value = 0;
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            value = value * 10 + u64::from(bytes[i] - b'0');
            i += 1;
        }
        if i == bytes.len()
            || (value > 0
                && (bytes[i] == b'%' || bytes[i].is_ascii_lowercase())
                && bytes[i] != b'e')
        {
            return Number {
                value: NumberValue::Int(value),
                unit: unit(&text[i..]),
            };
        }
    }
    let (digits, suffix) = split(text);
    Number {
        value: digits_value(digits).unwrap_or(NumberValue::Int(0)),
        unit: unit(suffix),
    }
}

/// `None` when out of range.
fn digits_value(digits: &str) -> Option<NumberValue> {
    let clean: std::borrow::Cow<'_, str> = if digits.contains('_') {
        digits.replace('_', "").into()
    } else {
        digits.into()
    };
    if let Some(hex) = clean.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).ok().map(NumberValue::Int);
    }
    if let Some(binary) = clean.strip_prefix("0b") {
        return u64::from_str_radix(binary, 2).ok().map(NumberValue::Int);
    }
    if clean.bytes().all(|b| b.is_ascii_digit()) {
        return clean.parse().ok().map(NumberValue::Int);
    }
    clean
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
        .map(NumberValue::Float)
}

/// How many bytes a number token with a unit of bytes is, exactly. 0 for one that isn't whole, which the lexer has reported.
pub fn whole_bytes(text: &str) -> i128 {
    let (digits, suffix) = split(text);
    let power = unit(suffix).and_then(Unit::bytes);
    power.and_then(|power| whole(digits, power)).unwrap_or(0)
}

/// A decimal number times a power of ten, if that is whole. A `float` can't say it: `1.001 * 1e3` is a little less than
/// 1001. Far beyond every size it is the largest number.
#[cold]
fn whole(digits: &str, power: u32) -> Option<i128> {
    let (mantissa, exponent) = digits.split_once(['e', 'E']).unwrap_or((digits, "0"));
    let (_, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    // One that doesn't fit is far beyond every digit.
    let far = if exponent.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    };
    let exponent = exponent.replace('_', "").parse().unwrap_or(far);
    let places = fraction.bytes().filter(u8::is_ascii_digit).count() as i64;
    let all = mantissa.replace(['_', '.'], "");
    // Without zeros at the end, before and after the point.
    let significant = all.trim_end_matches('0');
    if significant.is_empty() {
        return Some(0);
    }
    let zeros = (all.len() - significant.len()) as i64;
    let missing = exponent.saturating_add(i64::from(power) + zeros - places);
    if missing < 0 {
        return None;
    }
    let factor = u32::try_from(missing)
        .ok()
        .and_then(|n| 10_i128.checked_pow(n));
    let value = significant.parse().ok().zip(factor);
    Some(
        value
            .and_then(|(a, b): (i128, i128)| a.checked_mul(b))
            .unwrap_or(i128::MAX),
    )
}

/// The value of a color token as `0xRRGGBBAA`; black when malformed, which the lexer has reported.
pub fn color_value(text: &str) -> u32 {
    let hex = text.trim_start_matches('#');
    let digits = if hex.is_ascii() { hex } else { "" };
    match (digits.len(), u32::from_str_radix(digits, 16)) {
        (8, Ok(v)) => v,
        (6, Ok(v)) => v << 8 | 0xff,
        (3, Ok(v)) => {
            let (r, g, b) = (v >> 8, v >> 4 & 15, v & 15);
            (r * 17) << 24 | (g * 17) << 16 | (b * 17) << 8 | 0xff
        }
        (4, Ok(v)) => {
            let (r, g, b, a) = (v >> 12, v >> 8 & 15, v >> 4 & 15, v & 15);
            (r * 17) << 24 | (g * 17) << 16 | (b * 17) << 8 | (a * 17)
        }
        _ => 0xff,
    }
}

impl Lexer<'_> {
    pub(super) fn number(&mut self) {
        let start = self.pos;
        if let Some(dot) =
            self.out.tokens.last().filter(|t| {
                matches!(t.kind, T::Dot | T::QuestionDot) && t.span.end as usize == start
            })
        {
            if dot.kind == T::Dot && !self.after_operand(dot.span.start as usize) {
                return self.leading_dot();
            }
            // `pair.0.1`: each index is its own token.
            while self.at(0).is_ascii_digit() {
                self.pos += 1;
            }
            return self.push(T::Number, start, self.pos);
        }
        let len = split(&self.text[start..]).0.len();
        self.pos += len;
        self.suffix(start);
        self.push(T::Number, start, self.pos);
    }

    /// True when the token before the last one, a dot at `at`, can have a member.
    fn after_operand(&self, at: usize) -> bool {
        let mut before = self.out.tokens.iter().rev().skip(1);
        let Some(last) = before.next() else {
            return false;
        };
        let touches = last.span.end as usize == at;
        match last.kind {
            T::RParen | T::RBracket | T::RBrace | T::Number | T::Char | T::Color => true,
            T::Str | T::StrEnd | T::True | T::False | T::None => true,
            // `x? .0` and `x ? .0`, but `c ? .5 : 1`
            T::Question => {
                let start = last.span.start;
                let mut line = self.bytes[at..].iter().take_while(|b| **b != b'\n');
                touches
                    || before.next().is_some_and(|t| t.span.end == start)
                    || !line.any(|b| *b == b':')
            }
            T::Not => touches,
            // `raw .5`
            T::Raw | T::Bind | T::Expect | T::Watch | T::When => touches,
            kind if kind.is_name() => true,
            // `key.is.0`, but `return .5`
            kind => {
                kind.is_word()
                    && before
                        .next()
                        .is_some_and(|t| matches!(t.kind, T::Dot | T::QuestionDot))
            }
        }
    }

    /// `.5`
    #[cold]
    fn leading_dot(&mut self) {
        let start = self.pos - 1;
        let newline = self.out.tokens.pop().is_some_and(|t| t.newline_before);
        while self.at(0).is_ascii_digit() {
            self.pos += 1;
        }
        self.suffix(start);
        let span = self.span(start, self.pos);
        let text = &self.text[start..self.pos];
        let message = format!("a number needs a digit before the point: `0{text}`");
        self.report(Diagnostic::error("syntax.number", span, message).fix(
            FixStatus::Certain,
            "add `0`",
            span.at_start(),
            "0",
        ));
        self.newline = newline;
        self.push(T::Number, start, self.pos);
    }

    /// Reads what touches the digits and checks the whole number.
    fn suffix(&mut self, start: usize) {
        let digits_end = self.pos;
        if self.at(0) == b'%' {
            self.pos += 1;
        } else {
            self.skip_word();
        }
        let digits = &self.text[start..digits_end];
        let suffix = &self.text[digits_end..self.pos];
        if suffix.is_empty() {
        } else if unit(suffix).is_none()
            || matches!(digits.as_bytes(), [b'0', b'x' | b'b', ..])
            || (digits == "0" && suffix == "x")
        {
            return self.bad_suffix(start, digits_end);
        } else if let Some(power) = unit(suffix).and_then(Unit::bytes)
            && digits.contains(['.', 'e', 'E'])
            && whole(digits, power).is_none()
        {
            self.part_of_a_byte(start);
        }
        if digits.len() > 18 || digits.contains(['_', 'e', 'E']) {
            self.check_digits(start, digits_end);
        }
    }

    /// `1.0005kb` is not a whole number of bytes.
    #[cold]
    fn part_of_a_byte(&mut self, start: usize) {
        let text = &self.text[start..self.pos];
        self.report(Diagnostic::error(
            "syntax.number",
            self.span(start, self.pos),
            format!("`{text}` is not a whole number of bytes"),
        ));
    }

    #[cold]
    fn check_digits(&mut self, start: usize, end: usize) {
        let digits = &self.text[start..end];
        let span = self.span(start, end);
        let bytes = digits.as_bytes();
        // The `e` of `1_e3` is no digit.
        let is_digit = match digits.starts_with("0x") {
            true => u8::is_ascii_hexdigit,
            false => u8::is_ascii_digit,
        };
        let loose = bytes.iter().enumerate().any(|(i, b)| {
            *b == b'_'
                && !(i > 0 && is_digit(&bytes[i - 1]) && bytes.get(i + 1).is_some_and(is_digit))
        });
        if loose {
            let clean = digits.replace('_', "");
            self.report(
                Diagnostic::error(
                    "syntax.number",
                    span,
                    "`_` in a number must be between two digits",
                )
                .fix(
                    FixStatus::Certain,
                    format!("write `{clean}`"),
                    span,
                    clean.clone(),
                ),
            );
        } else if digits_value(digits).is_none() {
            self.report(Diagnostic::error(
                "syntax.number",
                span,
                format!("`{digits}` is too large for any number type"),
            ));
        }
    }

    #[cold]
    fn bad_suffix(&mut self, start: usize, digits_end: usize) {
        let digits = &self.text[start..digits_end];
        let suffix = &self.text[digits_end..self.pos];
        let span = self.span(digits_end, self.pos);
        if digits == "0"
            && let Some((status, message, text)) = in_another_base(suffix)
        {
            let span = self.span(start, self.pos);
            let title = format!("write `{text}`");
            self.report(
                Diagnostic::error("syntax.number", span, message).fix(status, title, span, text),
            );
            return;
        }
        let hex = digits.starts_with("0x") || (digits == "0" && suffix.starts_with('x'));
        if hex || digits.starts_with("0b") || (digits == "0" && suffix.starts_with('b')) {
            let kind = if hex {
                "a hexadecimal number"
            } else {
                "a binary number: it has only 0 and 1"
            };
            self.report(Diagnostic::error(
                "syntax.number",
                self.span(start, self.pos),
                format!("`{digits}{suffix}` is not {kind}"),
            ));
            return;
        }
        let typed = matches!(
            suffix,
            "n" | "f"
                | "F"
                | "d"
                | "D"
                | "l"
                | "L"
                | "u"
                | "U"
                | "ul"
                | "UL"
                | "ll"
                | "f32"
                | "f64"
        ) || (suffix.starts_with(['u', 'i']) && suffix[1..].parse::<u8>().is_ok());
        if typed {
            let is_float = suffix.to_lowercase().starts_with(['f', 'd']);
            let is_whole = digits.bytes().all(|b| b.is_ascii_digit() || b == b'_');
            let (title, text) = if is_float && is_whole {
                // Without it, `10f / 4` would become a division of whole numbers.
                (format!("write `{digits}.0`"), ".0")
            } else {
                (format!("remove `{suffix}`"), "")
            };
            self.report(
                Diagnostic::error(
                    "syntax.unit",
                    span,
                    format!("numbers have no type suffix such as `{suffix}`"),
                )
                .note("The type of a number comes from where it is used.")
                .fix(FixStatus::Certain, title, span, text),
            );
            return;
        }
        let lower = suffix.to_lowercase();
        let better = match lower.as_str() {
            "sec" | "secs" | "second" | "seconds" => Some("s"),
            "m" | "mins" | "minute" | "minutes" => Some("min"),
            "hr" | "hrs" | "hour" | "hours" => Some("h"),
            "msec" | "millis" | "milliseconds" => Some("ms"),
            "degree" | "degrees" => Some("deg"),
            "pt" | "dp" | "sp" | "dip" | "pixels" | "pixel" => Some("px"),
            "byte" | "bytes" => Some("b"),
            "k" | "kib" => Some("kb"),
            "mib" => Some("mb"),
            "gib" => Some("gb"),
            "pct" | "percent" | "vw" | "vh" => Some("%"),
            _ if unit(&lower).is_some() => Some(lower.as_str()),
            _ if lower.len() < 2 => None,
            _ => closest(&lower, ["px", "fr", "deg", "ms", "min", "kb", "mb", "gb"]),
        };
        let mut diagnostic =
            Diagnostic::error("syntax.unit", span, format!("`{suffix}` is not a unit"))
                .note("Units are `px fr deg ms s min h % x b kb mb gb`.");
        if matches!(lower.as_str(), "em" | "rem") {
            if let Ok(value) = digits.replace('_', "").parse::<f64>()
                && (value * 16.0).is_finite()
            {
                let text = format!("{}px", value * 16.0);
                diagnostic = diagnostic
                    .fix(
                        FixStatus::Likely,
                        format!("write `{text}`"),
                        self.span(start, self.pos),
                        text.clone(),
                    )
                    .note("Lengths are in `px`; text sizes come from `font` tokens.");
            }
        } else if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("write `{digits}{better}`"),
                span,
                better,
            );
        }
        self.report(diagnostic);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        let int = |v, unit| Number {
            value: NumberValue::Int(v),
            unit,
        };
        let float = |v, unit| Number {
            value: NumberValue::Float(v),
            unit,
        };
        assert_eq!(number_value("42"), int(42, None));
        assert_eq!(number_value("0"), int(0, None));
        assert_eq!(number_value("0px"), int(0, Some(Unit::Px)));
        assert_eq!(number_value("007"), int(7, None));
        assert_eq!(number_value("1_000"), int(1000, None));
        assert_eq!(number_value("1_000px"), int(1000, Some(Unit::Px)));
        assert_eq!(number_value("0xff"), int(255, None));
        assert_eq!(number_value("0xFF_FF"), int(0xffff, None));
        assert_eq!(number_value("0x"), int(0, Some(Unit::Times)));
        assert_eq!(number_value("2x"), int(2, Some(Unit::Times)));
        assert_eq!(number_value("0b1010"), int(10, None));
        assert_eq!(number_value("1.5"), float(1.5, None));
        assert_eq!(number_value("2e-3"), float(0.002, None));
        assert_eq!(number_value("2E3"), float(2000.0, None));
        assert_eq!(number_value("1.2x"), float(1.2, Some(Unit::Times)));
        assert_eq!(number_value("50%"), int(50, Some(Unit::Percent)));
        assert_eq!(number_value("5min"), int(5, Some(Unit::Min)));
        assert_eq!(number_value("1h"), int(1, Some(Unit::H)));
        assert_eq!(number_value("9223372036854775808"), int(1 << 63, None));
        assert_eq!(number_value("18446744073709551615"), int(u64::MAX, None));
        assert_eq!(number_value("18446744073709551616"), int(0, None));
        assert_eq!(
            number_value("3.141592653589793"),
            float(std::f64::consts::PI, None)
        );
        for (text, unit) in [
            ("7px", Unit::Px),
            ("7fr", Unit::Fr),
            ("7deg", Unit::Deg),
            ("7ms", Unit::Ms),
            ("7s", Unit::S),
            ("7b", Unit::B),
            ("0b", Unit::B),
            ("7kb", Unit::Kb),
            ("7mb", Unit::Mb),
            ("7gb", Unit::Gb),
        ] {
            let value = u64::from(text.as_bytes()[0] - b'0');
            assert_eq!(number_value(text), int(value, Some(unit)));
            assert_eq!(unit.text(), &text[1..]);
        }
    }

    #[test]
    fn sizes() {
        for (digits, power, bytes) in [
            ("1.001", 3, 1001),
            ("1.10", 1, 11),
            ("0.067", 9, 67_000_000),
            ("1.5e3", 0, 1500),
            ("1_0.2_5", 2, 1025),
            ("0.0", 0, 0),
            ("1200e-2", 0, 12),
            ("0.000_000_001", 9, 1),
            ("0e-99999999999999999999", 0, 0),
            // A `float` has no such numbers.
            ("9007199254740993.0", 0, 9_007_199_254_740_993),
            ("9007199254740.993", 3, 9_007_199_254_740_993),
            ("9.223372036854775807e9", 9, i64::MAX.into()),
            ("1.5e99999999999999999999", 0, i128::MAX),
            ("1e99", 0, i128::MAX),
        ] {
            assert_eq!(whole(digits, power), Some(bytes), "{digits}");
        }
        for (digits, power) in [
            ("1.5", 0),
            ("1.0005", 3),
            ("1e-10", 9),
            ("1200e-3", 0),
            ("1e-99999999999999999999", 9),
            ("9007199254740993.5", 0),
        ] {
            assert_eq!(whole(digits, power), None, "{digits}");
        }
        assert_eq!(whole_bytes("1_000.5kb"), 1_000_500);
    }

    #[test]
    fn colors() {
        assert_eq!(color_value("#2bc0de"), 0x2bc0_deff);
        assert_eq!(color_value("#2BC0DEc0"), 0x2bc0_dec0);
        assert_eq!(color_value("#fff"), 0xffff_ffff);
        assert_eq!(color_value("#1234"), 0x1122_3344);
        assert_eq!(color_value("#zz"), 0xff);
    }
}
