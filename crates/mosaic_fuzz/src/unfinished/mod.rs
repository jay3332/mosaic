//! Unfinished programs: what is in a file while somebody writes it.
//!
//! They are programs that exist, with something that is missing, that is there twice or that has another name. Most of them are wrong, and
//! nobody knows what must be said about them. But something must be said, soon, and by all that looks at a file while it is written.

#[cfg(feature = "editor")]
pub mod editor;
pub mod look;

use std::io;
use std::path::{Path, PathBuf};

use crate::rng::Rng;

/// Where programs are, from the root of the repository.
pub const USUAL: [&str; 6] = [
    "examples",
    "packages",
    "crates/mosaic_check/tests/cases",
    "crates/mosaic_fuzz/corpus",
    "crates/mosaic_interp/tests",
    "docs",
];

/// Nobody writes files this long by hand, and each takes the time of many others.
const LONGEST: usize = 30_000;

/// A program that somebody has written.
#[derive(Clone, Debug)]
pub struct Written {
    /// Its file, and its name in there if the file has several.
    pub name: String,
    /// Its text, in which a line `// file: name.mos` can start another file.
    pub text: String,
}

/// Reads all programs in some folders: files of Mosaic, and texts with cases for the checker. Folders that aren't there are left out.
pub fn read(folders: &[PathBuf]) -> io::Result<Vec<Written>> {
    let mut found = Vec::new();
    for folder in folders.iter().filter(|folder| folder.exists()) {
        add(folder, &mut found)?;
    }
    Ok(found)
}

fn add(path: &Path, found: &mut Vec<Written>) -> io::Result<()> {
    if path.is_dir() {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<_, _>>()?;
        // A seed gives the same program everywhere.
        inside.sort();
        return inside.iter().try_for_each(|path| add(path, found));
    }
    let name = path.to_string_lossy().replace('\\', "/");
    let is_code = match path.extension().and_then(|e| e.to_str()) {
        Some("mos") => true,
        Some("txt") => false,
        _ => return Ok(()),
    };
    let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    if !is_code {
        found.extend(cases(&name, &text));
    } else if text.len() <= LONGEST {
        found.push(Written { name, text });
    }
    Ok(())
}

/// The programs in a file with cases: each has a title after `##`, and what is said about it after `>>`.
fn cases(name: &str, text: &str) -> Vec<Written> {
    // Other texts have titles too.
    let is_there = text.contains("\n>> ");
    let cases = text.split("\n## ").skip(1).filter(|_| is_there);
    cases
        .filter_map(|case| {
            let (title, code) = case.split_once('\n')?;
            let lines = code.lines().filter(|line| !line.starts_with(">>"));
            Some(Written {
                name: format!("{name}: {title}"),
                text: lines.collect::<Vec<_>>().join("\n"),
            })
        })
        .collect()
}

/// A program that isn't finished.
#[derive(Clone, Debug)]
pub struct Unfinished {
    /// What it was made of.
    pub name: String,
    /// What was done to it.
    pub way: &'static str,
    /// What is there now.
    pub text: String,
    /// The first place that is different, in bytes.
    pub at: usize,
}

impl Unfinished {
    /// Makes one of a program. The seed chooses which, and what is missing.
    pub fn new(all: &[Written], seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x756e_6669);
        let of = rng.pick(all);
        let pieces = pieces(&of.text);
        loop {
            let way = rng.weighted(WAYS.iter().map(|(_, weight, _)| *weight));
            let (way, _, change) = WAYS[way];
            // Most have something of each kind, and `ends` works for all.
            if let Some(text) = change(&pieces, &mut rng) {
                return Self {
                    name: of.name.clone(),
                    way,
                    at: first_difference(&of.text, &text),
                    text,
                };
            }
        }
    }

    /// Places at which somebody may ask: around the change, and two others.
    pub fn places(&self, seed: u64) -> Vec<usize> {
        let mut rng = Rng::new(seed ^ 0x706c_6163);
        let any = [0, 1].map(|_| rng.below(self.text.len() + 1));
        let near = [self.at.saturating_sub(1), self.at, self.at + 1];
        let mut places: Vec<usize> = near
            .iter()
            .chain(&any)
            .map(|at| letter_start(&self.text, *at))
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }
}

