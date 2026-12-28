//! Random texts: from the productions, and from programs with a little damage.

use std::collections::HashMap;

use super::engine::Grammar;
use super::lexer::{HARD, SYMBOLS, tokens};
use super::notation::Node;
use crate::rng::Rng;

/// Names. Most of them are also keywords in some places.
const LOWER: [&str; 34] = [
    "a",
    "b",
    "value",
    "x2",
    "_low",
    "é",
    "state",
    "key",
    "on",
    "raw",
    "bind",
    "use",
    "when",
    "set",
    "with",
    "at",
    "type",
    "go",
    "expect",
    "provide",
    "watch",
    "event",
    "self",
    "needs",
    "where",
    "out",
    "impl",
    "verify",
    "forall",
    "render",
    "case_",
    "intrinsic",
    "名",
    "component",
];
const UPPER: [&str; 5] = ["A", "Row", "Text", "É", "T2"];
const NUMBERS: [&str; 16] = [
    "0",
    "1",
    "42",
    "1_000",
    "0xff",
    "0b10_1",
    "1.5",
    "2e3",
    "16px",
    "50%",
    "300ms",
    "1.5x",
    "18446744073709551615",
    "4kb",
    "0b",
    "2gb",
];
const STRINGS: [&str; 11] = [
    "\"\"",
    "\"a b\"",
    "\"\\n\\u{1f600}\"",
    "\"$5 {a}\"",
    "\"\"\"a\n  b\"\"\"",
    "\"// no\"",
    "\"é名\"",
    "\"\\$a\"",
    "#\"\\d \"${a}\" $b\"#",
    "##\"\"#\"##",
    "#\"\"\"\n  \\ \"\n    a\"\"\"#",
];
const CHARS: [&str; 5] = ["'a'", "'\\''", "' '", "'名'", "'\\u{0}'"];
const COLORS: [&str; 2] = ["#ff00aa", "#11223344"];
const TEXT: [&str; 6] = ["a", " b ", "$5", "\\n", "é", "{x}"];

/// What may stand before the next token.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    Any,
    SameLine,
    Nothing,
    Space,
    Line,
}

/// Writes random texts from the productions. Many of them are programs; the recognizer says which.
pub struct Writer<'a> {
    grammar: &'a Grammar,
    /// The fewest productions that stand in each other below this one.
    heights: HashMap<&'a str, usize>,
}

impl<'a> Writer<'a> {
    /// A writer for these productions.
    pub fn new(grammar: &'a Grammar) -> Self {
        let mut heights: HashMap<&str, usize> = HashMap::new();
        loop {
            let mut is_done = true;
            for (name, node) in &grammar.nodes {
                let height = height(node, &heights).saturating_add(1);
                if heights.get(name.as_str()).is_none_or(|old| height < *old) && height < usize::MAX
                {
                    heights.insert(name, height);
                    is_done = false;
                }
            }
            if is_done {
                return Self { grammar, heights };
            }
        }
    }

    /// A text for a production, with about this many tokens or a few more.
    pub fn text(&self, production: &str, size: usize, rng: &mut Rng) -> String {
        let mut out = Out {
            text: String::new(),
            gap: Gap::Any,
            left: size as isize,
            rng,
        };
        let node = &self.grammar.nodes[production];
        if production == "Module" {
            // One item is too often a very short one.
            while out.left > 0 {
                self.write(&Node::Name("Item".to_string()), 24, &mut out);
                out.gap = Gap::Line;
            }
        } else {
            self.write(node, 24, &mut out);
        }
        out.text.push('\n');
        out.text
    }

