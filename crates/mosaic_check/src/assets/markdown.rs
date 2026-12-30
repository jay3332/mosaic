//! What the checker itself looks for in a text in Markdown: its pictures, which the program has to come with, its links to other texts, where its first
//! heading ends, which parts can have an address that changes, its tags, and HTML, which Markdown shows as text here.
//!
//! `markdown.mos` reads Markdown, and this only finds places. What it takes for a picture by mistake is packed and never shown. What it doesn't find
//! keeps the address that the text has.

use std::collections::HashMap;
use std::ops::Range;

/// The address of a picture in a text, or of a link to another text.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Address {
    /// Of a link only the path, without what stands behind `?` or `#`.
    pub place: Range<usize>,
    pub is_link: bool,
    /// Without the signs that only Markdown needs, as `markdown.with_links` gives it.
    pub text: String,
}

/// Signs that begin an item of a list, with a space behind them.
const POINTS: [&str; 3] = ["- ", "* ", "+ "];

/// How many brackets can be open in an address.
const MOST_OPEN: usize = 32;

/// The addresses of all pictures and of all links to files that end with `.md`, and those that a name stands for, as in `[pot]: rice.jpg`.
pub(crate) fn addresses(text: &str) -> Vec<Address> {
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
            // A quote ends with its last line, whatever is in it. What looks like an end in a quote or an item is a line of the program.
            let is_over = before.is_quote && !is_quote;
            let is_end = before.is_quote == is_quote && !is_item && before.ends_with(inside);
            if is_over || is_end {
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
        line.len() - rest.len() >= self.count && is_blank(rest)
    }
}

/// The address of a link, if it leads to another text.
fn link(mut address: Address, text: &str) -> Option<Address> {
    let path = path_of(&address.text)?;
    let written = &text[address.place.clone()];
    let count = written.find(['?', '#']).unwrap_or(written.len());
    address.place.end = address.place.start + count;
    address.is_link = true;
    (super::ending(&path)? == "md").then_some(address)
}

/// `[pot]: rice.jpg`, for a picture that is `![A pot][pot]`. Most of such addresses are those of links, so the ending says whether it is one.
fn named(text: &str, start: usize, end: usize, found: &mut Vec<Address>) {
    let line = &text[start..end];
    if !line.starts_with('[') || line.starts_with("[^") {
        return;
    }
    let Some(name) = line.find("]:") else {
        return;
    };
    let Some((address, _)) = address(&text[..end], start + name + 2) else {
        return;
    };
    let is_picture = |path: String| super::kind(&path).is_some();
    if path_of(&address.text).is_some_and(is_picture) {
        found.push(address);
    } else {
        found.extend(link(address, text));
    }
}

/// Finds `![A pot](rice.jpg)` and `[beans](beans.md)` in lines that belong together.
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
                if let Some(is_picture) = open.pop()
                    && bytes.get(at + 1) == Some(&b'(')
                    && let Some((address, after)) = address(text, at + 2)
                    && is_end(&text[after..])
                {
                    if is_picture {
                        at = address.place.end;
                        found.push(address);
                        continue;
                    }
                    found.extend(link(address, text));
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
    let address = Address {
        text: plain(&text[place.clone()]),
        place,
        is_link: false,
    };
    (!address.text.is_empty()).then_some((address, after))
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

/// Where a text goes on behind the heading of level 1 with which it begins, and behind the empty lines after it. 0 if there is none.
pub(crate) fn after_heading(text: &str) -> usize {
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let inside = line.trim_start_matches(' ');
        let is_near = line.len() - inside.len() < 4 && !inside.starts_with('\t');
        let is_first = end == 0;
        end += line.len();
        let is_over = if is_first {
            let rest = inside.strip_prefix('#');
            rest.is_some_and(|rest| is_near && is_apart(rest))
        } else {
            let rest = inside.trim_start_matches('=');
            is_near && rest.len() < inside.len() && is_blank(rest)
        };
        if is_over {
            return end + empty_lines(&text[end..]);
        }
        if is_first && !is_near || !is_words(line) {
            return 0;
        }
    }
    0
}

