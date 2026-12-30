//! Numbers, percentages, prices and short numbers.

use crate::Locale;
use crate::region::SHARED;

/// A number as decimal text with exactly `digits` digits after the point. The exact value is rounded, halves away from zero, as
/// `float.fixed` does. No minus stands before zeros. `NaN` and `Infinity` stay words.
pub fn fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN"
        } else if value < 0.0 {
            "-Infinity"
        } else {
            "Infinity"
        }
        .into();
    }
    // Written out, every number ends after at most as many digits as its lowest bit needs.
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let lowest = exponent.max(1) - 1075 + (bits | (1 << 52)).trailing_zeros().min(52) as i32;
    let exact = format!("{value:.*}", usize::try_from(-lowest).unwrap_or(0));
    round(&exact, digits as i32)
}

/// Decimal text rounded to `digits` after the point, or before it if negative: `round("1250", -2)` is `1300`.
fn round(number: &str, digits: i32) -> String {
    let (sign, number) = split_sign(number);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let keep = whole.len() as i32 + digits;
    let all = [whole, fraction].concat();
    let mut out = vec![b'0'];
    if keep >= 0 {
        out.extend(
            all.bytes()
                .chain(std::iter::repeat(b'0'))
                .take(keep as usize),
        );
        if all
            .as_bytes()
            .get(keep as usize)
            .is_some_and(|d| *d >= b'5')
        {
            let last = out.iter().rposition(|d| *d != b'9').unwrap_or(0);
            out[last] += 1;
            out[last + 1..].fill(b'0');
        }
    }
    out.resize(1 + whole.len() + digits.max(0) as usize, b'0');
    let mut text = String::with_capacity(out.len() + 2);
    if sign && out.iter().any(|d| *d != b'0') {
        text.push('-');
    }
    let start = out[..whole.len()]
        .iter()
        .position(|d| *d != b'0')
        .unwrap_or(whole.len());
    text.extend(out[start..=whole.len()].iter().map(|d| char::from(*d)));
    if digits > 0 {
        text.push('.');
        text.extend(out[whole.len() + 1..].iter().map(|d| char::from(*d)));
    }
    text
}

/// Without zeros at the end: `1.50` is `1.5` and `2.00` is `2`.
pub fn shorten(number: &str) -> &str {
    if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    }
}

fn split_sign(number: &str) -> (bool, &str) {
    match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number),
    }
}

/// Whether a character is the sign of a currency and not a letter.
fn is_sign(c: char) -> bool {
    matches!(
        c,
        '$' | '£' | '¥' | '֏' | '؋' | '৳' | '฿' | '៛' | '\u{20a0}'
            ..='\u{20cf}' | '￥' | '￦' | '\u{a0}'
    )
}

