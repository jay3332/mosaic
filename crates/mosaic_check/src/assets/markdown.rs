//! What the checker itself looks for in a text in Markdown: its pictures, which the program has to come with, and where its first heading ends.
//!
//! `markdown.mos` reads Markdown, and this only finds places. What it takes for a picture by mistake is packed and never shown. What it doesn't find
//! keeps the address that the text has.

use std::collections::HashMap;
use std::ops::Range;

/// The address of a picture in a text.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Address {
    pub place: Range<usize>,
    /// Without the signs that only Markdown needs, as `markdown.with_links` gives it.
    pub text: String,
}

/// Signs that begin an item of a list, with a space behind them.
const POINTS: [&str; 3] = ["- ", "* ", "+ "];

/// How many brackets can be open in an address.
const MOST_OPEN: usize = 32;

/// The addresses of all pictures, and those that a name stands for, as in `[pot]: rice.jpg`.
pub(crate) fn pictures(text: &str) -> Vec<Address> {
    let mut found = Vec::new();
    let mut fence: Option<Fence> = None;
    // The lines that belong together, in which a piece of code can go on in the next line.
    let mut open = 0..0;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let (inside, is_item) = inside(line);
        let is_quote = line.trim_start().starts_with('>');
        if let Some(before) = &fence {
            // A quote ends with its last line, whatever is in it.
            let is_over = before.is_quote && !is_quote;
            if is_over || before.ends_with(inside) {
                fence = None;
            }
            open = start..start;
            if !is_over {
                open = at..at;
                continue;
            }
        }
        fence = Fence::new(inside, is_quote);
        let is_alone = inside.starts_with(['#', '|']);
        if fence.is_some() || is_item || is_alone || inside.trim().is_empty() {
            in_lines(text, open.clone(), &mut found);
            open = start..start;
        }
        if fence.is_some() {
            open = at..at;
            continue;
        }
        named(text, start + (line.len() - inside.len()), at, &mut found);
        open.end = at;
        if is_alone {
            in_lines(text, open.clone(), &mut found);
            open = at..at;
        }
    }
    in_lines(text, open, &mut found);
    found.sort_by_key(|address| address.place.start);
    found
}

/// A line without the spaces and signs of quotes and lists in front of it, and whether it begins an item.
fn inside(line: &str) -> (&str, bool) {
    let mut rest = line;
    let mut is_item = false;
    loop {
        rest = rest.trim_start_matches([' ', '\t', '>']);
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let number = digits
            .strip_prefix(". ")
            .or_else(|| digits.strip_prefix(") "))
            .filter(|_| digits.len() < rest.len());
        let point = POINTS.iter().find_map(|point| rest.strip_prefix(point));
        let Some(next) = point.or(number) else {
            return (rest, is_item);
        };
        rest = next;
        is_item = true;
    }
}

/// The start of a program between two lines with at least three such signs.
struct Fence {
    sign: char,
    count: usize,
    is_quote: bool,
}

impl Fence {
    fn new(line: &str, is_quote: bool) -> Option<Self> {
        let sign = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let rest = line.trim_start_matches(sign);
        let count = line.len() - rest.len();
        let is_fence = count >= 3 && !(sign == '`' && rest.contains('`'));
        is_fence.then_some(Self {
            sign,
            count,
            is_quote,
        })
    }

    fn ends_with(&self, line: &str) -> bool {
        let rest = line.trim_start_matches(self.sign);
        line.len() - rest.len() >= self.count && rest.trim().is_empty()
    }
}

/// `[pot]: rice.jpg`, for a picture that is `![A pot][pot]`.
fn named(text: &str, start: usize, end: usize, found: &mut Vec<Address>) {
    let line = &text[start..end];
    if !line.starts_with('[') || line.starts_with("[^") {
        return;
    }
    let Some(name) = line.find("]:") else {
        return;
    };
    found.extend(address(&text[..end], start + name + 2).map(|(address, _)| address));
}