/// Whether a line can be one of a heading above `===`, and nothing else.
fn is_words(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t']);
    let behind = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let signs = if behind.len() < line.len() {
        &['.', ')'][..]
    } else {
        &['-', '+', '*']
    };
    let is_item = behind.strip_prefix(signs).is_some_and(is_apart);
    let name = line.trim_start_matches('#');
    let is_heading = (1..=6).contains(&(line.len() - name.len())) && is_apart(name);
    let is_line = line.trim_end().chars().all(|c| "-*_=:| \t".contains(c));
    let is_other = is_item || is_heading || is_line || line.starts_with(['>', ':']);
    !is_other && !line.contains("]:") && Fence::new(line, false).is_none()
}

/// Whether a line ends here, or goes on with a space.
fn is_apart(rest: &str) -> bool {
    rest.starts_with([' ', '\t']) || is_blank(rest)
}

/// Whether nothing stands in a line. For Markdown, only these two are spaces.
fn is_blank(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.chars().all(|c| matches!(c, ' ' | '\t'))
}

/// How long the empty lines are with which a text begins.
pub(crate) fn empty_lines(text: &str) -> usize {
    let lines = text.split_inclusive('\n');
    lines.take_while(|line| is_blank(line)).map(str::len).sum()
}

/// Names of HTML that people write in Markdown, in the order of the alphabet. A sign such as `<T>` is none.
const HTML: [&str; 51] = [
    "a",
    "abbr",
    "audio",
    "b",
    "big",
    "blockquote",
    "br",
    "button",
    "center",
    "cite",
    "code",
    "dd",
    "del",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "script",
    "small",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "ul",
    "video",
];

/// What stands in a text and isn't Markdown alone.
#[derive(Default, PartialEq, Eq, Debug)]
pub(crate) struct Others {
    /// The names of tags, such as `forecast` in `::forecast{city="Oslo"}`.
    pub tags: Vec<Range<usize>>,
    /// HTML, from `<` to `>`.
    pub html: Vec<Range<usize>>,
}

/// Finds tags and HTML outside of programs.
pub(crate) fn others(text: &str) -> Others {
    let mut found = Others::default();
    let mut fence: Option<Fence> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let (inside, is_item) = inside(line);
        let is_quote = line.trim_start().starts_with('>');
        if let Some(before) = &fence {
            let is_over = before.is_quote && !is_quote;
            if is_over || !is_item && before.ends_with(inside) {
                fence = None;
            }
            if !is_over {
                continue;
            }
        }
        fence = Fence::new(inside, is_quote);
        // A program without signs around it is indented.
        let is_program = !is_item && !is_quote && line.starts_with(['\t', ' ']) && {
            let spaces = &line[..line.len() - inside.len()];
            spaces.contains('\t') || spaces.len() >= 4
        };
        if fence.is_some() || is_program {
            continue;
        }
        let start = start + (line.len() - inside.len());
        if let Some(name) = tag_in(inside) {
            found.tags.push(start + name.start..start + name.end);
        } else {
            html_in(inside, start, &mut found.html);
        }
    }
    found
}

/// The name in `::name{…}` or `:::name{…}`, if that is all of the line.
fn tag_in(line: &str) -> Option<Range<usize>> {
    let rest = line.trim_start_matches(':');
    let start = line.len() - rest.len();
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let behind = rest.trim_start_matches(is_name);
    let name = &rest[..rest.len() - behind.len()];
    let has_values = behind.starts_with('{') && behind.trim_end().ends_with('}');
    let is_tag = start >= 2
        && name.starts_with(|c: char| !c.is_ascii_digit())
        && (is_blank(behind) || has_values);
    is_tag.then_some(start..start + name.len())
}

