//! Addresses of places: as the program has them, as names of files, and as browsers write them.

use std::fmt::Write as _;

/// Whether a sign of ASCII stands in the path of an address as it is.
const fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'-' | b'.'
                | b'_'
                | b'~'
                | b'!'
                | b'$'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b';'
                | b'='
                | b':'
                | b'@'
                | b'/'
        )
}

fn escaped(text: &str, is_kept: impl Fn(u8) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if is_kept(byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A path as browsers write it, from its text: `/crème` is `/cr%C3%A8me`.
pub(crate) fn encoded(path: &str) -> String {
    escaped(path, is_plain)
}

/// The same for an address that is written already, so its `%`, `?` and `#` mean something.
pub(crate) fn completed(address: &str) -> String {
    escaped(address, |byte| {
        is_plain(byte) || matches!(byte, b'%' | b'?' | b'#')
    })
}

/// `encodeURIComponent`: a text as one part of an address.
pub(crate) fn part(text: &str) -> String {
    escaped(text, |byte| {
        byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte)
    })
}

/// The text that a path stands for, or `None` if a `%` in it doesn't begin a sign.
pub(crate) fn decoded(path: &str) -> Option<String> {
    if !path.contains('%') {
        return Some(path.to_owned());
    }
    let digit = |byte: Option<&u8>| (*byte? as char).to_digit(16);
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(byte) = bytes.get(i) {
        if *byte == b'%' {
            let (high, low) = (digit(bytes.get(i + 1))?, digit(bytes.get(i + 2))?);
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(*byte);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The path of a place of [`mosaic_ir::Route::places`] as people read it. A few signs in a place are written as in addresses.
pub(crate) fn shown(place: &str) -> String {
    decoded(place).unwrap_or_else(|| place.to_owned())
}

/// The same without a `/` at the end, to compare places.
pub(crate) fn plain(place: &str) -> String {
    shown(place).trim_end_matches('/').to_owned()
}

/// The address of the page of a place. Servers find it in a folder, so it ends with `/`.
pub(crate) fn of_page(place: &str) -> String {
    let path = shown(place);
    format!("{}/", encoded(path.trim_end_matches('/')))
}

/// Whether the router shows something of a route at a path, by the rules of `route` in `router.js`.
pub(crate) fn fits(pattern: &str, path: &str) -> bool {
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut parts = path.split('/');
    let mut wanted = pattern.trim_end_matches('/').split('/');
    loop {
        match (wanted.next(), parts.next()) {
            (None, None) => return true,
            (Some(name), _) if name.starts_with('*') => return true,
            (Some(name), Some(part)) if name.starts_with(':') => {
                if part.is_empty() {
                    return false;
                }
            }
            (Some(name), Some(part)) if shown(name) == part => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_pages() {
        assert_eq!(of_page("/"), "/");
        assert_eq!(of_page("/a/b"), "/a/b/");
        assert_eq!(of_page("/crème brûlée"), "/cr%C3%A8me%20br%C3%BBl%C3%A9e/");
        assert_eq!(of_page("/100%25/%3Aa"), "/100%25/:a/");
        assert_eq!(completed("assets/a b%231.png"), "assets/a%20b%231.png");
    }

    #[test]
    fn texts_of_addresses() {
        assert_eq!(decoded("/cr%C3%A8me").as_deref(), Some("/crème"));
        assert_eq!(decoded("/a%2").as_deref(), None);
        assert_eq!(decoded("/a%zz").as_deref(), None);
        assert_eq!(decoded("/%ff").as_deref(), None);
    }

    #[test]
    fn what_fits_a_route() {
        for (pattern, path) in [
            ("/", "/"),
            ("/a", "/a/"),
            ("/a/:b", "/a/c"),
            ("/a/*rest", "/a"),
            ("/a/*rest", "/a/b/c"),
            ("/*rest", "/"),
            ("/%3Aa", "/:a"),
        ] {
            assert!(fits(pattern, path), "{pattern} {path}");
        }
        for (pattern, path) in [
            ("/", "/a"),
            ("/a", "/"),
            ("/a/:b", "/a"),
            ("/a/:b", "/a/b/c"),
            ("/:b", "/"),
            ("/a/*rest", "/b"),
            ("/a", "/A"),
        ] {
            assert!(!fits(pattern, path), "{pattern} {path}");
        }
    }
}
