//! Lists of files as desktops exchange them: `text/uri-list`.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::event::Drop;
use crate::geometry::Point;

/// What was dropped as a list of addresses: its files or, when there are none, the addresses as text, such as a link from a browser.
pub(super) fn dropped(position: Point, list: &[u8]) -> Drop {
    let files = files(list);
    if !files.is_empty() {
        return files_dropped(position, files);
    }
    let list = String::from_utf8_lossy(list);
    let lines = list.lines().map(|l| l.trim_matches(['\0', ' ']));
    let addresses: Vec<_> = lines
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    text_dropped(position, addresses.join("\n"))
}

/// The same for files.
pub(super) fn files_dropped(position: Point, files: Vec<PathBuf>) -> Drop {
    if files.is_empty() {
        return Drop::Left;
    }
    Drop::Dropped {
        position,
        files,
        text: None,
    }
}

/// The same for text. When there is none, whatever was dropped didn't arrive.
pub(super) fn text_dropped(position: Point, text: String) -> Drop {
    if text.is_empty() {
        return Drop::Left;
    }
    Drop::Dropped {
        position,
        files: Vec::new(),
        text: Some(text),
    }
}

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
    let path = decode(path);
    // No name of a file has a zero byte.
    let is_path = path.starts_with(b"/") && !path.contains(&0);
    is_path.then(|| PathBuf::from(OsString::from_vec(path)))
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

/// A path as an address.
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
        assert!(files(b"file://nopath\nrelative\nfile:///a%00b").is_empty());
    }

    #[test]
    fn links_are_text() {
        let at = Point::new(1.0, 2.0);
        let text = |text: &str| Drop::Dropped {
            position: at,
            files: Vec::new(),
            text: Some(text.into()),
        };
        let link = b"# comment\r\nhttps://example.org/a\r\n";
        assert_eq!(dropped(at, link), text("https://example.org/a"));
        assert_eq!(
            dropped(at, b"mailto:a\nhttp://b\0"),
            text("mailto:a\nhttp://b")
        );
        assert_eq!(dropped(at, b"\r\n"), Drop::Left);
        let files = Drop::Dropped {
            position: at,
            files: vec!["/a".into()],
            text: None,
        };
        assert_eq!(dropped(at, b"http://b\r\nfile:///a\r\n"), files);
    }

    #[test]
    fn encoding_is_undone_by_decoding() {
        let name = OsString::from_vec((1..=255).filter(|&b| b != b'/').collect());
        let original = Path::new("/").join(name);
        assert_eq!(path(encode(&original).as_bytes()), Some(original));
    }
}
