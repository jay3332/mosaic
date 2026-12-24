//! Finds what people wrote about declarations: the comments of a header, by their lines.
//!
//! The headers are read again for this, because the preprocessor takes away the comments behind `#define`, and words such
//! as `_Out_`, which stand for nothing.

use std::collections::HashMap;
use std::path::PathBuf;

use super::lexer::At;
use super::tree::Header;
use crate::docs::inside;

/// The headers as they are written, each read when it is first asked for.
#[derive(Default)]
pub(super) struct Sources {
    /// The folder that paths are relative to.
    folder: PathBuf,
    files: HashMap<u32, File>,
}

/// A header.
#[derive(Default)]
struct File {
    lines: Vec<String>,
    comments: Vec<Comment>,
    /// Comments by their last line, if there is no code before them.
    ends: HashMap<u32, usize>,
    /// Comments by their first line.
    starts: HashMap<u32, usize>,
    /// Comments that begin with the declaration of a function, by its name.
    declares: HashMap<String, usize>,
}

/// A comment. Several `//` in a row are one.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Comment {
    /// Its lines, from 1.
    from: u32,
    to: u32,
    /// Whether there is code before it on its first line.
    is_behind_code: bool,
    /// Whether it begins like one for documentation: `/**`. Then it is about one thing, not about several.
    is_doc: bool,
    /// Without the signs that make it a comment.
    text: String,
}

impl Sources {
    pub(super) fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            files: HashMap::new(),
        }
    }

    fn file(&mut self, tree: &Header<'_>, file: u32) -> &File {
        self.files.entry(file).or_insert_with(|| {
            let path = self.folder.join(&tree.files[file as usize]);
            let bytes = std::fs::read(path).unwrap_or_default();
            File::read(&String::from_utf8_lossy(&bytes))
        })
    }

    /// The comment for what stands on some lines: right before it, on its last line, or, if an empty line follows, right
    /// after it.
    pub(super) fn of(&mut self, tree: &Header<'_>, from: At, to: At) -> &str {
        self.file(tree, from.file)
            .of(from.line, to.line)
            .unwrap_or_default()
    }

    /// The comment that ends right before a line.
    pub(super) fn before(&mut self, tree: &Header<'_>, at: At) -> &str {
        self.file(tree, at.file).before(at.line).unwrap_or_default()
    }

    /// Whether the comment before a line is documentation for one thing.
    pub(super) fn is_doc(&mut self, tree: &Header<'_>, at: At) -> bool {
        self.file(tree, at.file)
            .above(at.line)
            .is_some_and(|comment| comment.is_doc)
    }

    /// The comment above a line, with or without empty lines between them, if it isn't documentation for one thing.
    pub(super) fn section(&mut self, tree: &Header<'_>, at: At) -> Option<&str> {
        self.file(tree, at.file).section(at.line)
    }

    /// The comment that begins right after a line, with an empty line behind it.
    pub(super) fn after(&mut self, tree: &Header<'_>, at: At) -> &str {
        self.file(tree, at.file).after(at.line).unwrap_or_default()
    }

    /// The comment behind the code of a line.
    pub(super) fn behind(&mut self, tree: &Header<'_>, at: At) -> &str {
        self.file(tree, at.file).behind(at.line).unwrap_or_default()
    }

    /// The comment that repeats the declaration of a function, as zlib.h does it for functions that are in an `#ifdef`
    /// further down. Also gives the names of its parameters.
    pub(super) fn declaring(
        &mut self,
        tree: &Header<'_>,
        file: u32,
        name: &str,
    ) -> Option<(String, Vec<String>)> {
        let file = self.file(tree, file);
        let text = &file.comments[*file.declares.get(name)?].text;
        let after = &text[text.find(name)? + name.len()..];
        let inside = &after[after.find('(')? + 1..after.find(';')?];
        let inside = &inside[..inside.rfind(')')?];
        let names = params(inside);
        Some((after[after.find(';')? + 1..].to_owned(), names))
    }

    /// Lines as they are written, without comments that begin on another line.
    pub(super) fn lines(&mut self, tree: &Header<'_>, from: At, to: At) -> &[String] {
        let lines = &self.file(tree, from.file).lines;
        let end = (to.line as usize).min(lines.len());
        &lines[(from.line as usize).saturating_sub(1).min(end)..end]
    }

    /// Whether nothing is on a line.
    pub(super) fn is_empty(&mut self, tree: &Header<'_>, at: At) -> bool {
        self.file(tree, at.file).is_empty(at.line)
    }

    /// The line of the last `#include` in a file, or 0.
    pub(super) fn last_include(&mut self, tree: &Header<'_>, file: u32) -> u32 {
        let lines = self.file(tree, file).lines.iter().zip(1..);
        let is_include = |line: &str| {
            let rest = line.trim_start().strip_prefix('#');
            rest.is_some_and(|rest| rest.trim_start().starts_with("include"))
        };
        let all = lines.filter(|(line, _)| is_include(line));
        all.map(|(_, line)| line).last().unwrap_or(0)
    }

    /// The names in `#include "name.h"`.
    pub(super) fn quotes(&mut self, tree: &Header<'_>, file: u32) -> Vec<String> {
        let includes = self.file(tree, file).lines.iter().filter_map(|line| {
            let rest = line.trim_start().strip_prefix('#')?.trim_start();
            let rest = rest
                .strip_prefix("include")?
                .trim_start()
                .strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_owned())
        });
        includes.collect()
    }
}

