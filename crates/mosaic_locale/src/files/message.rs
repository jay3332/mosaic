//! Texts with holes, as programs and files with translations have them.

use std::fmt;
use std::hash::{Hash, Hasher};

/// A text with holes. Two are equal if only spaces inside of the holes differ, and whether a name has braces.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Message {
    parts: Vec<Part>,
}

/// A part of a [`Message`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// Text, with escapes resolved.
    Text(String),
    /// `$name` or `${code}`
    Hole(Hole),
    /// `<1>`: here begins a part with a style of its own.
    Open(u32),
    /// `</1>`
    Close(u32),
}

/// The code of a hole.
#[derive(Clone, Debug)]
pub struct Hole {
    code: String,
}

/// A `${` without its `}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unclosed;

impl Message {
    /// Puts a text together, for the checker, which knows its parts.
    pub fn new(parts: impl IntoIterator<Item = Part>) -> Message {
        let mut message = Message::default();
        for part in parts {
            message.push(part);
        }
        message
    }

    /// Reads a text of a file: `$name`, `${code}` and `<1>`. What shall not be one of these has a `\` in front of it.
    ///
    /// # Errors
    ///
    /// If a hole isn't closed.
    pub fn read(text: &str) -> Result<Message, Unclosed> {
        let mut message = Message::default();
        let mut rest = text;
        while let Some(at) = rest.find(['$', '<']) {
            let (before, from) = rest.split_at(at);
            let text = before.trim_end_matches('\\');
            let slashes = before.len() - text.len();
            let is_escaped = slashes % 2 == 1;
            // A `${` that is only text needs no `}`.
            let special = if is_escaped && from.starts_with('$') {
                None
            } else {
                special(from)?
            };
            // Before anything else, a `\` is a `\`.
            if special.is_none() && !(from.starts_with('$') && slashes > 0) {
                message.push(Part::Text(rest[..=at].to_owned()));
                rest = &rest[at + 1..];
                continue;
            }
            message.push(Part::Text(text.to_owned() + &"\\".repeat(slashes / 2)));
            match special {
                Some((part, length)) if !is_escaped => {
                    message.push(part);
                    rest = &from[length..];
                }
                _ => {
                    message.push(Part::Text(from[..1].to_owned()));
                    rest = &from[1..];
                }
            }
        }
        message.push(Part::Text(rest.to_owned()));
        Ok(message)
    }

    fn push(&mut self, part: Part) {
        match (self.parts.last_mut(), part) {
            (_, Part::Text(text)) if text.is_empty() => {}
            (Some(Part::Text(before)), Part::Text(text)) => before.push_str(&text),
            (_, part) => self.parts.push(part),
        }
    }

    /// Its parts. No two texts stand next to each other.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The holes, in their order.
    pub fn holes(&self) -> impl Iterator<Item = &Hole> {
        self.parts.iter().filter_map(|part| match part {
            Part::Hole(hole) => Some(hole),
            _ => None,
        })
    }

    /// The same text with other holes.
    pub(super) fn with_holes(&self, new: impl Fn(&Hole) -> Hole) -> Message {
        Message::new(self.parts.iter().map(|part| match part {
            Part::Hole(hole) => Part::Hole(new(hole)),
            part => part.clone(),
        }))
    }

    /// Whether there is something to translate: a letter outside of the holes.
    pub fn has_letters(&self) -> bool {
        self.parts
            .iter()
            .any(|part| matches!(part, Part::Text(text) if text.chars().any(char::is_alphabetic)))
    }

    /// The only hole, if there is nothing else.
    pub fn as_hole(&self) -> Option<&Hole> {
        match self.parts.as_slice() {
            [Part::Hole(hole)] => Some(hole),
            _ => None,
        }
    }
}

/// As it stands in a file, before TOML's quotes. [`Message::read`] reads the same message from it.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, part) in self.parts.iter().enumerate() {
            let after = self.parts.get(i + 1);
            match part {
                Part::Text(text) => write_text(f, text, after)?,
                Part::Hole(hole) => {
                    let goes_on = matches!(after, Some(Part::Text(text)) if text.starts_with(unicode_ident::is_xid_continue));
                    if hole.is_name() && !goes_on {
                        write!(f, "${}", hole.code)?;
                    } else {
                        write!(f, "${{{}}}", hole.code)?;
                    }
                }
                Part::Open(n) => write!(f, "<{n}>")?,
                Part::Close(n) => write!(f, "</{n}>")?,
            }
        }
        Ok(())
    }
}

