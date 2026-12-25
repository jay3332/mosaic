//! Addresses of documents: `file:///home/me/app/src/main.mos`, and those of the standard library.

use std::path::{Path, PathBuf};

/// The scheme of files of the standard library, which aren't on the disk: `mosaic-std:/ui/button.mos`.
pub const STD: &str = "mosaic-std";

/// What the addresses of files begin with that are only in memory, in a page: `play:///cards/row.mos`.
const PLAY: &str = "play:";

/// The place of a `file:` address.
pub fn to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    let rest = match rest.strip_prefix("//") {
        Some(rest) => {
            // `file://server/share` is a folder of another computer on Windows. Elsewhere there is only this one.
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            if cfg!(windows) && !host.is_empty() && host != "localhost" {
                return Some(PathBuf::from(format!(r"\\{host}{}", decode(path))));
            }
            path
        }
        None => rest,
    };
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let path = decode(&rest[..end]);
    // `/c:/Users` on Windows.
    let drive = path.strip_prefix('/').filter(|p| {
        let mut chars = p.chars();
        cfg!(windows)
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.next() == Some(':')
    });
    let path = drive.unwrap_or(&path);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The address of a file on the disk.
pub fn of_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        let text = text
            .strip_prefix(r"\\?\")
            .unwrap_or(&text)
            .replace('\\', "/");
        return match text.strip_prefix("//") {
            Some(share) => format!("file://{}", encode(share)),
            None => format!("file:///{}", encode(&text)),
        };
    }
    format!("file://{}", encode(&text))
}

/// The address of a file of the standard library, whose path is shown as `std/ui/button.mos`.
pub fn of_std(shown: &str) -> String {
    format!(
        "{STD}:/{}",
        encode(shown.strip_prefix("std/").unwrap_or(shown))
    )
}

/// The address of a file of a program in memory.
pub fn of_play(path: &str) -> String {
    format!("{PLAY}///{}", encode(path))
}

/// The path of a file of a program in memory.
pub fn to_play(uri: &str) -> Option<String> {
    Some(decode(uri.strip_prefix(PLAY)?.trim_start_matches('/')))
}

/// The shown path of a file of the standard library.
pub fn to_std(uri: &str) -> Option<String> {
    let path = uri.strip_prefix(STD)?.strip_prefix(':')?;
    Some(format!("std/{}", decode(path.trim_start_matches('/'))))
}

/// The last part of an address, for documents that have no place.
pub fn name(uri: &str) -> String {
    let path = uri.split_once(':').map_or(uri, |(_, path)| path);
    decode(path.rsplit('/').next().unwrap_or(path))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digits = text.get(at + 1..at + 3);
        let coded = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match coded.filter(|_| bytes[at] == b'%') {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        let is_plain = byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte);
        if is_plain {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(windows))]
    fn files() {
        for (uri, path) in [
            ("file:///home/me/a.mos", "/home/me/a.mos"),
            ("file:///a%20b/%C3%A9%25.mos", "/a b/é%.mos"),
            ("file:///a/%F0%9F%98%80%23.mos", "/a/😀#.mos"),
        ] {
            assert_eq!(to_path(uri), Some(PathBuf::from(path)), "{uri}");
            assert_eq!(of_path(Path::new(path)), uri);
        }
        // Editors don't agree on what has to be encoded.
        assert_eq!(
            to_path("file:///a+b%3ac/é.mos"),
            Some("/a+b:c/é.mos".into())
        );
        assert_eq!(to_path("file:/a.mos?x#y"), Some("/a.mos".into()));
        assert_eq!(to_path("file:///100%.mos"), Some("/100%.mos".into()));
        assert_eq!(to_path("untitled:Untitled-1"), None);
    }

    #[test]
    #[cfg(windows)]
    fn files() {
        let path = PathBuf::from(r"c:\Users\me\a b.mos");
        assert_eq!(
            to_path("file:///c%3A/Users/me/a%20b.mos"),
            Some("c:/Users/me/a b.mos".into())
        );
        assert_eq!(of_path(&path), "file:///c%3A/Users/me/a%20b.mos");
    }

    #[test]
    fn in_memory() {
        assert_eq!(of_play("a b/é.mos"), "play:///a%20b/%C3%A9.mos");
        assert_eq!(to_play("play:///a%20b/é.mos"), Some("a b/é.mos".into()));
        assert_eq!(to_play("player:///a.mos"), None);
    }

    #[test]
    fn library() {
        assert_eq!(of_std("std/ui/button.mos"), "mosaic-std:/ui/button.mos");
        assert_eq!(
            to_std("mosaic-std:/ui/button.mos"),
            Some("std/ui/button.mos".into())
        );
        assert_eq!(to_std("file:///ui/button.mos"), None);
        assert_eq!(name("untitled:Untitled-1"), "Untitled-1");
        assert_eq!(name("git:/a/b%20c.mos"), "b c.mos");
    }
}