    fn write(&self, node: &Node, depth: usize, out: &mut Out<'_>) {
        let is_short = out.left <= 0 || depth == 0;
        match node {
            Node::Name(name) if name == "String" => self.string(depth, out),
            Node::Name(name) => match self.grammar.nodes.get(name) {
                Some(node) => self.write(node, depth.saturating_sub(1), out),
                None => out.token(name),
            },
            Node::Quoted(text) => out.push(text),
            Node::Mark(mark) => match mark.as_str() {
                "same-line" | "joined" if out.gap == Gap::Any => out.gap = Gap::SameLine,
                "touching" | "after-name" => out.gap = Gap::Nothing,
                "line-end" => out.gap = Gap::Line,
                "value-follows" => out.gap = Gap::Space,
                _ => {}
            },
            Node::Choice(options) if is_short => {
                let lowest = options
                    .iter()
                    .min_by_key(|o| height(o, &self.heights))
                    .expect("a choice has options");
                self.write(lowest, depth, out);
            }
            Node::Choice(options) => {
                let option = out.rng.below(options.len());
                self.write(&options[option], depth, out);
            }
            Node::Sequence(parts) => parts.iter().for_each(|part| self.write(part, depth, out)),
            Node::Optional(part) => {
                if !is_short && out.rng.chance(40) {
                    self.write(part, depth, out);
                }
            }
            Node::Repeated(part, once) => {
                let more = if is_short { 0 } else { out.rng.below(4) };
                for _ in 0..more.max(usize::from(*once)) {
                    self.write(part, depth, out);
                }
            }
            Node::Ahead(_) | Node::Not(_) => {}
        }
    }

    fn string(&self, depth: usize, out: &mut Out<'_>) {
        if out.left <= 0 || depth == 0 || out.rng.chance(60) {
            return out.token("string");
        }
        let quotes = if out.rng.chance(80) { "\"" } else { "\"\"\"" };
        out.push(quotes);
        for _ in 0..out.rng.below(4) + 1 {
            match out.rng.below(3) {
                0 => {
                    let piece = *out.rng.pick(&TEXT);
                    out.glue(piece);
                }
                1 => {
                    let name = *out.rng.pick(&LOWER);
                    out.glue(&format!("${name}"));
                    // Otherwise a letter after it would belong to the name.
                    out.glue(" ");
                }
                _ => {
                    out.glue("${");
                    out.gap = Gap::Nothing;
                    let mut inner = Out {
                        text: String::new(),
                        gap: Gap::Nothing,
                        left: out.left / 2,
                        rng: &mut *out.rng,
                    };
                    self.write(&Node::Name("Expr".to_string()), depth / 2, &mut inner);
                    let text = if quotes.len() == 1 {
                        inner.text.replace('\n', " ")
                    } else {
                        inner.text
                    };
                    out.left -= 3;
                    out.glue(&text);
                    out.glue("}");
                }
            }
        }
        out.glue(quotes);
        out.gap = Gap::Any;
    }
}

/// The fewest productions in each other that a piece needs.
fn height(node: &Node, heights: &HashMap<&str, usize>) -> usize {
    match node {
        Node::Name(name) if name.starts_with(char::is_uppercase) => {
            heights.get(name.as_str()).copied().unwrap_or(usize::MAX)
        }
        Node::Choice(options) => options
            .iter()
            .map(|o| height(o, heights))
            .min()
            .unwrap_or(0),
        Node::Sequence(parts) => parts.iter().map(|p| height(p, heights)).max().unwrap_or(0),
        Node::Repeated(part, true) => height(part, heights),
        _ => 0,
    }
}

struct Out<'r> {
    text: String,
    gap: Gap,
    /// How many tokens there should still be.
    left: isize,
    rng: &'r mut Rng,
}

impl Out<'_> {
    fn token(&mut self, name: &str) {
        let one = |out: &mut Self, all: &[&'static str]| *out.rng.pick(all);
        let text = match name {
            "name" | "word" => {
                if self.rng.chance(75) {
                    one(self, &LOWER)
                } else {
                    one(self, &UPPER)
                }
            }
            "upper-name" => one(self, &UPPER),
            "lower-name" => one(self, &LOWER),
            "hard-keyword" => one(self, &HARD),
            "number" => one(self, &NUMBERS),
            "index" => one(self, &["0", "1", "12"]),
            "char" => one(self, &CHARS),
            "color" => one(self, &COLORS),
            "string" => one(self, &STRINGS),
            _ => panic!("`{name}` has no example"),
        };
        self.push(text);
    }

    /// Adds text without anything before it.
    fn glue(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn push(&mut self, text: &str) {
        let grows = |c: char| unicode_ident::is_xid_continue(c) || c == '_';
        let needs_space = self.text.ends_with(grows) && text.starts_with(grows)
            // Two signs could make another one.
            || self.text.ends_with(|c: char| "=<>?!.-+*/%&|:".contains(c)) && text.starts_with(|c: char| "=<>?.*/&|".contains(c));
        let gap = match (self.gap, self.rng.below(20)) {
            (Gap::Nothing, _) => "",
            (Gap::Space, _) => " ",
            (Gap::Line, 0) => " // a remark\n",
            (Gap::Line, _) | (Gap::Any, 0) => "\n",
            (Gap::Any | Gap::SameLine, 1) => " /* a */ ",
            (Gap::Any | Gap::SameLine, 2..=9) if !needs_space => "",
            _ => " ",
        };
        if !self.text.is_empty() {
            self.text.push_str(gap);
        }
        self.text.push_str(text);
        self.gap = Gap::Any;
        self.left -= 1;
    }
}

/// A way to damage a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// A token is left out.
    Remove,
    /// A token stands there twice.
    Twice,
    /// Two tokens next to each other are exchanged.
    Swap,
    /// A token is another one.
    Replace,
    /// A token is added.
    Insert,
    /// A line break is added.
    Break,
    /// A line break is removed.
    Join,
    /// What stands between two tokens is left out.
    Glue,
    /// A letter or sign is another one.
    Letter,
}