/// Text with a `\` where it could be read as something else.
fn write_text(f: &mut fmt::Formatter, text: &str, after: Option<&Part>) -> fmt::Result {
    let mut rest = text;
    while let Some(at) = rest.find(['$', '<']) {
        let (before, from) = rest.split_at(at);
        let slashes = before.len() - before.trim_end_matches('\\').len();
        let is_special = !matches!(special(from), Ok(None));
        f.write_str(before)?;
        if is_special || (from.starts_with('$') && slashes > 0) {
            f.write_str(&"\\".repeat(slashes + usize::from(is_special)))?;
        }
        f.write_str(&from[..1])?;
        rest = &from[1..];
    }
    f.write_str(rest)?;
    // The next part begins with a `$` or a `<`.
    if after.is_some() {
        f.write_str(&"\\".repeat(rest.len() - rest.trim_end_matches('\\').len()))?;
    }
    Ok(())
}

/// The hole or mark that a text begins with, and how long it is there.
fn special(text: &str) -> Result<Option<(Part, usize)>, Unclosed> {
    if let Some(code) = text.strip_prefix("${") {
        let end = end_of_code(code).ok_or(Unclosed)?;
        return Ok(Some((Part::Hole(Hole::new(&code[..end])), end + 3)));
    }
    if let Some(name) = text.strip_prefix('$') {
        let end = name
            .find(|c| !unicode_ident::is_xid_continue(c))
            .unwrap_or(name.len());
        let name = &name[..end];
        let is_name = name.starts_with(|c| c == '_' || unicode_ident::is_xid_start(c));
        return Ok(is_name.then(|| (Part::Hole(Hole::new(name)), end + 1)));
    }
    let mark = || {
        let (mark, _) = text.strip_prefix('<')?.split_once('>')?;
        let digits = mark.strip_prefix('/').unwrap_or(mark);
        if digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number = digits.parse().ok()?;
        let part = if mark == digits {
            Part::Open(number)
        } else {
            Part::Close(number)
        };
        Some((part, mark.len() + 2))
    };
    Ok(mark())
}

/// Where the `}` is that ends a hole. Braces inside of its texts and characters don't count.
fn end_of_code(code: &str) -> Option<usize> {
    let mut depth = 0;
    let mut at = 0;
    while let Some(c) = code[at..].chars().next() {
        match c {
            '}' if depth == 0 => return Some(at),
            '}' => depth -= 1,
            '{' => depth += 1,
            '"' => at += end_of_text(&code[at + 1..])?,
            '\'' => at += length_of_char(&code[at + 1..]),
            _ => {}
        }
        at += c.len_utf8();
    }
    None
}

/// The length of the rest of a text, with its closing quote.
fn end_of_text(text: &str) -> Option<usize> {
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        match c {
            '"' => return Some(at + 1),
            '\\' => at += text[at + 1..].chars().next()?.len_utf8(),
            '$' if text[at + 1..].starts_with('{') => at += end_of_code(&text[at + 2..])? + 2,
            _ => {}
        }
        at += c.len_utf8();
    }
    None
}

/// The length of what follows a `'`, if it is a character such as `'}'`.
fn length_of_char(text: &str) -> usize {
    let mut chars = text.chars();
    let length = match chars.next() {
        Some('\\') => 1 + chars.next().map_or(0, char::len_utf8),
        Some(c) => c.len_utf8(),
        None => 0,
    };
    if text[length..].starts_with('\'') {
        length + 1
    } else {
        0
    }
}

impl Hole {
    /// A hole with this code, without braces around it.
    pub fn new(code: &str) -> Hole {
        let words: Vec<&str> = code.split_whitespace().collect();
        // Spaces inside of a text mean something.
        let code = if code.contains('"') {
            code.trim().to_owned()
        } else {
            words.join(" ")
        };
        Hole { code }
    }

    /// The code.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Whether it is only a name, which needs no braces.
    pub(super) fn is_name(&self) -> bool {
        self.code
            .starts_with(|c| c == '_' || unicode_ident::is_xid_start(c))
            && self.code.chars().all(unicode_ident::is_xid_continue)
    }

    /// The code without spaces that mean nothing.
    fn bare(&self) -> impl Iterator<Item = char> {
        let mut in_text = false;
        let mut before = '\0';
        let mut spaces = false;
        self.code
            .chars()
            .flat_map(move |c| {
                if c.is_whitespace() && !in_text {
                    spaces = true;
                    return [None, None];
                }
                let is_word = |c: char| unicode_ident::is_xid_continue(c);
                let space = (spaces && is_word(before) && is_word(c)).then_some(' ');
                if c == '"' && !(in_text && before == '\\') {
                    in_text = !in_text;
                }
                (before, spaces) = (c, false);
                [space, Some(c)]
            })
            .flatten()
    }
}