/// Whether it is a number in the plain form. `Infinity`, `NaN` and any other text are written as they are.
pub(crate) fn is_plain(number: &str) -> bool {
    let number = split_sign(number).1;
    let (whole, fraction) = number.split_once('.').unwrap_or((number, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(fraction)
}

/// `1.23` times ten to the power: `123` for 2.
fn shift(number: &str, power: i32) -> String {
    if !is_plain(number) {
        return number.into();
    }
    let (sign, number) = split_sign(number);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let mut digits = [whole, fraction].concat();
    let mut point = whole.len() as i32 + power;
    if point < 1 {
        digits.insert_str(0, &"0".repeat((1 - point) as usize));
        point = 1;
    }
    if (digits.len() as i32) < point {
        digits.push_str(&"0".repeat(point as usize - digits.len()));
    }
    let (whole, fraction) = digits.split_at(point as usize);
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let dot = if fraction.is_empty() { "" } else { "." };
    [if sign { "-" } else { "" }, whole, dot, fraction].concat()
}

/// A short number: what is written, and which power of ten its word stands for.
pub(crate) struct Compact<'a> {
    pub number: String,
    pub power: u32,
    pattern: &'a str,
}

impl<'a> Locale<'a> {
    /// `1234.5` as `1,234.5`.
    pub fn number(&self, number: &str) -> String {
        let (negative, digits) = split_sign(number);
        let out = self.digits(digits, false, false);
        if negative {
            [self.field(b'n', 2), &out].concat()
        } else {
            out
        }
    }

    /// The part `0.456` as `45.6%`.
    pub fn percent(&self, number: &str) -> String {
        let number = shift(number, 2);
        let (negative, digits) = split_sign(&number);
        self.fill(
            self.field(b'n', 7),
            negative,
            &self.digits(digits, false, false),
        )
    }

    /// `12.5` as `€12.50`, for the code of a currency such as `EUR`. How many digits it needs is said by [`Locale::money_digits`].
    pub fn money(&self, number: &str, currency: &str) -> String {
        let symbol = self.named(b'c', currency).unwrap_or(currency);
        let (negative, digits) = split_sign(number);
        // Some have a pattern of their own: `€#` in the English of Europe, `#$#` for 5$00.
        if let Some((_, rest)) = symbol.split_once('#') {
            let mut digits = self.digits(digits, true, false);
            if let Some((mark, _)) = rest.split_once('#') {
                digits = digits.replace(self.money_mark(2, 0), mark);
                return self.fill(&symbol[..symbol.len() - rest.len()], negative, &digits);
            }
            return self.fill(symbol, negative, &digits);
        }
        let mut pattern = self.field(b'$', 0);
        // Letters need a space where a sign doesn't: $5, but CHF 5.
        let before = pattern.find('¤') < pattern.find('#');
        let next = if before {
            symbol.chars().next_back()
        } else {
            symbol.chars().next()
        };
        let letters = next.is_some_and(|c| !is_sign(c));
        if letters && !self.field(b'$', 1).is_empty() {
            pattern = self.field(b'$', 1);
        }
        let mut text = self.fill(pattern, negative, "#");
        if letters {
            text = text.replace("¤#", "¤\u{a0}#").replace("#¤", "#\u{a0}¤");
        }
        text.replace('¤', symbol)
            .replacen('#', &self.digits(digits, true, false), 1)
    }

    /// How many digits after the point a price has: 2 for most currencies.
    pub fn money_digits(currency: &str) -> usize {
        let in_line = |start: &str| {
            SHARED.lines().any(|line| {
                line.strip_prefix(start)
                    .is_some_and(|codes| codes.split(' ').any(|code| code == currency))
            })
        };
        if in_line("digits-0 ") {
            0
        } else if in_line("digits-3 ") {
            3
        } else {
            2
        }
    }

    /// `1234567` as `1.2M`: two digits, or all of up to three before the point.
    pub fn compact(&self, number: &str) -> String {
        let short = self.compact_parts(number);
        let (negative, digits) = split_sign(&short.number);
        let digits = self.digits(digits, false, true);
        if short.pattern.is_empty() {
            return self.fill("#", negative, &digits);
        }
        let pattern = self.choose_form(short.pattern, split_sign(&short.number).1, short.power);
        self.fill(pattern, negative, &digits)
    }

    pub(crate) fn compact_parts(&self, number: &str) -> Compact<'a> {
        if !is_plain(number) {
            return Compact {
                number: number.into(),
                power: 0,
                pattern: "",
            };
        }
        let (_, digits) = split_sign(number);
        let whole = digits
            .split('.')
            .next()
            .unwrap_or("")
            .trim_start_matches('0')
            .len() as i32;
        // Rounding can make a digit more, 999,999 is a million, so there is a second try.
        let mut magnitude = whole - 1;
        loop {
            let (pattern, power) = self.compact_pattern(magnitude);
            let keep = if whole == 0 {
                2
            } else {
                i32::from(magnitude - power < 1)
            };
            let rounded = round(number, keep - power);
            let now = split_sign(&rounded).1.split('.').next().unwrap_or("").len() as i32 - 1;
            if now > magnitude && magnitude >= 0 {
                magnitude = now;
                continue;
            }
            let number = shorten(&shift(&rounded, -power)).to_string();
            return Compact {
                number,
                power: power as u32,
                pattern,
            };
        }
    }

    /// The power of ten and the digits after the point of short numbers with so many digits after the first.
    #[cfg(feature = "data")]
    pub(crate) fn compact_step(&self, magnitude: i32) -> (u32, u32) {
        let (_, power) = self.compact_pattern(magnitude);
        (power as u32, u32::from(magnitude - power < 1))
    }

    /// The pattern for numbers with so many digits after the first, and the power of ten that its word stands for.
    fn compact_pattern(&self, magnitude: i32) -> (&'a str, i32) {
        if magnitude < 3 {
            return ("", 0);
        }
        let mut index = magnitude.min(14) - 3;
        let mut more = 0;
        // A field without anything continues the one before with a digit more.
        while index > 0 && self.field(b'k', index as usize).is_empty() {
            index -= 1;
            more += 1;
        }
        let field = self.field(b'k', index as usize);
        match field.as_bytes().first() {
            Some(digits @ b'1'..=b'9') if field.len() > 1 => {
                let before = i32::from(digits - b'0') + more;
                (&field[1..], magnitude.min(14) + 1 - before)
            }
            _ => ("", 0),
        }
    }

    /// Puts a number into a pattern such as `# %` or `¤ #;¤ -#`, whose second half is for negative ones.
    pub(crate) fn fill(&self, pattern: &str, negative: bool, digits: &str) -> String {
        let (positive, own) = pattern.split_once(';').unwrap_or((pattern, ""));
        let percent = self.field(b'n', 3);
        if !negative {
            return positive.replace('%', percent).replacen('#', digits, 1);
        }
        let minus = self.field(b'n', 2);
        if own.is_empty() {
            return [
                minus,
                &positive.replace('%', percent).replacen('#', digits, 1),
            ]
            .concat();
        }
        own.replace('-', minus)
            .replace('%', percent)
            .replacen('#', digits, 1)
    }

    /// Digits with the marks and the digits of the language.
    fn digits(&self, number: &str, money: bool, compact: bool) -> String {
        if !is_plain(number) {
            return if number == "Infinity" {
                "∞".into()
            } else {
                number.into()
            };
        }
        let (point, group) = if money {
            (self.money_mark(2, 0), self.money_mark(3, 1))
        } else {
            (self.field(b'n', 0), self.field(b'n', 1))
        };
        let second = match self.field(b'$', 4) {
            size if money && !size.is_empty() => size,
            _ => self.field(b'n', 5),
        };
        let second = if second == "2" { 2 } else { 3 };
        // Some languages write 1234 and 12 345.
        let least = if compact {
            2
        } else {
            self.field(b'n', 6).parse().unwrap_or(1)
        };
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        let grouped = whole.len() >= 3 + least;
        let mut out = String::with_capacity(number.len() * 2);
        for (i, digit) in whole.chars().enumerate() {
            let left = whole.len() - i;
            if grouped && i > 0 && left >= 3 && (left - 3) % second == 0 {
                out.push_str(group);
            }
            out.push(digit);
        }
        if !fraction.is_empty() {
            out.push_str(point);
            out.push_str(fraction);
        }
        self.own_digits(out)
    }

    /// The mark in prices, which is that of other numbers in most languages.
    fn money_mark(&self, own: usize, usual: usize) -> &str {
        match self.field(b'$', own) {
            "" => self.field(b'n', usual),
            mark => mark,
        }
    }

    /// With the digits of the language in place of 0 to 9.
    pub(crate) fn own_digits(&self, text: String) -> String {
        let Some(zero) = self.field(b'n', 4).chars().next() else {
            return text;
        };
        let own = |c: char| {
            c.to_digit(10)
                .and_then(|d| char::from_u32(zero as u32 + d))
                .unwrap_or(c)
        };
        text.chars().map(own).collect()
    }

    /// Reads a number as people write it: `1.234,5` in German is `1234.5`. Marks between thousands may be missing, but where they
    /// are they must be right. If it can't be anything else, a point or comma is the start of the fraction, whatever the language
    /// says, because many keyboards have only one of them beside the digits. `1.234,5` is `1234.5` in English, too.
    pub fn read_number(&self, text: &str) -> Option<String> {
        let (point, group) = (self.field(b'n', 0), self.field(b'n', 1));
        let zero = self.field(b'n', 4).chars().next().unwrap_or('0');
        let mut out = String::new();
        let mut plain = String::new();
        for c in text.trim().chars() {
            match c {
                '0'..='9' => plain.push(c),
                _ if (zero as u32..zero as u32 + 10).contains(&(c as u32)) => {
                    plain.push(char::from(b'0' + (c as u32 - zero as u32) as u8));
                }
                '-' | '−' | '\u{2010}'..='\u{2013}' if plain.is_empty() && out.is_empty() => {
                    out.push('-')
                }
                '+' if plain.is_empty() => {}
                // Marks for the direction of writing.
                '\u{200e}' | '\u{200f}' | '\u{61c}' => {}
                ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '\'' | '’' => plain.push(' '),
                _ if point.starts_with(c) => plain.push('.'),
                _ if group.starts_with(c) => plain.push(','),
                '.' | ',' | '٫' => plain.push('.'),
                _ => return None,
            }
        }
        // `1.234.567,89` in English: one comma behind a point, or several points, are the marks of others, who use them the other way round.
        let commas = plain.matches(',').count();
        let is_swapped = match (plain.find('.'), plain.find(',')) {
            (Some(point), Some(comma)) => commas == 1 && point < comma,
            (Some(_), None) => plain.matches('.').count() > 1,
            _ => false,
        };
        if is_swapped {
            let swap = |c: char| match c {
                '.' => ',',
                ',' => '.',
                c => c,
            };
            plain = plain.chars().map(swap).collect();
        }
        // A mark that has other than three digits behind it can't be one between thousands.
        if !plain.contains('.')
            && plain.matches(',').count() == 1
            && plain
                .split_once(',')
                .is_some_and(|(_, after)| after.len() != 3)
        {
            plain = plain.replace(',', ".");
        }
        let (whole, fraction) = plain.split_once('.').unwrap_or((&plain, ""));
        let mut groups = whole.split([',', ' ']);
        let first = groups.next().unwrap_or("");
        let mut digits = first.to_string();
        let rest: Vec<&str> = groups.collect();
        let second = if self.field(b'n', 5) == "2" { 2 } else { 3 };
        for (i, part) in rest.iter().enumerate() {
            let size = if i + 1 == rest.len() { 3 } else { second };
            if part.len() != size || digits.is_empty() {
                return None;
            }
            digits.push_str(part);
        }
        if !fraction.bytes().all(|b| b.is_ascii_digit())
            || (digits.is_empty() && fraction.is_empty())
        {
            return None;
        }
        out.push_str(if digits.is_empty() { "0" } else { &digits });
        if !fraction.is_empty() {
            out.push('.');
            out.push_str(fraction);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GERMAN: &str =
        "po:i=1&v=0\nn,|.|-|%||||# %\n$# ¤||||\ncEUR€|USD$\nk-|-|-|1# Mio.|||1# Mrd.|||1# Bio.||\n";
    const HINDI: &str = "n.|,|-|%||2||#%\n$¤#|¤ #|||\ncINR₹\n";

    #[test]
    fn numbers_are_rounded_exactly() {
        assert_eq!(fixed(2.5, 0), "3");
        assert_eq!(fixed(-2.5, 0), "-3");
        assert_eq!(fixed(1.005, 2), "1.00");
        assert_eq!(fixed(0.5, 0), "1");
        assert_eq!(fixed(-0.4, 0), "0");
        assert_eq!(fixed(999.999, 2), "1000.00");
        assert_eq!(fixed(1e21, 1), "1000000000000000000000.0");
        assert_eq!(fixed(5e-324, 3), "0.000");
        assert_eq!(fixed(f64::NEG_INFINITY, 3), "-Infinity");
        assert_eq!(round("1250", -2), "1300");
        assert_eq!(round("49", -2), "0");
        assert_eq!(round("51", -2), "100");
        assert_eq!(round("9.5", 0), "10");
        assert_eq!(
            [
                shift("0.456", 2),
                shift("-1234", -3),
                shift("5", 2),
                shift("0.05", 2)
            ],
            ["45.6", "-1.234", "500", "5"]
        );
        assert_eq!(
            [shorten("1.50"), shorten("2.00"), shorten("100")],
            ["1.5", "2", "100"]
        );
    }

    #[test]
    fn numbers_have_the_marks_of_a_language() {
        let de = Locale::new(GERMAN, "de");
        assert_eq!(de.number("-1234567.891"), "-1.234.567,891");
        assert_eq!(de.number("Infinity"), "∞");
        assert_eq!(de.percent("0.456"), "45,6 %");
        assert_eq!(de.money("-1234.50", "EUR"), "-1.234,50 €");
        assert_eq!(de.money("5.00", "CHF"), "5,00 CHF");
        let hi = Locale::new(HINDI, "hi");
        assert_eq!(hi.number("12345678"), "1,23,45,678");
        assert_eq!(hi.money("5.00", "INR"), "₹5.00");
        assert_eq!(hi.money("5.00", "USD"), "USD 5.00");
        assert_eq!(
            [
                Locale::money_digits("JPY"),
                Locale::money_digits("EUR"),
                Locale::money_digits("KWD")
            ],
            [0, 2, 3]
        );
    }

    #[test]
    fn short_numbers_change_their_word_when_they_are_rounded() {
        let de = Locale::new(GERMAN, "de");
        let compact = |number| de.compact(number);
        assert_eq!(
            ["0", "0.25", "5.66", "12.3", "999.4"].map(compact),
            ["0", "0,25", "5,7", "12", "999"]
        );
        assert_eq!(
            ["1234", "12345", "999999"].map(compact),
            ["1234", "12.345", "999.999"]
        );
        assert_eq!(
            ["1234567", "12345678", "999499999", "999500000"].map(compact),
            ["1,2 Mio.", "12 Mio.", "999 Mio.", "1 Mrd."]
        );
        assert_eq!(
            ["-1950000", "123456789012345678"].map(compact),
            ["-2 Mio.", "123.457 Bio."]
        );
    }

    #[test]
    fn people_write_numbers_in_many_ways() {
        let de = Locale::new(GERMAN, "de");
        let read = |text| de.read_number(text);
        for (text, number) in [
            ("1.234,5", "1234.5"),
            ("1234,5", "1234.5"),
            ("12.50", "12.50"),
            ("1.234", "1234"),
            (" −7 ", "-7"),
            ("1 234 567", "1234567"),
            (",5", "0.5"),
            ("+3", "3"),
            ("1,234.5", "1234.5"),
            ("1,234,567", "1234567"),
        ] {
            assert_eq!(read(text).as_deref(), Some(number), "{text}");
        }
        for text in [
            "", "-", "1.23.456", "1,2,3", "1.2345,6", "12a", "1-2", ".123.456",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        let hi = Locale::new(HINDI, "hi");
        assert_eq!(
            hi.read_number("1,23,45,678.9").as_deref(),
            Some("12345678.9")
        );
        assert_eq!(hi.read_number("12,345,678"), None);
        assert_eq!(hi.read_number("12,5").as_deref(), Some("12.5"));
        assert_eq!(hi.read_number("12.345,60").as_deref(), Some("12345.60"));
        assert_eq!(hi.read_number("24.12.2026"), None);
    }
}