const DAMAGES: [Damage; 9] = [
    Damage::Remove,
    Damage::Twice,
    Damage::Swap,
    Damage::Replace,
    Damage::Insert,
    Damage::Break,
    Damage::Join,
    Damage::Glue,
    Damage::Letter,
];

const LETTERS: [char; 24] = [
    '"', '\'', '$', '{', '}', '(', ')', '\\', '/', '*', '#', '@', '_', '0', 'x', '.', '\n', '\r',
    '\t', '\u{a0}', '\u{feff}', 'é', '`', '\0',
];

/// The text with one to three small changes. Often it is still a program.
pub fn damaged(text: &str, rng: &mut Rng) -> String {
    let mut text = text.to_string();
    for _ in 0..[1, 1, 1, 2, 3][rng.below(5)] {
        text = damage(&text, *rng.pick(&DAMAGES), rng);
    }
    text
}

fn damage(text: &str, way: Damage, rng: &mut Rng) -> String {
    let Ok(tokens) = tokens(text) else {
        return text.to_string();
    };
    let tokens: Vec<_> = tokens.into_iter().filter(|t| !t.range.is_empty()).collect();
    if tokens.is_empty() {
        return text.to_string();
    }
    let at = rng.below(tokens.len());
    let one = tokens[at].range.clone();
    // From the end of the token before it to its start.
    let gap = at
        .checked_sub(1)
        .map_or(0, |before| tokens[before].range.end)..one.start;
    let mut out = text.to_string();
    let other = |rng: &mut Rng| match rng.below(6) {
        0 => rng.pick(&HARD).to_string(),
        1 => rng.pick(&SYMBOLS[..SYMBOLS.len() - 2]).to_string(),
        2 => rng.pick(&LOWER).to_string(),
        3 => rng.pick(&NUMBERS).to_string(),
        4 => rng.pick(&UPPER).to_string(),
        _ => text[tokens[rng.below(tokens.len())].range.clone()].to_string(),
    };
    match way {
        Damage::Remove => out.replace_range(one, ""),
        Damage::Twice => {
            let again = format!(" {}", &text[one.clone()]);
            out.insert_str(one.end, &again);
        }
        Damage::Swap => {
            if let Some(next) = tokens.get(at + 1) {
                let swapped = format!(
                    "{}{}{}",
                    &text[next.range.clone()],
                    &text[one.end..next.range.start],
                    &text[one.clone()]
                );
                out.replace_range(one.start..next.range.end, &swapped);
            }
        }
        Damage::Replace => {
            let new = other(rng);
            out.replace_range(one, &new);
        }
        Damage::Insert => {
            let new = format!("{} ", other(rng));
            out.insert_str(one.start, &new);
        }
        Damage::Break => out.insert(one.start, '\n'),
        Damage::Join => {
            let breaks: Vec<_> = text.match_indices('\n').map(|(i, _)| i).collect();
            if !breaks.is_empty() {
                let at = *rng.pick(&breaks);
                out.replace_range(at..=at, " ");
            }
        }
        Damage::Glue => out.replace_range(gap, ""),
        Damage::Letter => {
            let places: Vec<_> = text.char_indices().collect();
            let (at, c) = *rng.pick(&places);
            let new = rng.pick(&LETTERS).to_string();
            out.replace_range(at..at + if rng.chance(50) { c.len_utf8() } else { 0 }, &new);
        }
    }
    out
}