impl PartialEq for Hole {
    fn eq(&self, other: &Hole) -> bool {
        self.bare().eq(other.bare())
    }
}

impl Eq for Hole {}

impl Hash for Hole {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bare().for_each(|c| c.hash(state));
        '}'.hash(state);
    }
}

/// `$name` or `${code}`, as in a text.
impl fmt::Display for Hole {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.is_name() {
            write!(f, "${}", self.code)
        } else {
            write!(f, "${{{}}}", self.code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Part {
        Part::Text(text.to_owned())
    }

    fn hole(code: &str) -> Part {
        Part::Hole(Hole::new(code))
    }

    #[test]
    fn holes_and_marks_are_found() {
        let read = |text: &str| Message::read(text).map(|m| m.parts);
        assert_eq!(
            read("Together $total, by ${day.text(.long)}."),
            Ok(vec![
                text("Together "),
                hole("total"),
                text(", by "),
                hole("day.text(.long)"),
                text(".")
            ])
        );
        assert_eq!(
            read("Read the <1>terms</1>"),
            Ok(vec![
                text("Read the "),
                Part::Open(1),
                text("terms"),
                Part::Close(1)
            ])
        );
        // Braces inside of holes, texts and characters.
        for code in [
            "if a { \"}\" } else { \"b ${c(\"}\")} \\\"\" }",
            "names.join('}')",
            "x.map(y => { y })",
        ] {
            let message = format!("a ${{{code}}} b");
            assert_eq!(read(&message), Ok(vec![text("a "), hole(code), text(" b")]));
        }
        assert_eq!(read("$größe"), Ok(vec![hole("größe")]));
        assert_eq!(read("a ${b"), Err(Unclosed));
    }

    #[test]
    fn everything_else_is_text() {
        for same in [
            "costs $5 $",
            "a < b, 1 <2>3",
            "<b>",
            "</>",
            "<1234>",
            "C:\\",
            "\\n",
            "",
        ] {
            let message = Message::read(same).expect("no hole is open");
            if same == "a < b, 1 <2>3" {
                assert_eq!(message.parts.len(), 3);
                continue;
            }
            let expected = if same.is_empty() {
                vec![]
            } else {
                vec![text(same)]
            };
            assert_eq!(message.parts, expected);
            assert_eq!(message.to_string(), same);
        }
        let read = |text: &str| Message::read(text).map(|m| m.parts);
        assert_eq!(read("\\$total \\<1> \\$5"), Ok(vec![text("$total <1> $5")]));
        assert_eq!(read("\\\\$a"), Ok(vec![text("\\"), hole("a")]));
        assert_eq!(read("\\\\\\$a"), Ok(vec![text("\\$a")]));
    }

    /// Whatever a text is made of, it is the same after it was written and read.
    #[test]
    fn what_is_written_is_read_again() {
        let pieces = [
            text("$"),
            text("\\"),
            text("<1>"),
            text("${"),
            text("a"),
            text("}"),
            text("<"),
            text(" "),
            text("5"),
            hole("a"),
            hole("a.b(\"}\")"),
            Part::Open(1),
            Part::Close(12),
        ];
        let count = pieces.len();
        for number in 0..count.pow(4) {
            let parts = (0..4).map(|i| pieces[number / count.pow(i) % count].clone());
            let message = Message::new(parts);
            let written = message.to_string();
            assert_eq!(Message::read(&written), Ok(message), "{written}");
        }
    }

    #[test]
    fn spaces_in_holes_mean_nothing() {
        let read = |text| Message::read(text).expect("all are closed");
        assert_eq!(read("${ a.b( 1,2 ) }"), read("${a.b(1, 2)}"));
        assert_eq!(read("${a}"), read("$a"));
        assert_ne!(read("${f(\"a b\")}"), read("${f(\"ab\")}"));
        assert_ne!(read("${a is b}"), read("${ais b}"));
        assert_ne!(read("a b"), read("ab"));
        assert_eq!(read("${ a.b(  1,\n 2 ) }s").to_string(), "${a.b( 1, 2 )}s");
        assert_eq!(read("${a}s and ${a} s").to_string(), "${a}s and $a s");
    }

    #[test]
    fn only_letters_are_translated() {
        let has_letters = |text| Message::read(text).is_ok_and(|m| m.has_letters());
        assert!(has_letters("$a of $b"));
        assert!(!has_letters("$a / ${b}: 100 %"));
        assert!(has_letters("保存"));
    }
}
