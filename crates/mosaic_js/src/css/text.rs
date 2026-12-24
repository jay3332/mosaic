//! The shortest text of numbers and colors.

use std::fmt::Write as _;

/// A number as CSS and JavaScript read it: `.5`, `-12`, `1e9`. Styles have `f32`, so nothing finer is written.
pub fn number(value: f64) -> String {
    let value = value as f32;
    if value == 0.0 || value.is_nan() {
        return "0".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "1e9" } else { "-1e9" }.into();
    }
    let mut text = value.to_string();
    if let Some(rest) = text.strip_prefix("0.") {
        text = format!(".{rest}");
    } else if let Some(rest) = text.strip_prefix("-0.") {
        text = format!("-.{rest}");
    }
    let zeros = text.len() - text.trim_end_matches('0').len();
    if zeros > 2 && !text.contains('.') {
        text.truncate(text.len() - zeros);
        let _ = write!(text, "e{zeros}");
    }
    // Very small numbers have many zeros in front.
    let digits = text.trim_start_matches('-').strip_prefix('.');
    if let Some(digits) = digits {
        let zeros = digits.len() - digits.trim_start_matches('0').len();
        let rest = &digits[zeros..];
        let short = format!("{rest}e-{}", digits.len());
        if short.len() < digits.len() + 1 {
            let sign = if text.starts_with('-') { "-" } else { "" };
            return format!("{sign}{short}");
        }
    }
    text
}

/// A length: `0` or `12px`.
pub fn px(value: f64) -> String {
    unit(value, "px")
}

/// A part of something, given as 0 to 1: `0` or `50%`.
pub fn percent(part: f64) -> String {
    unit(part * 100.0, "%")
}

/// A number with a unit, which a length of 0 doesn't need.
fn unit(value: f64, unit: &str) -> String {
    match number(value).as_str() {
        "0" => "0".into(),
        text => format!("{text}{unit}"),
    }
}

/// Seconds, from milliseconds: `.12s`.
pub fn seconds(ms: f64) -> String {
    let (short, long) = (number(ms / 1000.0) + "s", number(ms) + "ms");
    if long.len() < short.len() {
        long
    } else {
        short
    }
}

/// Names of colors that are shorter than the digits.
const NAMES: &[(u32, &str)] = &[
    (0xff0000, "red"),
    (0xd2b48c, "tan"),
    (0x808080, "gray"),
    (0x008000, "green"),
    (0x4b0082, "indigo"),
    (0xfffff0, "ivory"),
    (0xf0e68c, "khaki"),
    (0xfaf0e6, "linen"),
    (0x800000, "maroon"),
    (0x000080, "navy"),
    (0x808000, "olive"),
    (0xffa500, "orange"),
    (0xda70d6, "orchid"),
    (0xcd853f, "peru"),
    (0xffc0cb, "pink"),
    (0xdda0dd, "plum"),
    (0x800080, "purple"),
    (0xfa8072, "salmon"),
    (0xa0522d, "sienna"),
    (0xc0c0c0, "silver"),
    (0xfffafa, "snow"),
    (0x008080, "teal"),
    (0xff6347, "tomato"),
    (0xee82ee, "violet"),
    (0xf5deb3, "wheat"),
    (0xf0ffff, "azure"),
    (0xf5f5dc, "beige"),
    (0xffe4c4, "bisque"),
    (0xa52a2a, "brown"),
    (0xff7f50, "coral"),
    (0xffd700, "gold"),
];

/// A color, given as `0xRRGGBBAA`: `#abc`, `#123456`, `#0008`, `red`.
pub fn color(rgba: u32) -> String {
    let name = |(rgb, _): &&(u32, &str)| rgba == rgb << 8 | 0xff;
    if let Some((_, name)) = NAMES.iter().find(name) {
        return (*name).into();
    }
    let digits = format!("{rgba:08x}");
    let digits = digits.strip_suffix("ff").unwrap_or(&digits);
    let (pairs, one) = (digits.as_bytes().chunks(2), |pair: &[u8]| pair[0] as char);
    if pairs.clone().all(|pair| pair[0] == pair[1]) {
        return format!("#{}", pairs.map(one).collect::<String>());
    }
    format!("#{digits}")
}

/// A string between quotes, for CSS.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            // A hexadecimal escape ends at a space in CSS.
            c if c < ' ' || c == '<' => {
                let _ = write!(out, "\\{:x} ", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_exact() {
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (0.5, ".5"),
            (-0.25, "-.25"),
            (12.0, "12"),
            (12.8, "12.8"),
            (1200.0, "1200"),
            (100_000.0, "1e5"),
            (1e9, "1e9"),
            (0.001, ".001"),
            (0.0001, "1e-4"),
            (-0.000_012, "-12e-6"),
            (f64::NAN, "0"),
        ] {
            assert_eq!(number(value), text);
        }
        for value in [1.0 / 3.0, 1e-7, 123.456, 9_999_999.0, 65536.0, 0.1 + 0.2] {
            assert_eq!(number(value).parse::<f32>(), Ok(value as f32), "{value}");
        }
        assert_eq!((px(0.0), px(1.5)), ("0".into(), "1.5px".into()));
        assert_eq!(percent(0.6), "60%");
        assert_eq!(
            (seconds(120.0), seconds(5.0)),
            (".12s".into(), "5ms".into())
        );
    }

    #[test]
    fn colors_are_short() {
        for (rgba, text) in [
            (0xffff_ffff, "#fff"),
            (0xff00_00ff, "red"),
            (0x0000_0000, "#0000"),
            (0x1122_3344, "#1234"),
            (0x1122_3345, "#11223345"),
            (0x123456ff, "#123456"),
        ] {
            assert_eq!(color(rgba), text);
        }
    }

    #[test]
    fn strings_cant_end_early() {
        assert_eq!(quoted("a\"b\\\n</style>"), r#""a\"b\\\a \3c /style>""#);
    }
}