/// Finds `![A pot](rice.jpg)` in lines that belong together.
fn in_lines(text: &str, lines: Range<usize>, found: &mut Vec<Address>) {
    let text = &text[..lines.end];
    let bytes = text.as_bytes();
    // For each `[` that is open, whether it belongs to a picture.
    let mut open = Vec::new();
    let last = last_signs(bytes, lines.start);
    let mut at = lines.start;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'`' => {
                let count = same(bytes, at);
                at += count;
                if last.get(&count).is_some_and(|last| *last >= at) {
                    at = end_of_code(bytes, at, count).unwrap_or(at);
                }
                continue;
            }
            b'!' if bytes.get(at + 1) == Some(&b'[') => {
                open.push(true);
                at += 1;
            }
            b'[' => open.push(false),
            b']' => {
                if open.pop() == Some(true)
                    && bytes.get(at + 1) == Some(&b'(')
                    && let Some((address, after)) = address(text, at + 2)
                    && is_end(&text[after..])
                {
                    at = address.place.end;
                    found.push(address);
                    continue;
                }
            }
            _ => {}
        }
        at += 1;
    }
}

/// How often the byte at a place is repeated.
fn same(bytes: &[u8], at: usize) -> usize {
    let rest = bytes[at..].iter();
    rest.take_while(|byte| **byte == bytes[at]).count()
}

/// The last place where a number of "`" stands, for each number that there is. So nobody looks for the end of a piece of code that has none.
fn last_signs(bytes: &[u8], mut at: usize) -> HashMap<usize, usize> {
    let mut last = HashMap::new();
    while let Some(next) = bytes[at..].iter().position(|byte| *byte == b'`') {
        at += next;
        let count = same(bytes, at);
        last.insert(count, at);
        at += count;
    }
    last
}

/// Where a piece of code ends that began with `count` signs before `at`.
fn end_of_code(bytes: &[u8], mut at: usize, count: usize) -> Option<usize> {
    while let Some(next) = bytes[at..].iter().position(|byte| *byte == b'`') {
        at += next;
        let here = same(bytes, at);
        at += here;
        if here == count {
            return Some(at);
        }
    }
    None
}

/// Whether the brackets around an address can end here, or have a title before that.
fn is_end(rest: &str) -> bool {
    let next = rest.trim_start();
    next.starts_with(')') || next.len() < rest.len() && next.starts_with(['"', '\'', '('])
}

/// The address behind the spaces at a place, and where the text goes on.
fn address(text: &str, at: usize) -> Option<(Address, usize)> {
    let rest = text[at..].trim_start();
    let start = text.len() - rest.len();
    let (place, after) = match rest.strip_prefix('<') {
        Some(rest) => {
            let end = end_of(rest, |c, _| matches!(c, '>' | '<' | '\n'));
            if !rest[end..].starts_with('>') {
                return None;
            }
            (start + 1..start + 1 + end, start + end + 2)
        }
        None => {
            let end = end_of(rest, |c, open| {
                c <= ' ' || c == ')' && open == 0 || c == '\u{7f}'
            });
            (start..start + end, start + end)
        }
    };
    let text = plain(&text[place.clone()]);
    (!text.is_empty()).then_some((Address { place, text }, after))
}

/// The first place where something stands that ends an address. It gets the sign, and how many `(` are open there.
fn end_of(text: &str, is_end: impl Fn(char, usize) -> bool) -> usize {
    let mut open = 0usize;
    let mut is_escaped = false;
    for (at, c) in text.char_indices() {
        if open > MOST_OPEN {
            return at;
        }
        if std::mem::take(&mut is_escaped) && c.is_ascii_punctuation() {
            continue;
        }
        if is_end(c, open) {
            return at;
        }
        match c {
            '\\' => is_escaped = true,
            '(' => open += 1,
            ')' => open = open.saturating_sub(1),
            _ => {}
        }
    }
    text.len()
}

