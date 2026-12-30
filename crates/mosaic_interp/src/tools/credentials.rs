//! What says in a request who somebody is: some headers, and the password in an address. Tools hide it, whoever has put it there.
//!
//! Unlike what [`Secrets`] knows, this is found by what stands in front of it, so it is only hidden there. What a program takes out of a header and
//! shows elsewhere is told, and so is the query of an address, in which any name can be that of a token.

use std::borrow::Cow;

use crate::runtime::{HIDDEN, Secrets};

/// The headers whose values nobody hears, in lower case.
const HEADERS: [&str; 4] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
];

/// A text of a program for others: without what [`Secrets`] knows, and without the credentials of requests.
pub fn without_secrets<'a>(secrets: &Secrets, text: &'a str) -> Cow<'a, str> {
    let mut out = secrets.hide(text);
    for hide in [without_headers, without_passwords] {
        if let Some(new) = hide(&out) {
            out = Cow::Owned(new);
        }
    }
    out
}

/// The same in place.
pub fn hide_secrets(secrets: &Secrets, text: &mut String) {
    let hidden = match without_secrets(secrets, text) {
        Cow::Owned(hidden) => hidden,
        Cow::Borrowed(_) => return,
    };
    *text = hidden;
}

/// Whether what is at this place of a value is hidden: `.headers["Cookie"]`.
pub fn is_credential(at: &str) -> bool {
    let name = at.strip_suffix("\"]");
    name.is_some_and(|name| name.rsplit('"').next().is_some_and(is_header))
}

fn is_header(name: &str) -> bool {
    HEADERS
        .iter()
        .any(|header| name.eq_ignore_ascii_case(header))
}

/// The text without the values of those headers, as programs and JSON write them: `"Cookie": "a=1"`. Nothing if there is none.
fn without_headers(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut done = 0;
    for (at, _) in text.match_indices("\":") {
        // JSON can stand in a text of its own, and has `\"` for each `"` then.
        let named = text[..at].trim_end_matches('\\');
        let mark = &text[named.len()..=at];
        let name = named.rsplit('"').next().unwrap_or_default();
        let value = text[at + 2..].trim_start();
        let start = text.len() - value.len();
        if start < done || !is_header(name) || !value.starts_with(mark) {
            continue;
        }
        let inside = start + mark.len();
        out.push_str(&text[done..start]);
        out.push_str(HIDDEN);
        done = match end_of(&text[inside..], mark.len() - 1) {
            Some(end) => inside + end,
            // A long value was cut.
            None => text.trim_end_matches('…').len(),
        };
    }
    (done > 0).then(|| out + &text[done..])
}

/// Where a text ends that is in quotes, behind the last one. In front of the quotes at its ends are so many `\`.
fn end_of(text: &str, slashes: usize) -> Option<usize> {
    let mut quotes = text.match_indices('"').filter(|(at, _)| {
        let before = &text[..*at];
        let count = before.len() - before.trim_end_matches('\\').len();
        // Those inside have more of them.
        count >= slashes && (count - slashes).is_multiple_of(2 * (slashes + 1))
    });
    quotes.next().map(|(at, _)| at + 1)
}

/// The text without passwords in addresses: `https://ana:hunter2@example.com`. Nothing if there is none.
fn without_passwords(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut done = 0;
    for (at, sign) in text.match_indices("://") {
        let start = at + sign.len();
        let ends = |c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '\\' | '"');
        let host = text[start..].split(ends).next().unwrap_or_default();
        // A long value was cut in front of the `@`, unless this is a port.
        let is_password = |cut: &&str| !cut.bytes().all(|byte| byte.is_ascii_digit());
        let password = match host.rsplit_once('@') {
            Some((person, _)) => person.split_once(':').map(|(_, password)| password),
            None if host.starts_with('[') => None,
            None => (host.split_once(':'))
                .and_then(|(_, rest)| rest.split_once('…'))
                .map(|(cut, _)| cut)
                .filter(is_password),
        };
        let Some(password) = password.filter(|password| !password.is_empty()) else {
            continue;
        };
        let from = password.as_ptr().addr() - text.as_ptr().addr();
        out.push_str(&text[done..from]);
        out.push_str(HIDDEN);
        done = from + password.len();
    }
    (done > 0).then(|| out + &text[done..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn told(text: &str, expected: &str) {
        assert_eq!(without_secrets(&Secrets::default(), text), expected);
    }

    #[test]
    fn some_headers_have_no_value_for_others() {
        told(
            r#"Request(url: "a", headers: ["Authorization": "Bearer abc", "X": "1", "cookie": "a=\"1\""], body: .empty)"#,
            r#"Request(url: "a", headers: ["Authorization": •••, "X": "1", "cookie": •••], body: .empty)"#,
        );
        told(
            r#"["SET-COOKIE": "a\\", "Proxy-Authorization": ""]"#,
            r#"["SET-COOKIE": •••, "Proxy-Authorization": •••]"#,
        );
        // JSON, by itself and in a text.
        told(r#"{"Cookie":"a","b":"c"}"#, r#"{"Cookie":•••,"b":"c"}"#);
        told(
            r#""kept" = "{\"Cookie\":\"a \\\"b\\\" \\\\\",\"b\":\"c\"}""#,
            r#""kept" = "{\"Cookie\":•••,\"b\":\"c\"}""#,
        );
        // A long value was cut.
        told(r#"["Cookie": "a=1; b…"#, r#"["Cookie": •••…"#);
        for same in [
            r#"["Cookies": "a", "X-Cookie": "b"]"#,
            r#"["Cookie": 3]"#,
            r#""Cookie": •••"#,
            "Cookie: a",
        ] {
            told(same, same);
        }
    }

    #[test]
    fn an_address_has_no_password_for_others() {
        told(
            "GET https://ana:hunter2@example.com/a?token=b",
            "GET https://ana:•••@example.com/a?token=b",
        );
        told(
            r#"["ws://a:b:c@d", "http://e:f@g"]"#,
            r#"["ws://a:•••@d", "http://e:•••@g"]"#,
        );
        told("https://ana:hunt…", "https://ana:•••…");
        for same in [
            "http://127.0.0.1:8080/a:b@c",
            "http://[::1]:80…",
            "http://localhost:80…",
            "https://ana@example.com",
            "https://example.com?at=a:b@c",
            "https://ana:@example.com",
            "at https://example.com: a@b",
        ] {
            told(same, same);
        }
    }

    #[test]
    fn a_place_can_be_that_of_a_credential() {
        for (at, expected) in [
            (r#".headers["cookie"]"#, true),
            (r#"["Set-Cookie"]"#, true),
            (r#"["Cookie"].size"#, false),
            (r#".headers["Accept"]"#, false),
            ("[2]", false),
            ("", false),
        ] {
            assert_eq!(is_credential(at), expected, "{at}");
        }
    }
}
