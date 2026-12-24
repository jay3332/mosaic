//! Numbers and texts as they are written in JavaScript.

use std::borrow::Cow;

use mosaic_ir::const_intrinsics::float_to_string;

/// The shortest way to write a number, or the usual one for people.
pub fn number(x: f64, pretty: bool) -> Cow<'static, str> {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return match (pretty, x > 0.0) {
            (true, true) => "Infinity".into(),
            (true, false) => "-Infinity".into(),
            (false, true) => "1/0".into(),
            (false, false) => "-1/0".into(),
        };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let usual = float_to_string(x);
    if pretty {
        return usual.into();
    }
    let (minus, digits) = match usual.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", usual.as_str()),
    };
    let mut best = digits.strip_prefix('0').filter(|d| d.starts_with('.'));
    let with_power: String;
    if best.is_none() {
        best = Some(digits);
    }
    // `1000` is `1e3`, `.00012` is `12e-5`.
    let (whole, power) = match digits.split_once('e') {
        Some((whole, power)) => (whole, power.parse().unwrap_or(0)),
        None => (digits, 0_i32),
    };
    let (before, after) = whole.split_once('.').unwrap_or((whole, ""));
    let all = format!("{before}{after}");
    let first = all.trim_start_matches('0');
    let last = first.trim_end_matches('0');
    let power = power - after.len() as i32 + (first.len() - last.len()) as i32;
    if power != 0 {
        with_power = format!("{last}e{power}");
        if with_power.len() < best.map_or(0, str::len) {
            best = Some(&with_power);
        }
    }
    format!("{minus}{}", best.unwrap_or(digits)).into()
}

/// A text in quotes that is the name of a property, which can't be a template.
pub fn key(text: &str, pretty: bool) -> String {
    let [quote, other] = if pretty { ['\'', '"'] } else { ['"', '\''] };
    let quote = if text.contains(quote) { other } else { quote };
    let mut out = String::from(quote);
    escape(text, quote, &mut out);
    out.push(quote);
    out
}

/// A text in quotes.
pub fn string(text: &str, pretty: bool) -> String {
    let count = |quote: char| text.matches(quote).count();
    let mut quote = if pretty { '\'' } else { '"' };
    let others = if pretty { ['"', '`'] } else { ['\'', '`'] };
    if text.contains([quote, '\n']) {
        // A line break takes one character less in a template, but `${` one more.
        let cost = |q: char| {
            count(q)
                + if q == '`' {
                    text.matches("${").count()
                } else {
                    count('\n')
                }
        };
        for other in others {
            if cost(other) < cost(quote) {
                quote = other;
            }
        }
    }
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    escape(text, quote, &mut out);
    out.push(quote);
    out
}

/// The text between two parts of a template.
pub fn template(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape(text, '`', &mut out);
    out
}

fn escape(text: &str, quote: char, out: &mut String) {
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' if quote != '`' => out.push_str("\\n"),
            // Templates would turn it into a line feed.
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '\u{feff}' => out.push_str("\\ufeff"),
            '\0' => {
                // `\01` would be something else.
                let digit = chars.peek().is_some_and(|(_, c)| c.is_ascii_digit());
                out.push_str(if digit { "\\x00" } else { "\\0" });
            }
            // The program can stand in the page itself.
            '/' if text[..i].ends_with('<')
                && text[i + 1..]
                    .get(..6)
                    .is_some_and(|t| t.eq_ignore_ascii_case("script")) =>
            {
                out.push_str("\\/");
            }
            '!' if text[..i].ends_with('<') && text[i + 1..].starts_with("--") => {
                out.push_str("\\!");
            }
            '$' if quote == '`' && text[i + 1..].starts_with('{') => out.push_str("\\$"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
}

/// Whether a property can be written without quotes.
pub fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '_' | '$'))
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$'))
}

/// Whether it is a number that is written the same way.
pub fn is_index(text: &str) -> bool {
    text.len() < 10
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0') && !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_numbers() {
        for (x, short) in [
            (1.0, "1"),
            (0.5, ".5"),
            (-0.5, "-.5"),
            (1000.0, "1e3"),
            (1200.0, "1200"),
            (12000.0, "12e3"),
            (0.00012, "12e-5"),
            (0.001, ".001"),
            (1e21, "1e21"),
            (1.5e300, "15e299"),
            (2_147_483_648.0, "2147483648"),
            (f64::MIN_POSITIVE, "22250738585072014e-324"),
            (5e-324, "5e-324"),
            (f64::MAX, "17976931348623157e292"),
            (-0.0, "-0"),
        ] {
            assert_eq!(number(x, false), short);
            let read: f64 = short.parse().unwrap();
            assert_eq!(read.to_bits(), x.to_bits(), "{short}");
        }
    }

    #[test]
    fn texts() {
        assert_eq!(string("it's", false), "\"it's\"");
        assert_eq!(string("say \"it's\"", false), "`say \"it's\"`");
        assert_eq!(string("a\nb", false), "`a\nb`");
        assert_eq!(string("a\n${b", false), "\"a\\n${b\"");
        assert_eq!(
            string("\0\u{31}</SCRIPT><!--", false),
            "\"\\x001<\\/SCRIPT><\\!--\""
        );
        assert_eq!(string("a\\b", true), "'a\\\\b'");
        assert_eq!(template("`${a}$"), "\\`\\${a}$");
    }
}