/// An address without the signs that only Markdown needs.
fn plain(written: &str) -> String {
    let mut text = String::with_capacity(written.len());
    let mut rest = written;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match rest.chars().next() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => {
                text.push(next);
                rest = &rest[1..];
            }
            _ => {
                text.push(c);
                if c == '&' {
                    rest = rest.strip_prefix("amp;").unwrap_or(rest);
                }
            }
        }
    }
    text
}

/// The path in an address, without what stands behind `?` or `#` and with `%20` as a space. Nothing if it leads out of the program, or begins with
/// `/`: then it is one of the web.
pub(crate) fn path_of(address: &str) -> Option<String> {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let path = &address[..end];
    let first = path.split('/').next().unwrap_or(path);
    if path.is_empty() || path.starts_with(['/', '\\']) || first.contains(':') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        let digit = |at: usize| (*after.get(at)? as char).to_digit(16);
        match (byte, digit(0), digit(1)) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                rest = &after[2..];
            }
            _ => {
                bytes.push(*byte);
                rest = after;
            }
        }
    }
    Some(String::from_utf8(bytes).unwrap_or_else(|_| path.to_owned()))
}

/// The other way round: a path as a text in Markdown can have it anywhere.
pub(crate) fn written_path(path: &str) -> String {
    let mut written = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            ' ' | '(' | ')' | '<' | '>' | '%' | '#' | '?' | '\\' | '"' => {
                written += &format!("%{:02X}", u32::from(c));
            }
            c => written.push(c),
        }
    }
    written
}

/// Where a text goes on behind the lines at its start that look like a heading of level 1, and behind the empty lines after them. Only
/// `markdown.mos` knows whether they are one. 0 if they can't be.
pub(crate) fn after_heading(text: &str) -> usize {
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let inside = line.trim_start_matches(' ');
        let is_first = end == 0;
        end += line.len();
        let is_near = line.len() - inside.len() < 4;
        let signs = |sign: char| inside.len() - inside.trim_start_matches(sign).len();
        let is_over = if is_first {
            let rest = &inside[signs('#')..];
            is_near && signs('#') == 1 && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        } else {
            is_near && signs('=') > 0 && inside.trim_end().len() == signs('=')
        };
        if is_over {
            return end + empty_lines(&text[end..]);
        }
        if inside.trim().is_empty() {
            return 0;
        }
    }
    0
}