impl File {
    fn read(text: &str) -> Self {
        let mut out = Self {
            lines: text.lines().map(str::to_owned).collect(),
            comments: comments(text),
            ..Self::default()
        };
        for (i, comment) in out.comments.iter().enumerate() {
            if !comment.is_behind_code {
                out.ends.insert(comment.to, i);
            }
            out.starts.entry(comment.from).or_insert(i);
            if let Some(name) = declared(&comment.text) {
                out.declares.entry(name.to_owned()).or_insert(i);
            }
        }
        out
    }

    fn is_empty(&self, line: u32) -> bool {
        line == 0
            || self
                .lines
                .get(line as usize - 1)
                .is_none_or(|line| line.trim().is_empty())
    }

    /// Whether a line is only `#ifdef` or the like, which can stand between a comment and its declaration.
    fn is_condition(&self, line: u32) -> bool {
        let line = self.lines.get((line as usize).wrapping_sub(1));
        line.and_then(|line| line.trim_start().strip_prefix('#'))
            .is_some_and(|rest| rest.trim_start().starts_with("if"))
    }

    fn before(&self, line: u32) -> Option<&str> {
        self.above(line).map(|comment| comment.text.as_str())
    }

    fn above(&self, line: u32) -> Option<&Comment> {
        let mut above = line.checked_sub(1)?;
        while self.is_condition(above) {
            above -= 1;
        }
        self.ends.get(&above).map(|i| &self.comments[*i])
    }

    fn section(&self, line: u32) -> Option<&str> {
        let mut above = line.checked_sub(1)?;
        while above > 0 && (self.is_empty(above) || self.is_condition(above)) {
            above -= 1;
        }
        let found = &self.comments[*self.ends.get(&above)?];
        (!found.is_doc).then_some(&found.text)
    }

    fn behind(&self, line: u32) -> Option<&str> {
        let found = &self.comments[*self.starts.get(&line)?];
        found.is_behind_code.then_some(&found.text)
    }

    fn after(&self, line: u32) -> Option<&str> {
        let found = &self.comments[*self.starts.get(&(line + 1))?];
        (!found.is_behind_code && self.is_empty(found.to + 1)).then_some(&found.text)
    }

    fn of(&self, from: u32, to: u32) -> Option<&str> {
        self.before(from)
            .or_else(|| self.behind(to))
            .or_else(|| self.after(to))
    }
}

/// The function that a comment declares at its start: `ZEXTERN int ZEXPORT compress(Bytef *dest, …);`.
fn declared(text: &str) -> Option<&str> {
    let head = &text[..text.find(';')?];
    let before = head[..head.find('(')?].trim_end();
    let name = before
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()?;
    // Something in words has more in front of it than a type, and signs such as `.`.
    let is_type = |c: char| c.is_alphanumeric() || matches!(c, '_' | '*' | ' ' | '\t');
    let is_declaration =
        before.len() > name.len() && before.chars().all(is_type) && head.trim_end().ends_with(')');
    (is_declaration && !name.is_empty() && before.split_whitespace().count() < 8).then_some(name)
}

/// The names in the text of parameters: the last word of each, unless it is the only one.
fn params(inside: &str) -> Vec<String> {
    let mut depth = 0;
    let parts = inside.split(|c: char| {
        depth += match c {
            '(' | '[' => 1,
            ')' | ']' => -1,
            _ => 0,
        };
        c == ',' && depth == 0
    });
    let name = |part: &str| {
        let part = part.split('[').next().unwrap_or("").trim();
        let words: Vec<&str> = part
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|word| !word.is_empty())
            .collect();
        match words.as_slice() {
            [.., last]
                if words.len() > 1 && part.ends_with(last) && !super::words::begins_type(last) =>
            {
                (*last).to_owned()
            }
            _ => String::new(),
        }
    };
    parts.map(name).collect()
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
                Some(last) if !has_code && last.to + 1 == line && !last.is_behind_code => {
                    last.to = line;
                    last.text.push('\n');
                    last.text.push_str(inside);
                }
                _ => out.push(Comment {
                    from: line,
                    to: line,
                    is_behind_code: has_code,
                    is_doc: rest.starts_with("///") || rest.starts_with("//!"),
                    text: inside.to_owned(),
                }),
            }
            at += end;
        } else if let Some(behind) = rest.strip_prefix("/*") {
            let end = behind.find("*/").map_or(rest.len(), |end| end + 4);
            let from = line;
            line += rest[..end].matches('\n').count() as u32;
            out.push(Comment {
                from,
                to: line,
                is_behind_code: has_code,
                is_doc: behind.starts_with(['*', '!']) && !behind.starts_with("**"),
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
#if 1
int f;

// One
// two
int g;
#define H 1 /**< Of H. */
/*
ZEXTERN long ZEXPORT i(const char *path, char out[4], int (*done)(int, int), int);

     Makes an i. See open(); it is near.
*/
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
            (22, 22, "About f."),
            (26, 26, "One\ntwo"),
            (27, 27, "Of H."),
            (99, 99, ""),
        ] {
            assert_eq!(file.of(from, to).unwrap_or_default(), wanted, "{from}");
        }
        assert_eq!(file.section(9), None);
        assert_eq!(file.section(19), Some("Closes\n   it."));
        assert_eq!(file.section(7), None);
        assert_eq!(file.section(3), Some("The file."));
        assert_eq!(file.declares.keys().collect::<Vec<_>>(), ["i"]);
        let inside = "const char *path, char out[4], int (*done)(int, int), int, unsigned int";
        assert_eq!(params(inside), ["path", "out", "", "", ""]);
    }

    #[test]
    fn broken_files() {
        for text in [
            "/*",
            "/* é",
            "\"é",
            "'\\",
            "\"\\é",
            "//",
            "/**/",
            "/*/",
            "/* f(;",
            "/* a f) ( ; */",
        ] {
            _ = File::read(text);
        }
    }
}
