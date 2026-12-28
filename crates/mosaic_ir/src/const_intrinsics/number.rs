//! Numbers to and from text, and rounding.

use crate::Dim;

/// `float` as text, the same as JavaScript's `Number.prototype.toString`: the shortest digits that read back as the same
/// number, without an exponent from `1e-6` up to `1e21`. Both zeros give `0`.
pub fn float_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if value == 0.0 {
        return "0".into();
    }
    let (digits, exponent) = shortest_digits(value.abs());
    let text = place_digits(&digits, exponent);
    if value < 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// `float32` as text, by the same rules with the shortest digits that read back as the same `float32`: `0.1` and not
/// `0.10000000149011612`.
pub fn float32_to_string(value: f32) -> String {
    let size = f64::from(value.abs());
    if size > 0.0 && size.is_finite() {
        for digits in 0..9 {
            // Of two that are as near, this takes the even one, as everybody does.
            let text = format!("{size:.digits$e}");
            let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
            let number: String = mantissa.chars().filter(char::is_ascii_digit).collect();
            let number: u64 = number.parse().unwrap_or(0);
            let exponent = exponent.parse::<i32>().unwrap_or(0) - digits as i32;
            // Below a power of two, numbers are closer. Then the nearest digits can be another number, but not the next ones.
            for number in [number, number + 1] {
                let near: f64 = format!("{number}e{exponent}").parse().unwrap_or(0.0);
                if near as f32 == value.abs() {
                    return float_to_string(near.copysign(value.into()));
                }
            }
        }
    }
    float_to_string(value.into())
}

/// The shortest digits that identify a positive number, and the power of ten of the first one.
fn shortest_digits(value: f64) -> (String, i32) {
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = even_digits(value, &digits, exponent).unwrap_or(digits);
    (digits, exponent.parse().unwrap_or(0))
}

/// Of two texts that are as near and as short, such as `900719925474099.2` and `….3` for a number in the middle, everybody takes the one whose
/// last digit is even. The library of Rust doesn't. Gives the other digits if it took the odd one.
fn even_digits(value: f64, digits: &str, exponent: &str) -> Option<String> {
    // Numbers in the middle of two short texts have many digits.
    if digits.len() < 15 || digits.as_bytes()[digits.len() - 1].is_multiple_of(2) {
        return None;
    }
    let written = |digits: &str| format!("{}.{}e{exponent}", &digits[..1], &digits[1..]);
    // Far more digits than any other number needs to differ from the middle.
    let exact = format!("{value:.*e}", digits.len() + 60);
    let exact: String = exact.chars().filter(char::is_ascii_digit).collect();
    let rest = &exact[digits.len()..digits.len() + 60];
    if !rest.starts_with('5') || rest[1..].contains(|c| c != '0') {
        return None;
    }
    let below = &exact[..digits.len()];
    let other = if below == digits {
        (below.parse::<u64>().ok()? + 1).to_string()
    } else {
        below.to_owned()
    };
    let is_right = other.len() == digits.len() && written(&other).parse() == Ok(value);
    is_right.then_some(other)
}

/// Writes digits whose first one stands for `10^exponent`, by the rules of JavaScript.
fn place_digits(digits: &str, exponent: i32) -> String {
    let count = digits.len() as i32;
    let point = exponent + 1;
    if (count..=21).contains(&point) {
        format!("{digits}{}", "0".repeat((point - count) as usize))
    } else if (1..=21).contains(&point) {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    } else if (-5..=0).contains(&point) {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{first}{dot}{rest}e{sign}{}", exponent.abs())
    }
}