/// Finds `<br>`, `</b>` and `<!-- … -->` in a line, but not in code.
fn html_in(line: &str, start: usize, found: &mut Vec<Range<usize>>) {
    let bytes = line.as_bytes();
    let last = last_signs(bytes, 0);
    // So nobody looks for an end that isn't there again and again.
    let last_end = line.rfind('>');
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 2,
            b'`' => {
                let count = same(bytes, at);
                at += count;
                if last.get(&count).is_some_and(|last| *last >= at) {
                    at = end_of_code(bytes, at, count).unwrap_or(at);
                }
            }
            b'<' => {
                let rest = &line[at..];
                let end = if rest.starts_with("<!--") {
                    Some(
                        rest.find("-->")
                            .map_or(rest.trim_end().len(), |end| end + 3),
                    )
                } else {
                    let name = rest[1..].strip_prefix('/').unwrap_or(&rest[1..]);
                    let behind = name.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
                    let is_apart = behind.starts_with(['>', '/', ' ', '\t']);
                    let name = name[..name.len() - behind.len()].to_ascii_lowercase();
                    let is_html = is_apart && HTML.binary_search(&&*name).is_ok();
                    let has_end = is_html && last_end.is_some_and(|end| end > at);
                    has_end.then(|| rest.find('>')).flatten().map(|end| end + 1)
                };
                if let Some(end) = end {
                    found.push(start + at..start + at + end);
                }
                at += end.unwrap_or(1);
            }
            _ => at += 1,
        }
    }
}

/// A text in parts, of which only the second, the fourth and so on can have an address that changes. `markdown.mos` reads those and no others, so a long
/// text costs little.
pub(crate) fn parts(text: &str, has_pictures: bool) -> Vec<&str> {
    // An address behind `](` or `]:` that isn't one of the web, nor a place in the same text.
    let can_change = |rest: &str| {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('<').unwrap_or(rest);
        let mut others = ["https://", "http://", "#"].iter();
        let is_other = others.any(|start| rest.starts_with(start));
        let line = rest.split('\n').next().unwrap_or(rest);
        let is_text = |ending: &[u8]| ending.eq_ignore_ascii_case(b".md");
        // Nobody goes through a long line for each of its signs.
        !is_other && (has_pictures || line.len() > 1000 || line.as_bytes().windows(3).any(is_text))
    };
    let has_address = |part: &str| {
        let mut places = part.match_indices("](").chain(part.match_indices("]:"));
        places.any(|(at, sign)| can_change(&part[at + sign.len()..]))
    };
    let cuts = cuts(text).unwrap_or_default();
    let mut parts = Vec::new();
    let (mut start, mut at) = (0, 0);
    for cut in cuts.into_iter().chain([text.len()]) {
        let is_read = parts.len() % 2 == 1;
        if has_address(&text[at..cut]) != is_read {
            parts.push(&text[start..at]);
            start = at;
        }
        at = cut;
    }
    parts.push(&text[start..]);
    parts
}