/// The start of the letter at a byte, as `floor_char_boundary` of Rust 1.91.
fn letter_start(text: &str, at: usize) -> usize {
    let mut starts = (0..=at.min(text.len())).rev();
    starts.find(|&i| text.is_char_boundary(i)).unwrap_or(0)
}

fn first_difference(old: &str, new: &str) -> usize {
    let same = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b);
    letter_start(new, same.count())
}

/// Words, spaces and signs. Together they are the text.
fn pieces(text: &str) -> Vec<&str> {
    const SIGNS: [&str; 12] = [
        "..<", "..", "=>", "->", "??", "&&", "||", "<=", ">=", "==", "!=", "?.",
    ];
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let is_space = |c: char| c.is_whitespace() && c != '\n';
        let end = if is_word(first) {
            rest.find(|c| !is_word(c)).unwrap_or(rest.len())
        } else if is_space(first) {
            rest.find(|c| !is_space(c)).unwrap_or(rest.len())
        } else {
            let sign = SIGNS.iter().find(|sign| rest.starts_with(**sign));
            sign.map_or(first.len_utf8(), |sign| sign.len())
        };
        let (piece, after) = rest.split_at(end);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

fn is_word(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_alphanumeric() || c == '_')
}

/// One of the pieces for which something holds.
fn one(pieces: &[&str], rng: &mut Rng, is: impl Fn(&str) -> bool) -> Option<usize> {
    let all: Vec<usize> = (0..pieces.len()).filter(|i| is(pieces[*i])).collect();
    (!all.is_empty()).then(|| *rng.pick(&all))
}

fn without(pieces: &[&str], start: usize, end: usize) -> String {
    pieces[..start].concat() + &pieces[end..].concat()
}

/// Where the part ends that starts here: before the sign that ends it, or behind the bracket that belongs to one in it.
fn end_of_part(pieces: &[&str], start: usize, ends: &[&str]) -> usize {
    let mut depth = 0_usize;
    for (i, piece) in pieces.iter().enumerate().skip(start) {
        match *piece {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" if depth == 0 => return i,
            ")" | "]" | "}" => depth -= 1,
            sign if depth == 0 && ends.contains(&sign) => return i,
            _ => {}
        }
    }
    pieces.len()
}

/// Changes the pieces of a program. Nothing if there is nothing to change.
type Change = fn(&[&str], &mut Rng) -> Option<String>;

