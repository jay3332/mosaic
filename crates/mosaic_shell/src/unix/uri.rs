//! Lists of files as desktops exchange them: `text/uri-list`.

use std::ffi::OsString;
#[cfg(test)]
use std::os::unix::ffi::OsStrExt;
use std::os::unix::ffi::OsStringExt;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

/// The local files in a list of addresses.
pub(super) fn files(list: &[u8]) -> Vec<PathBuf> {
    list.split(|&b| b == b'\n' || b == b'\r' || b == 0)
        .filter_map(path)
        .collect()
}

/// `file:///a%20b` or `file://host/a%20b` as a path.
pub(super) fn path(uri: &[u8]) -> Option<PathBuf> {
    let rest = uri.strip_prefix(b"file:")?;
    let path = match rest.strip_prefix(b"//") {
        // The name of the machine is this one's: a file elsewhere has another scheme.
        Some(rest) => &rest[rest.iter().position(|&b| b == b'/')?..],
        None => rest,
    };
    path.starts_with(b"/")
        .then(|| PathBuf::from(OsString::from_vec(decode(path))))
}

/// Replaces `%20` and the like by the byte they stand for.
pub(super) fn decode(text: &[u8]) -> Vec<u8> {
    let digit = |i: usize| text.get(i).and_then(|&b| (b as char).to_digit(16));
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%'
            && let (Some(high), Some(low)) = (digit(i + 1), digit(i + 2))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// A path as an address, to check that decoding undoes it.
#[cfg(test)]
pub(super) fn encode(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            for digit in [b >> 4, b & 15] {
                out.push(char::from_digit(u32::from(digit), 16).unwrap_or('0'));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_files() {
        let list = b"# comment\r\nfile:///tmp/a%20b.txt\r\nhttp://example.org/x\r\nfile://localhost/%C3%A4\r\nfile:/c%zz\r\n";
        assert_eq!(
            files(list),
            [
                Path::new("/tmp/a b.txt"),
                Path::new("/ä"),
                Path::new("/c%zz")
            ]
        );
        assert!(files(b"file://nopath\nrelative").is_empty());
    }

    #[test]
    fn encoding_is_undone_by_decoding() {
        let name = OsString::from_vec((1..=255).filter(|&b| b != b'/').collect());
        let original = Path::new("/").join(name);
        assert_eq!(path(encode(&original).as_bytes()), Some(original));
    }
}
