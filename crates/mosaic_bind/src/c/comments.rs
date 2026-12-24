//! Finds the documentation of declarations: the comments of a header, by their lines.
//!
//! The headers are read again for this, because the preprocessor takes away the comments behind `#define`.

use std::collections::HashMap;
use std::path::Path;

use super::lexer::At;

/// The comments of all headers, each read when it is first asked for.
#[derive(Default)]
pub(super) struct Comments {
    files: HashMap<u32, File>,
}

/// The comments of a header.
#[derive(Default)]
struct File {
    lines: Vec<String>,
    comments: Vec<Comment>,
}

/// A comment. Several `//` in a row are one.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Comment {
    /// Its lines, from 1.
    from: u32,
    to: u32,
    /// Whether there is code before it on its first line.
    is_behind_code: bool,
    /// Without the signs that make it a comment.
    text: String,
}

impl Comments {
    /// The comment for what stands on some lines: right before it, on its last line, or, if an empty line follows, right
    /// after it.
    pub(super) fn of(&mut self, path: &str, folder: &Path, from: At, to: At) -> String {
        let file = self.files.entry(from.file).or_insert_with(|| {
            let bytes = std::fs::read(folder.join(path)).unwrap_or_default();
            File::read(&String::from_utf8_lossy(&bytes))
        });
        file.of(from.line, to.line).unwrap_or_default().to_owned()
    }
}

impl File {
    fn read(text: &str) -> Self {
        Self {
            lines: text.lines().map(str::to_owned).collect(),
            comments: comments(text),
        }
    }

    fn is_empty(&self, line: u32) -> bool {
        line == 0
            || self
                .lines
                .get(line as usize - 1)
                .is_none_or(|line| line.trim().is_empty())
    }

    fn of(&self, from: u32, to: u32) -> Option<&str> {
        let own = |c: &&Comment| !c.is_behind_code;
        let before = || self.comments.iter().filter(own).find(|c| c.to + 1 == from);
        let behind = || {
            self.comments
                .iter()
                .find(|c| c.is_behind_code && c.from == to)
        };
        let after = || {
            self.comments
                .iter()
                .filter(own)
                .find(|c| c.from == to + 1 && self.is_empty(c.to + 1))
        };
        let found = before().or_else(behind).or_else(after)?;
        Some(&found.text)
    }
}

fn comments(text: &str) -> Vec<Comment> {
    let mut out: Vec<Comment> = Vec::new();
    let bytes = text.as_bytes();
    let (mut at, mut line) = (0, 1);
    let mut has_code = false;
    while at < bytes.len() {
        let rest = &text[at..];
        if bytes[at] == b'\n' {
            line += 1;
            has_code = false;
            at += 1;
        } else if rest.starts_with("//") {
            let end = rest.find('\n').unwrap_or(rest.len());
            let inside = rest[2..end].trim_start_matches(['/', '!', '<']).trim_end();
            let inside = inside.strip_prefix(' ').unwrap_or(inside);
            match out.last_mut() {
                Some(last)
                    if !has_code
                        && last.to + 1 == line
                        && !last.is_behind_code
                        && last.from != 0 =>
                {
                    last.to = line;
                    last.text.push('\n');
                    last.text.push_str(inside);
                }
                _ => out.push(Comment {
                    from: line,
                    to: line,
                    is_behind_code: has_code,
                    text: inside.to_owned(),
                }),
            }
            at += end;
        } else if rest.starts_with("/*") {
            let end = rest[2..].find("*/").map_or(rest.len(), |end| end + 4);
            let from = line;
            line += rest[..end].matches('\n').count() as u32;
            out.push(Comment {
                from,
                to: line,
                is_behind_code: has_code,
                text: inside(&rest[..end]),
            });
            at += end;
        } else if matches!(bytes[at], b'"' | b'\'') {
            // A text can have `//` in it.
            let quote = bytes[at];
            at += 1;
            while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at += usize::from(bytes.get(at) == Some(&quote));
            has_code = true;
            while at < bytes.len() && !text.is_char_boundary(at) {
                at += 1;
            }
        } else {
            has_code |= !bytes[at].is_ascii_whitespace();
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// The text of `/* … */`, without a `*` or `**` at the start of each line.
fn inside(comment: &str) -> String {
    let text = comment.strip_prefix("/*").unwrap_or(comment);
    let text = text
        .strip_suffix("*/")
        .unwrap_or(text)
        .trim_start_matches(['*', '!', '<']);
    let lines = text.lines().map(|line| {
        let line = line.trim_end();
        let short = line.trim_start();
        let stars = short.trim_start_matches('*');
        // `*text*` at the start of a line has no space behind the star.
        if stars.len() < short.len() && (stars.is_empty() || stars.starts_with(' ')) {
            stars.strip_prefix(' ').unwrap_or(stars).to_owned()
        } else {
            line.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"/* The file. */

/**
 * Opens it.
 *   More.
 */
int open(void);
int a; /* An a. */
int b; // A "b".
int c = "/* no */";

int d(int x,
      int y);
/*
     Closes
   it.
*/

int e;
/* About f. */
int f;

// One
// two
int g;
#define H 1 /**< Of H. */
"#;

    #[test]
    fn which_belongs_to_what() {
        let file = File::read(HEADER);
        for (from, to, wanted) in [
            (7, 7, "Opens it.\n  More."),
            (8, 8, "An a."),
            (9, 9, "A \"b\"."),
            (10, 10, ""),
            (12, 13, "Closes\n   it."),
            // The one after it is for the next.
            (19, 19, ""),
            (21, 21, "About f."),
            (25, 25, "One\ntwo"),
            (26, 26, "Of H."),
            (99, 99, ""),
        ] {
            assert_eq!(file.of(from, to).unwrap_or_default(), wanted, "{from}");
        }
    }

    #[test]
    fn broken_files() {
        for text in ["/*", "/* é", "\"é", "'\\", "\"\\é", "//", "/**/", "/*/"] {
            _ = comments(text);
        }
    }
}