/// A dimension as text: its number followed by its unit, as in source. `16px`, `2fr`, `90deg`; durations are always in
/// milliseconds: `300ms`; ratios are percentages, made by moving the point of the shortest digits, so 0.07 gives `7%`.
/// [`Dim::Bytes`] holds an integer and prints as one followed by `b`.
pub fn dimension_to_string(dim: Dim, value: f64) -> String {
    let unit = match dim {
        Dim::Px => "px",
        Dim::Fr => "fr",
        Dim::Deg => "deg",
        Dim::Duration => "ms",
        Dim::Bytes => "b",
        Dim::Ratio if value == 0.0 || !value.is_finite() => "%",
        Dim::Ratio => {
            let (digits, exponent) = shortest_digits(value.abs());
            let sign = if value < 0.0 { "-" } else { "" };
            return format!("{sign}{}%", place_digits(&digits, exponent + 2));
        }
    };
    format!("{}{unit}", float_to_string(value))
}

/// `float.fixed`: exactly `digits` decimals. Rounds the exact value of the number, halves away from zero, so `2.5` gives `3` and
/// `1.005` (which is slightly less than that) gives `1.00`. There is no `-` in front of zeros. `None`, meaning that the program stops, when
/// `digits` is outside 0 to 100. Not-a-number and infinities print as in [`float_to_string`].
pub fn fixed(value: f64, digits: i32) -> Option<String> {
    if !(0..=100).contains(&digits) {
        return None;
    }
    if !value.is_finite() {
        return Some(float_to_string(value));
    }
    let digits = digits as usize;
    // Every finite number has a finite decimal expansion. Written out in full, rounding it is exact.
    let exact = format!("{:.*}", expansion_length(value), value.abs());
    let (whole, fraction) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut out: Vec<u8> = whole.bytes().collect();
    out.extend(fraction.bytes().chain(std::iter::repeat(b'0')).take(digits));
    if fraction.as_bytes().get(digits).is_some_and(|d| *d >= b'5') {
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                break;
            }
            i -= 1;
            if out[i] == b'9' {
                out[i] = b'0';
            } else {
                out[i] += 1;
                break;
            }
        }
    }
    let point = out.len() - digits;
    let mut text = String::with_capacity(out.len() + 2);
    if value < 0.0 && out.iter().any(|d| *d != b'0') {
        text.push('-');
    }
    for (i, d) in out.iter().enumerate() {
        if i == point {
            text.push('.');
        }
        text.push(char::from(*d));
    }
    Some(text)
}

/// How many decimals write a finite number exactly: one per binary place after the point.
fn expansion_length(value: f64) -> usize {
    let bits = value.to_bits();
    let exponent = (bits >> 52 & 0x7ff) as i32;
    let mantissa = bits & ((1 << 52) - 1);
    let (mantissa, exponent) = if exponent == 0 {
        (mantissa, -1074)
    } else {
        (mantissa | 1 << 52, exponent - 1075)
    };
    if mantissa == 0 {
        return 0;
    }
    (-(exponent + mantissa.trailing_zeros() as i32)).max(0) as usize
}