/// Places where a text can be cut, so that each part alone means what it means in the whole: a line that isn't indented, behind an empty one. Nothing if
/// that isn't sure, because an address has a name that is used somewhere else, or because it isn't clear where a program begins and ends.
fn cuts(text: &str) -> Option<Vec<usize>> {
    let mut cuts = Vec::new();
    let mut fence: Option<(Fence, usize)> = None;
    let mut is_behind_empty = true;
    // Whether one of the lines that belong together begins like `[a]: b`.
    let mut has_name = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let (inside, _) = inside(line);
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if let Some((open, margin)) = &fence {
            if is_blank(line) {
                continue;
            }
            // It would end with the item of a list that it is in.
            if spaces < *margin {
                return None;
            }
            if open.ends_with(inside) {
                if line.len() - inside.len() != *margin || spaces != *margin {
                    return None;
                }
                fence = None;
            }
            continue;
        }
        let first = |c: char| " \t>-+*.)".contains(c) || c.is_ascii_digit();
        let is_name = line.trim_start_matches(first).starts_with('[');
        has_name = is_name || has_name && !is_blank(line);
        if has_name && line.contains("]:") {
            return None;
        }
        if is_behind_empty && !line.starts_with([' ', '\t']) && !is_blank(line) {
            cuts.push(start);
        }
        let margin = &line[..line.len() - inside.len()];
        fence = Fence::new(inside, false).map(|fence| (fence, margin.len()));
        let has_number = margin.contains(|c: char| c.is_ascii_digit());
        let is_unclear = margin.contains("    ")
            || margin.contains(['\t', '>'])
            || margin.len() > 12
            || has_number && !is_behind_empty;
        // A tab behind the sign of an item, and what looks like code in a line.
        let is_hidden = fence.is_none()
            && line.contains('\t')
            && (line.contains("```") || line.contains("~~~"));
        if fence.is_some() && is_unclear || is_hidden {
            return None;
        }
        is_behind_empty = is_blank(line);
    }
    Some(cuts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let found = addresses(text).into_iter();
        let pictures = found.filter(|address| !address.is_link);
        pictures.map(|address| address.text).collect()
    }

    #[test]
    fn pictures_and_their_places() {
        let text =
            "Look: ![a *pot*](rice.jpg) and [![x](<a b.png>)](to.md)\n\n[pot]: <c.png> \"C\"";
        let places: Vec<&str> = addresses(text)
            .into_iter()
            .map(|found| &text[found.place])
            .collect();
        assert_eq!(places, ["rice.jpg", "a b.png", "to.md", "c.png"]);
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
            (
                "```\n> ```\n> ![b](b.png)\n> ```\n```\n![a](a.png)",
                "a.png",
            ),
            ("```\n- ```\n  ![b](b.png)\n```\n![a](a.png)", "a.png"),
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
            "[a]: b.md\n[c]: ../\n[d]: e.png/f\n[g]: https://h.i/j.png",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn links_to_other_texts() {
        let text = "[a](b.md#c) [d *e*](<f g.MD?h> \"I\") `[j](k.md)`\n[l]: ../m%20n.md#o\n\n\
                    [p](q) [r](/s.md) [t](https://u.v/w.md) [x](#y.md) \\[z](a.md)\n```\n[b](c.md)\n```\n";
        let found = addresses(text).into_iter();
        let links = found.map(|found| (found.is_link, &text[found.place], found.text));
        let links: Vec<_> = links.collect();
        assert_eq!(
            links,
            [
                (true, "b.md", "b.md#c".to_owned()),
                (true, "f g.MD", "f g.MD?h".to_owned()),
                (true, "../m%20n.md", "../m%20n.md#o".to_owned()),
            ]
        );
    }

    #[test]
    fn tags_and_html() {
        assert!(HTML.is_sorted());
        let found = |text: &str| {
            let Others { tags, html } = others(text);
            let all = tags.into_iter().chain(html);
            all.map(|place| text[place].to_owned()).collect::<Vec<_>>()
        };
        for (text, all) in [
            ("::forecast{city=\"Oslo\"}\na", &["forecast"][..]),
            (
                ":::box\nWash <b class=x>it</b>\n:::\n",
                &["box", "<b class=x>", "</b>"],
            ),
            ("> - ::a-b_1 \n", &["a-b_1"]),
            (
                "a<br/>b <!-- c --> <IMG src=a.png>",
                &["<br/>", "<!-- c -->", "<IMG src=a.png>"],
            ),
            ("<!-- a\nb -->", &["<!-- a"]),
            ("`a <b>` ``<i>", &["<i>"]),
            ("```\n<b>\n::a\n```\n<hr>", &["<hr>"]),
        ] {
            assert_eq!(found(text), all, "{text}");
        }
        for text in [
            "",
            ":a",
            "::",
            ":::",
            "::1a",
            "::a b",
            "::a{b",
            "a ::b",
            "    ::a",
            "\t<b>",
            "~~~\n<b>\n::a",
            "`<b>`",
            "\\<b>",
            "List<T> <https://a.b> <a@b.c> <bold> a < b > c <b",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn anything_can_stand_there() {
        let signs = [
            "[", "]", "(", ")", "!", "`", "```", "~~~", "\\", "<", ">", "\n", " ", "é", "a.png",
            "a.md", ":", "#", "- ", "1. ", "=", "&amp;", "%4",
        ];
        let mut seed = 3u32;
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..14 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                text += signs[(seed >> 16) as usize % signs.len()];
            }
            for address in addresses(&text) {
                let written = plain(&text[address.place.clone()]);
                assert!(address.is_link || written == address.text, "{text}");
                _ = path_of(&address.text);
            }
            _ = &text[after_heading(&text)..];
            let Others { tags, html } = others(&text);
            for place in tags.into_iter().chain(html) {
                _ = &text[place];
            }
            for has_pictures in [true, false] {
                assert_eq!(parts(&text, has_pictures).concat(), text);
            }
        }
        // Nor may it take much longer than the text is long.
        for part in [
            "`", "![", "`a``b", "![a](", "[a](b.md", "[a]:", "\\", "(", "> ", "<a ", "<!--",
        ] {
            _ = addresses(&part.repeat(100_000));
            _ = parts(&part.repeat(100_000), false);
            _ = others(&part.repeat(100_000));
        }
        let more: String = (1..1_000).map(|count| "`".repeat(count) + " ").collect();
        assert!(addresses(&more).is_empty());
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
    fn parts_that_are_read() {
        let text = "a\n\nb [c](d.md)\n- e\n\n- f\n\n  g [h](i.md)\n\nj\n[k](l)\n\nm";
        assert_eq!(
            parts(text, false),
            [
                "a\n\n",
                "b [c](d.md)\n- e\n\n- f\n\n  g [h](i.md)\n\n",
                "j\n[k](l)\n\nm"
            ]
        );
        assert_eq!(parts(text, true)[1..].concat(), text[3..]);
        for text in ["[a](b.md)", "[a](B.MD#c)"] {
            assert_eq!(parts(text, false), ["", text]);
        }
        for text in [
            "",
            "a.md\n\nb",
            "[a](b)\n\n[c]: d",
            "```\na.md",
            "[a](<https://b.c/d.md>)",
            "[a](#b)",
        ] {
            assert_eq!(parts(text, false), [text]);
        }
        let text = "a [b]: c\n\n[d](e.md)";
        assert_eq!(parts(text, false), ["a [b]: c\n\n", "[d](e.md)"]);
        // Programs stay in one piece, also in a list.
        let program = "- ```\n  a\n\n  [b](c.md)\n  ```\n\nd";
        assert_eq!(parts(program, false)[1], &program[..program.len() - 1]);
        // Whatever isn't clear is read as a whole.
        for text in [
            "a\n\n[b][c]\n\n[c]: d.md",
            "a\n\n> 1. [b\n> c]: d.md",
            "a\n\n    ```\n\n[b](c.md)",
            "a\n\n-\t```\n\n[b](c.md)",
            "a\n\n- ```\n```\n\n[b](c.md)",
            "a\n\n```\n- ```\n\n[b](c.md)",
            "a\n\n> ```\n\n[b](c.md)",
            "a\n2. ```\n\n[b](c.md)",
        ] {
            assert_eq!(parts(text, false), ["", text], "{text}");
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
            ("*Rice* | 2.5 `kg`\n=\nWash it", "Wash it"),
            ("2026\n#1\n===\nWash it", "Wash it"),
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
            "\tRice\n===",
            "- Rice\n===",
            "2)\n===",
            "> Rice\n===",
            "Rice\n## Beans\n===",
            "```\n===\n```",
            "[a]: b\n===",
            ":::note\nRice\n===",
            "a|b\n-|-\n===",
        ] {
            assert_eq!(after_heading(text), 0, "{text}");
        }
        assert_eq!(empty_lines("\n \r\n    a\n"), 4);
    }
}