/// How long the empty lines are with which a text begins.
pub(crate) fn empty_lines(text: &str) -> usize {
    let lines = text.split_inclusive('\n');
    let empty = lines.take_while(|line| line.trim().is_empty());
    empty.map(str::len).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let found = pictures(text).into_iter();
        found.map(|address| address.text).collect()
    }

    #[test]
    fn pictures_and_their_places() {
        let text =
            "Look: ![a *pot*](rice.jpg) and [![x](<a b.png>)](to.md)\n\n[pot]: <c.png> \"C\"";
        let places: Vec<&str> = pictures(text)
            .into_iter()
            .map(|found| &text[found.place])
            .collect();
        assert_eq!(places, ["rice.jpg", "a b.png", "c.png"]);
        for (text, address) in [
            ("![](a.png)", "a.png"),
            ("![]( a.png )", "a.png"),
            ("![a](a.png \"A pot\")", "a.png"),
            ("![a](\n  a.png\n  'A pot')", "a.png"),
            ("![a](a(b).png)", "a(b).png"),
            ("![a](a\\(b.png)", "a(b.png"),
            ("![a](a?b=1&amp;c=2)", "a?b=1&c=2"),
            ("![a [b](c)](a.png)", "a.png"),
            ("![a\\]](a.png)", "a.png"),
            ("![é `]` ü](é.png)", "é.png"),
            ("- ![a](a.png)", "a.png"),
            ("> 1. ![a](a.png)", "a.png"),
            ("| ![a](a.png) |", "a.png"),
            ("# ![a](a.png)", "a.png"),
            ("  [a]:\ta.png", "a.png"),
            ("`a ![a](a.png)", "a.png"),
            ("- a `b\n- c` ![a](a.png)", "a.png"),
            ("~~~\n![a](b.png)\n~~~\n![a](a.png)", "a.png"),
            ("> ```\n> ![a](b.png)\n\n![a](a.png)", "a.png"),
            ("> ```\n> ![b](b.png)\n![a](a.png)", "a.png"),
        ] {
            assert_eq!(found(text), [address], "{text}");
        }
    }

    #[test]
    fn what_is_no_picture() {
        for text in [
            "",
            "![a]",
            "![a](",
            "![a]()",
            "![a](b c)",
            "![a](<b)",
            "[a](b.png)",
            "\\![a](b.png)",
            "!\\[a](b.png)",
            "`![a](b.png)`",
            "`` ` ![a](b.png)\n``",
            "```\n![a](b.png)\n```",
            "````md\n```\n![a](b.png)\n````",
            "  ~~~ a `b`\n![a](b.png)",
            "[^a]: b.png",
            "[a]:",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn anything_can_stand_there() {
        let parts = [
            "[", "]", "(", ")", "!", "`", "```", "~~~", "\\", "<", ">", "\n", " ", "é", "a.png",
            ":", "#", "- ", "1. ", "=", "&amp;", "%4",
        ];
        let mut seed = 3u32;
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..14 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                text += parts[(seed >> 16) as usize % parts.len()];
            }
            for address in pictures(&text) {
                assert_eq!(plain(&text[address.place.clone()]), address.text, "{text}");
                _ = path_of(&address.text);
            }
            _ = &text[after_heading(&text)..];
        }
        // Nor may it take much longer than the text is long.
        for part in ["`", "![", "`a``b", "![a](", "[a]:", "\\", "(", "> "] {
            _ = pictures(&part.repeat(100_000));
        }
        let more: String = (1..1_000).map(|count| "`".repeat(count) + " ").collect();
        assert!(pictures(&more).is_empty());
    }

    #[test]
    fn paths_in_addresses() {
        for (address, path) in [
            ("rice.jpg", Some("rice.jpg")),
            ("../a%20b/%C3%A9.jpg?raw=true#x", Some("../a b/é.jpg")),
            ("50%.jpg", Some("50%.jpg")),
            ("%ff.jpg", Some("%ff.jpg")),
            ("a/b:c.jpg", Some("a/b:c.jpg")),
            ("https://example.com/a.jpg", None),
            ("data:image/png;base64,AA/A", None),
            ("//example.com/a.jpg", None),
            ("/a.jpg", None),
            ("#a", None),
            ("", None),
        ] {
            assert_eq!(path_of(address).as_deref(), path, "{address}");
        }
        for path in ["a b/c (1)#2.jpg", "é/ü?.jpg", "100%25.jpg"] {
            assert_eq!(path_of(&written_path(path)).as_deref(), Some(path));
        }
    }

    #[test]
    fn headings() {
        for (text, rest) in [
            ("# Rice\n\n \nWash it", "Wash it"),
            ("# Rice\nWash it", "Wash it"),
            ("   # Rice #\r\n\r\nWash it", "Wash it"),
            ("#\n    code", "    code"),
            ("# Rice", ""),
            ("Rice\n===\nWash it", "Wash it"),
            ("Rice\nand *beans*\n  =  \n\nWash it", "Wash it"),
        ] {
            assert_eq!(&text[after_heading(text)..], rest, "{text}");
        }
        for text in [
            "",
            "Rice",
            "## Rice",
            "#Rice",
            "    # Rice",
            "Rice\n\n===",
            "Rice\n---\n===",
            "Rice\n= =",
            "===",
        ] {
            let is_one = text == "Rice\n---\n===";
            assert_eq!(after_heading(text) > 0, is_one, "{text}");
        }
        assert_eq!(empty_lines("\n \r\n    a\n"), 4);
    }
}
