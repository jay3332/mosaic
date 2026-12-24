//! Documents that are open in the editor, and what it changes in them.

use std::path::PathBuf;
use std::sync::Arc;

use mosaic_base::FileId;
use mosaic_base::json::Json;
use mosaic_base::source::SourceFile;

use crate::protocol::{Problem, read_range};

/// A document that is open.
#[derive(Clone, Debug)]
pub struct Document {
    /// Its address, as the client writes it.
    pub uri: String,
    /// The number that the client counts changes with.
    pub version: i64,
    /// What is in it.
    pub text: Arc<str>,
    /// What it is.
    pub place: Place,
}

/// Where the text of a document belongs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// A file on the disk, or one that will be there.
    Disk(PathBuf),
    /// Nowhere, like a document without a name.
    Memory,
    /// A file of the standard library, which nobody can change.
    Library(FileId),
}

/// Applies changes one after the other, each to what the one before it left.
pub fn change(text: &str, changes: &[Json]) -> Result<Arc<str>, Problem> {
    let mut text: Arc<str> = text.into();
    for change in changes {
        let new = change.get("text").and_then(Json::as_str);
        let new = new.ok_or_else(|| Problem::Invalid("a change needs `text`".into()))?;
        let Some(range) = change.get("range") else {
            text = new.into();
            continue;
        };
        let file = SourceFile::new("", text.clone());
        let span = read_range(range, &file, FileId(0))?;
        let mut changed = String::with_capacity(text.len() + new.len());
        changed.push_str(&text[..span.start as usize]);
        changed.push_str(new);
        changed.push_str(&text[span.end as usize..]);
        text = changed.into();
    }
    Ok(text)
}

/// The place that differs between two texts: how many bytes at the start are the same, and how many at the end.
pub fn difference(old: &str, new: &str) -> (usize, usize) {
    let most = old.len().min(new.len());
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let ends = a.iter().rev().zip(b.iter().rev());
    let mut end = ends.take(most - start).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(old.len() - end) || !new.is_char_boundary(new.len() - end) {
        end -= 1;
    }
    (start, end)
}

#[cfg(test)]
mod tests {
    use mosaic_base::obj;

    use super::*;

    fn edit(from: (u32, u32), to: (u32, u32), text: &str) -> Json {
        let at = |(line, character): (u32, u32)| obj! { "line" => line, "character" => character };
        obj! { "range" => obj! { "start" => at(from), "end" => at(to) }, "text" => text }
    }

    #[test]
    fn changes_follow_each_other() {
        let changed = change(
            "a 😀 b\nsecond\r\nthird",
            &[
                edit((0, 4), (0, 5), "+"),
                edit((0, 5), (0, 5), "\nnew "),
                edit((2, 0), (2, 3), ""),
                edit((9, 9), (9, 9), "!"),
            ],
        );
        assert_eq!(&*changed.unwrap(), "a 😀+\nnew b\nond\r\nthird!");
        let changed = change(
            "a",
            &[obj! { "text" => "all new" }, edit((0, 0), (0, 4), "")],
        );
        assert_eq!(&*changed.unwrap(), "new");
        assert!(change("a", &[obj! { "range" => 1, "text" => "" }]).is_err());
        assert!(change("a", &[Json::Null]).is_err());
    }

    #[test]
    fn differences() {
        for (old, new, start, end) in [
            ("abc", "abc", 3, 0),
            ("abc", "axc", 1, 1),
            ("aa", "aaa", 2, 0),
            ("", "x", 0, 0),
            // They share the first bytes, which aren't a character.
            ("a😀b", "a😁b", 1, 1),
        ] {
            assert_eq!(difference(old, new), (start, end), "{old} {new}");
        }
    }
}