/// `int.parse` and `int64.parse`: an optional `+` or `-` and decimal digits, nothing else. `None` (`none`) for other text and for values
/// outside `least` to `greatest`.
pub fn parse_int(text: &str, least: i64, greatest: i64) -> Option<i64> {
    let (negative, digits) = match text.as_bytes() {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        all => (false, all),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: i64 = 0;
    for d in digits {
        if !d.is_ascii_digit() {
            return None;
        }
        // Counting down reaches the least value, which has no positive counterpart.
        value = value.checked_mul(10)?.checked_sub(i64::from(d - b'0'))?;
    }
    if !negative {
        value = value.checked_neg()?;
    }
    (least..=greatest).contains(&value).then_some(value)
}

/// `float.parse`: an optional sign, digits, optionally a point with more digits, and optionally an exponent: `-12.5e-3`. On one side of
/// the point, digits may be missing, as people type `5.` on the way to `5.5`. Gives the nearest `float`, which is an infinity for something like `1e999`. `None` (`none`) for other text.
pub fn parse_float(text: &str) -> Option<f64> {
    fn digits(text: &str) -> Option<&str> {
        let end = text
            .bytes()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(text.len());
        (end > 0).then(|| &text[end..])
    }
    let unsigned = |text: &'_ str| text.strip_prefix(['+', '-']).unwrap_or(text).len();
    let number = &text[text.len() - unsigned(text)..];
    let whole = digits(number);
    let mut rest = whole.unwrap_or(number);
    match rest.strip_prefix('.') {
        Some(fraction) if whole.is_some() => rest = digits(fraction).unwrap_or(fraction),
        Some(fraction) => rest = digits(fraction)?,
        None => _ = whole?,
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        rest = digits(&exponent[exponent.len() - unsigned(exponent)..])?;
    }
    if !rest.is_empty() {
        return None;
    }
    text.parse().ok()
}

fn to_int(value: f64) -> Option<i32> {
    (f64::from(i32::MIN)..=f64::from(i32::MAX))
        .contains(&value)
        .then_some(value as i32)
}

/// `int64.from`: the value of a whole number in range. `-0.0` gives 0.
pub fn int64_from_float(value: f64) -> Option<i64> {
    // The greatest `int64` isn't a `float`; the next one is 2 to the power of 63.
    let end = 9_223_372_036_854_775_808.0;
    (value.floor() == value && (-end..end).contains(&value)).then_some(value as i64)
}

/// `int.from`: the same number as an `int`, or `None` (`none`) when it has a fraction, is out of range or isn't a number.
pub fn int_from_float(value: f64) -> Option<i32> {
    to_int(value).filter(|i| f64::from(*i) == value)
}
/// `float.to_bits`. NaN has one pattern, whatever computed it.
pub fn float_bits(value: f64) -> u64 {
    let value = if value.is_nan() { f64::NAN } else { value };
    value.to_bits()
}
/// `float32.to_bits`, in the same way.
pub fn float32_bits(value: f32) -> u32 {
    let value = if value.is_nan() { f32::NAN } else { value };
    value.to_bits()
}
/// `float.round`: the nearest whole number, halves away from zero. `None`: stops.
pub fn round(value: f64) -> Option<i32> {
    to_int(value.round())
}
/// `float.floor`: the largest whole number not above. `None`: stops.
pub fn floor(value: f64) -> Option<i32> {
    to_int(value.floor())
}
/// `float.ceil`: the smallest whole number not below. `None`: stops.
pub fn ceil(value: f64) -> Option<i32> {
    to_int(value.ceil())
}
/// `float.truncate`: without the fraction. `None`: stops.
pub fn truncate(value: f64) -> Option<i32> {
    to_int(value.trunc())
}

/// The value of a number in JSON or in the head of a text if it is a whole one, however it is written: `1e3` is 1000. Numbers with more than 30 digits
/// are left out: they fit no type.
pub fn parse_whole(written: &str) -> Option<i128> {
    let (sign, digits) = match written.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, written.strip_prefix('+').unwrap_or(written)),
    };
    if digits.len() < 20 && digits.bytes().all(|b| b.is_ascii_digit()) {
        return digits.parse::<i128>().ok().map(|value| sign * value);
    }
    let (number, exponent) = digits.split_once(['e', 'E']).unwrap_or((digits, "0"));
    let (before, after) = number.split_once('.').unwrap_or((number, ""));
    let all = format!("{before}{after}");
    let digits = all.trim_start_matches('0');
    let short = digits.trim_end_matches('0');
    if short.is_empty() {
        return Some(0);
    }
    // An exponent that doesn't fit is far too large or small. Texts have less than 2^31 digits.
    let far = if exponent.starts_with('-') {
        i64::MIN / 2
    } else {
        i64::MAX / 2
    };
    let exponent = exponent
        .parse::<i64>()
        .unwrap_or(far)
        .clamp(i64::MIN / 2, i64::MAX / 2);
    let zeros = exponent - after.len() as i64 + (digits.len() - short.len()) as i64;
    if zeros < 0 || short.len() as i64 + zeros > 30 {
        return None;
    }
    let value: i128 = short.parse().ok()?;
    Some(sign * value * 10_i128.pow(zeros as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::excessive_precision,
        reason = "these are exactly in the middle"
    )]
    fn floats_print_as_in_javascript() {
        // Results of `String(x)` in V8.
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1, "0.1"),
            (0.1 + 0.2, "0.30000000000000004"),
            (100.0, "100"),
            (123_456_789.0, "123456789"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (0.000_001, "0.000001"),
            (0.000_000_1, "1e-7"),
            (0.000_001_234, "0.000001234"),
            (1.234e-7, "1.234e-7"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (4.35, "4.35"),
            // In the middle of two texts.
            (900_719_925_474_099.25, "900719925474099.2"),
            (900_719_925_474_099.75, "900719925474099.8"),
            (-900_719_925_474_098.25, "-900719925474098.2"),
            (900_719_925_474_098.75, "900719925474098.8"),
            (f64::from(0.1f32), "0.10000000149011612"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(float_to_string(value), text);
        }
    }

    #[test]
    fn printing_reads_back() {
        let mut state = 7u64;
        for _ in 0..100_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963);
            let value = f64::from_bits(state ^ state >> 29);
            if value.is_finite() {
                let text = float_to_string(value);
                assert_eq!(text.parse::<f64>().unwrap(), value, "{text}");
            }
        }
    }

    #[test]
    fn dimensions() {
        assert_eq!(dimension_to_string(Dim::Px, 16.0), "16px");
        assert_eq!(dimension_to_string(Dim::Duration, 1500.0), "1500ms");
        assert_eq!(dimension_to_string(Dim::Bytes, 4096.0), "4096b");
        for (ratio, text) in [
            (0.0, "0%"),
            (0.5, "50%"),
            (0.07, "7%"),
            (0.29, "29%"),
            (-1.2, "-120%"),
            (0.001, "0.1%"),
            (1.0 / 3.0, "33.33333333333333%"),
        ] {
            assert_eq!(dimension_to_string(Dim::Ratio, ratio), text);
        }
    }

    #[test]
    fn fixed_rounds_exactly() {
        for (value, digits, text) in [
            (2.5, 2, "2.50"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (0.5, 0, "1"),
            (1.005, 2, "1.00"),
            (1.45, 1, "1.4"),
            (8.345, 2, "8.35"),
            (0.125, 2, "0.13"),
            (-0.001, 2, "0.00"),
            (999.999, 2, "1000.00"),
            (9.5, 0, "10"),
            (0.0, 3, "0.000"),
            (-0.0, 0, "0"),
            (1e21, 1, "1000000000000000000000.0"),
            (123.456, 10, "123.4560000000"),
            (f64::NAN, 1, "NaN"),
        ] {
            assert_eq!(fixed(value, digits).as_deref(), Some(text), "{value}");
        }
        assert_eq!(fixed(5e-324, 100).unwrap().len(), 102);
        assert_eq!(fixed(1.0, 101), None);
        assert_eq!(fixed(1.0, -1), None);
        // Where there is no tie, the standard formatter agrees.
        let mut state = 3u64;
        for _ in 0..20_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let value = (state >> 20) as f64 / 7919.0 / 1024.0;
            assert_eq!(fixed(value, 3).unwrap(), format!("{value:.3}"));
        }
    }

    #[test]
    fn parsing() {
        let int = |text| parse_int(text, i32::MIN.into(), i32::MAX.into());
        assert_eq!(int("42"), Some(42));
        assert_eq!(int("+7"), Some(7));
        assert_eq!(int("-2147483648"), Some(-2_147_483_648));
        assert_eq!(int("2147483648"), None);
        assert_eq!(
            parse_int("-9223372036854775808", i64::MIN, i64::MAX),
            Some(i64::MIN)
        );
        assert_eq!(parse_int("9223372036854775808", i64::MIN, i64::MAX), None);
        for bad in ["", "-", "1.0", " 1", "1 ", "0x1", "--1", "1_000", "٣"] {
            assert_eq!(int(bad), None, "{bad:?}");
        }
        assert_eq!(parse_float("-12.5e-3"), Some(-0.0125));
        assert_eq!(parse_float("7"), Some(7.0));
        assert_eq!(parse_float("1E+2"), Some(100.0));
        assert_eq!(parse_float("1e999"), Some(f64::INFINITY));
        assert_eq!(parse_float("5."), Some(5.0));
        assert_eq!(parse_float("-.5"), Some(-0.5));
        assert_eq!(parse_float("5.e2"), Some(500.0));
        for bad in [
            "", ".", "-.", ".e5", "+", "e5", "1e", "1e+", "inf", "NaN", "infinity", "1.5.2", " 1",
        ] {
            assert_eq!(parse_float(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn short_texts_of_float32() {
        for (value, text) in [
            (0.1, "0.1"),
            (-37.777_78, "-37.77778"),
            (16_777_216.0, "16777216"),
            (123_456_790.0, "123456790"),
            (1e10, "10000000000"),
            (f32::MAX, "3.4028235e+38"),
            (f32::MIN_POSITIVE, "1.1754944e-38"),
            (1e-45, "1e-45"),
            // In the middle of `…2.2` and `…2.3`, and of `…2.7` and `…2.8`.
            (2_097_152.0 + 0.25, "2097152.2"),
            (2_097_152.0 + 0.75, "2097152.8"),
            // A power of two for which the nearest 8 digits are another number.
            (9.223_372e18, "9223372000000000000"),
            (-0.0, "0"),
            (f32::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(float32_to_string(value), text);
        }
        assert_eq!(float32_to_string(f32::NAN), "NaN");
        // The library of Rust finds as few digits, and they are the same number.
        let mut bits = 1u32;
        while bits < f32::INFINITY.to_bits() {
            let value = f32::from_bits(bits);
            let text = float32_to_string(value);
            assert_eq!(text.parse::<f32>(), Ok(value), "{value:e}");
            let count = |text: &str| {
                let digits = text.split('e').next().unwrap_or_default().replace('.', "");
                digits.trim_matches('0').len()
            };
            assert_eq!(count(&text), count(&format!("{value:e}")), "{value:e}");
            bits += if bits & 0x7f_ffff < 4 { 1 } else { 28_657 };
        }
        for exponent in 1..255 {
            let value = f32::from_bits(exponent << 23);
            assert_eq!(float32_to_string(value).parse::<f32>(), Ok(value));
        }
    }

    #[test]
    fn rounding() {
        assert_eq!(round(2.5), Some(3));
        assert_eq!(round(-2.5), Some(-3));
        assert_eq!(round(0.499_999_999_999_999_94), Some(0));
        assert_eq!(floor(-0.5), Some(-1));
        assert_eq!(ceil(-0.5), Some(0));
        assert_eq!(truncate(2_147_483_647.9), Some(i32::MAX));
        assert_eq!(truncate(-2_147_483_648.9), Some(i32::MIN));
        assert_eq!(round(2_147_483_647.5), None);
        assert_eq!(floor(f64::NAN), None);
        assert_eq!(int_from_float(3.0), Some(3));
        assert_eq!(int_from_float(-0.0), Some(0));
        assert_eq!(int_from_float(3.5), None);
        assert_eq!(int_from_float(1e10), None);
    }

    #[test]
    fn whole_numbers() {
        for (written, value) in [
            ("0", Some(0)),
            ("-0", Some(0)),
            ("+0", Some(0)),
            ("+12", Some(12)),
            ("-0.0e5", Some(0)),
            ("0e99999999999999999999", Some(0)),
            ("12", Some(12)),
            ("-12.00", Some(-12)),
            ("1e3", Some(1000)),
            ("1E+3", Some(1000)),
            ("1200e-2", Some(12)),
            ("0.5e1", Some(5)),
            ("0.05e1", None),
            ("5.5", None),
            ("1e-1", None),
            ("9007199254740993.0", Some(9_007_199_254_740_993)),
            ("18446744073709551615", Some(18_446_744_073_709_551_615)),
            ("1e400", None),
            ("1e99999999999999999999", None),
            ("1e-99999999999999999999", None),
        ] {
            assert_eq!(parse_whole(written), value, "{written}");
        }
    }
}