/// What can be missing, and how often it is chosen.
const WAYS: [(&str, u32, Change); 12] = [
    ("a line is missing", 4, |pieces, rng| {
        let text = pieces.concat();
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let line = one(&lines, rng, |line| !line.trim().is_empty())?;
        Some(without(&lines, line, line + 1))
    }),
    ("an argument is missing", 3, |pieces, rng| {
        let start = one(pieces, rng, |piece| ["(", ",", "["].contains(&piece))?;
        let end = end_of_part(pieces, start + 1, &[",", ";"]);
        Some(match pieces[start] {
            "," => without(pieces, start, end),
            _ => {
                let has_next = pieces.get(end) == Some(&",");
                without(pieces, start + 1, end + usize::from(has_next))
            }
        })
    }),
    ("a bracket is missing", 3, |pieces, rng| {
        let is_bracket =
            |piece: &str| ["(", ")", "[", "]", "{", "}", "\"", "<", ">"].contains(&piece);
        let at = one(pieces, rng, is_bracket)?;
        Some(without(pieces, at, at + 1))
    }),
    ("a declaration is missing", 2, |pieces, rng| {
        const HEADS: [&str; 26] = [
            "app",
            "asset",
            "component",
            "computed",
            "const",
            "consume",
            "context",
            "draw",
            "enum",
            "event",
            "export",
            "extend",
            "extern",
            "func",
            "gesture",
            "import",
            "layout",
            "let",
            "property",
            "service",
            "state",
            "struct",
            "template",
            "theme",
            "trait",
            "type",
        ];
        let start = one(pieces, rng, |piece| HEADS.contains(&piece))?;
        Some(without(
            pieces,
            start,
            end_of_part(pieces, start, &["\n", ";"]),
        ))
    }),
    ("what is in brackets is missing", 2, |pieces, rng| {
        let start = one(pieces, rng, |piece| ["(", "[", "{"].contains(&piece))? + 1;
        Some(without(pieces, start, end_of_part(pieces, start, &[])))
    }),
    ("a word is missing", 2, |pieces, rng| {
        let at = one(pieces, rng, is_word)?;
        Some(without(pieces, at, at + 1))
    }),
    ("a word is another one", 4, |pieces, rng| {
        let (at, other) = (one(pieces, rng, is_word)?, one(pieces, rng, is_word)?);
        let mut pieces = pieces.to_vec();
        pieces[at] = pieces[other];
        Some(pieces.concat())
    }),
    // A place that is counted wrongly can be inside of such a letter.
    ("a word has another letter everywhere", 2, |pieces, rng| {
        let word = pieces[one(pieces, rng, is_word)?];
        let changed = |piece: &&str| match *piece == word {
            true => format!("{word}é"),
            false => (*piece).to_string(),
        };
        Some(pieces.iter().map(changed).collect())
    }),
    ("a sign is another one", 2, |pieces, rng| {
        const SIGNS: [&str; 14] = [
            "(", ")", "{", "}", ",", ".", "=>", "=", ":", "?", "<", "&", "->", ";",
        ];
        let is_sign = |piece: &str| !is_word(piece) && !piece.trim().is_empty();
        let mut pieces = pieces.to_vec();
        let at = one(&pieces, rng, is_sign)?;
        pieces[at] = *rng.pick(&SIGNS);
        Some(pieces.concat())
    }),
    ("something begins behind a word", 4, |pieces, rng| {
        const BEGINS: [&str; 15] = [
            ".", "(", ".x", ": ", "?.", " = ", "<", " => ", " {", "[", "\"", "\"${", " is ",
            " ?? ", " on ",
        ];
        let at = one(pieces, rng, is_word)?;
        Some(pieces[..=at].concat() + *rng.pick(&BEGINS) + &pieces[at + 1..].concat())
    }),
    ("a part is there twice", 1, |pieces, rng| {
        let start = one(pieces, rng, is_word)?;
        let end = end_of_part(pieces, start, &["\n", ",", ";"]);
        let part = pieces[start..end].concat();
        Some(format!(
            "{}{part}\n{}",
            pieces[..end].concat(),
            pieces[end..].concat()
        ))
    }),
    ("the end is missing", 3, |pieces, rng| {
        let mut text = pieces.concat();
        let end = letter_start(&text, rng.below(text.len() + 1));
        text.truncate(end);
        Some(text)
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "component Größe {\n  property a: int = 1\n  Text(\"$a\", width: 3px)\n}\n";

    #[test]
    fn pieces_are_the_text() {
        assert_eq!(pieces(TEXT).concat(), TEXT);
        assert_eq!(pieces("a..<b\n  =>"), ["a", "..<", "b", "\n", "  ", "=>"]);
    }

    #[test]
    fn everything_is_made_and_the_same_again() {
        let all = [Written {
            name: "a".into(),
            text: TEXT.into(),
        }];
        let mut ways = std::collections::BTreeSet::new();
        for seed in 0..500 {
            let made = Unfinished::new(&all, seed);
            assert_eq!(made.text, Unfinished::new(&all, seed).text);
            assert!(
                made.places(seed)
                    .iter()
                    .all(|at| made.text.is_char_boundary(*at))
            );
            ways.insert(made.way);
        }
        assert_eq!(ways.len(), WAYS.len());
    }

    #[test]
    fn parts_end_where_they_should() {
        let pieces = pieces("f(a, b(c, d), e)");
        let of = |start: usize| end_of_part(&pieces, start, &[","]);
        assert_eq!(pieces[..of(2)].concat(), "f(a");
        assert_eq!(pieces[..of(5)].concat(), "f(a, b(c, d)");
    }

    #[test]
    fn cases_are_programs() {
        let found = cases(
            "a.txt",
            "About.\n\n## one\nlet a = 1\n>> name.unused 1:5\n\n## two\nb\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(
            (&*found[0].name, &*found[0].text),
            ("a.txt: one", "let a = 1")
        );
    }
}
