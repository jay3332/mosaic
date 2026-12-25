//! The head of a file in Markdown: what stands between the two lines `---` at its top.
//!
//! It is a small part of YAML, as GitHub and all editors know it: `name: value`, lists, and one more level. A value without quotes is what its type says. So
//! `title: 2026` is a text for a `string` and a number for an `int`, and the country `no` is never `false`. All that YAML can do beside it is a mistake,
//! because it would be read in another way here than elsewhere.

use std::borrow::Cow;
use std::ops::Range;

use mosaic_base::{Diagnostic, FileId, FixStatus, Span};

use super::data::{Data, Entry, Kind, MARK};

/// The two parts of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Split {
    /// Where the lines between `---` and `---` are. Empty if there are none.
    pub head: Range<usize>,
    /// Where the text begins.
    pub text: usize,
    /// The first line of the file.
    pub first: Range<usize>,
}

/// Finds the head of a file. A file has one only if its first line is `---` and there is another one below.
pub(crate) fn split(file: &str) -> Split {
    let start = if file.starts_with(MARK) {
        MARK.len_utf8()
    } else {
        0
    };
    let mut lines = file[start..].split_inclusive('\n');
    let line = lines.next().unwrap_or_default();
    let first = start..start + line.trim_end().len();
    if line.trim_end() == "---" {
        let below = start + line.len();
        let mut at = below;
        for line in lines {
            if line.trim_end() == "---" {
                return Split {
                    head: below..at,
                    text: at + line.len(),
                    first,
                };
            }
            at += line.len();
        }
    }
    Split {
        head: start..start,
        text: start,
        first,
    }
}

/// Reads the head of a file, or says all that is wrong with how it is written. A file without a head has an empty one.
pub(crate) fn read(file: FileId, text: &str) -> Result<Data<'_>, Vec<Diagnostic>> {
    let Split { head, first, .. } = split(text);
    let mut lines = Vec::new();
    let mut start = head.start;
    for line in text[head].split_inclusive('\n') {
        let inside = line.trim_start_matches(' ');
        let text = inside.trim_end();
        if !text.is_empty() {
            let indent = line.len() - inside.len();
            let at = start + indent;
            lines.push(Line { at, indent, text });
        }
        start += line.len();
    }
    let mut reader = Reader {
        file,
        lines,
        at: 0,
        problems: Vec::new(),
    };
    reader.look_for_tabs();
    let entries = reader.object(0);
    if !reader.problems.is_empty() {
        return Err(reader.problems);
    }
    Ok(Data {
        span: reader.span(first),
        kind: Kind::Object(entries),
    })
}

/// A line in which something stands.
#[derive(Clone, Copy)]
struct Line<'t> {
    /// Where the text is in the file.
    at: usize,
    /// How many spaces are in front of it.
    indent: usize,
    text: &'t str,
}

/// A part of a file: where it begins, and what it is.
#[derive(Clone, Copy)]
struct Part<'t> {
    at: usize,
    text: &'t str,
}

impl<'t> Part<'t> {
    /// What is left behind the first bytes and the spaces after them.
    fn after(self, bytes: usize) -> Self {
        let text = self.text[bytes..].trim_start();
        let at = self.at + self.text.len() - text.len();
        Self { at, text }
    }

    fn range(self) -> Range<usize> {
        self.at..self.at + self.text.len()
    }
}

struct Reader<'t> {
    file: FileId,
    lines: Vec<Line<'t>>,
    /// The next line.
    at: usize,
    problems: Vec<Diagnostic>,
}

/// Something was reported.
struct Wrong;

impl<'t> Reader<'t> {
    fn span(&self, place: Range<usize>) -> Span {
        Span::new(self.file, place.start as u32, place.end as u32)
    }

    fn error(&self, place: Range<usize>, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error("asset.content", self.span(place), message)
    }

    #[cold]
    fn wrong<T>(&mut self, place: Range<usize>, message: impl Into<String>) -> Result<T, Wrong> {
        let problem = self.error(place, message);
        self.problems.push(problem);
        Err(Wrong)
    }

    /// Editors and YAML don't agree on how wide a tab is.
    fn look_for_tabs(&mut self) {
        let lines = std::mem::take(&mut self.lines);
        let lines = lines.into_iter();
        let (bad, right): (Vec<_>, Vec<_>) = lines.partition(|line| line.text.starts_with('\t'));
        self.lines = right;
        for line in bad {
            let tabs = line.text.len() - line.text.trim_start().len();
            let place = line.at..line.at + tabs;
            _ = self.wrong::<()>(place, "a tab can't be in front of a line, only spaces");
        }
    }

    /// Goes over all lines that are further inside.
    fn skip(&mut self, indent: usize) {
        while let Some(line) = self.lines.get(self.at)
            && line.indent > indent
        {
            self.at += 1;
        }
    }

    fn too_far(&mut self, line: Line<'_>, indent: usize) {
        let place = line.at - line.indent..line.at;
        let message = "this line is indented further than the one it belongs to allows";
        _ = self.wrong::<()>(place, message);
        self.skip(indent);
    }

    /// Lines with `name: value`, all indented by `indent`.
    fn object(&mut self, indent: usize) -> Vec<Entry<'t>> {
        let mut entries: Vec<Entry<'t>> = Vec::new();
        while let Some(line) = self.lines.get(self.at).copied() {
            if line.indent < indent {
                break;
            }
            if line.indent > indent {
                self.too_far(line, indent);
                continue;
            }
            self.at += 1;
            let Ok(entry) = self.entry(line) else {
                self.skip(indent);
                continue;
            };
            if let Some(first) = entries.iter().find(|other| other.name == entry.name) {
                let message = format!("`{}` is there already", entry.name);
                let problem = Diagnostic::error("asset.content", entry.span, message)
                    .label(first.span, "the first one");
                self.problems.push(problem);
            }
            entries.push(entry);
        }
        entries
    }

    fn entry(&mut self, line: Line<'t>) -> Result<Entry<'t>, Wrong> {
        let Line { at, indent, text } = line;
        let whole = Part { at, text };
        if text.starts_with('#') {
            return self.wrong(whole.range(), "a head has no comments");
        }
        let is_of_name = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        let end = text.find(':').unwrap_or(0);
        let name = &text[..end];
        if end == 0 || !name.chars().all(is_of_name) {
            return self.wrong(whole.range(), "a line of the head is `name: value`");
        }
        let behind = at + end + 1;
        if !text[end + 1..].is_empty() && !text[end + 1..].starts_with(' ') {
            let message = format!("a space belongs behind `{name}:`");
            let place = self.span(behind..behind);
            let problem = self.error(at..behind, message);
            self.problems
                .push(problem.fix(FixStatus::Certain, "add the space", place, " "));
            return Err(Wrong);
        }
        let span = self.span(at..at + end);
        let rest = whole.after(end + 1);
        let value = if rest.text.is_empty() {
            self.below(span, indent)
        } else {
            self.value(rest)?
        };
        let name = Cow::Borrowed(name);
        Ok(Entry { name, span, value })
    }

    /// What stands in the lines below a name without a value.
    fn below(&mut self, name: Span, indent: usize) -> Data<'t> {
        let nothing = Data {
            span: name,
            kind: Kind::Null,
        };
        let Some(line) = self.lines.get(self.at).copied() else {
            return nothing;
        };
        // The items of a list needn't be indented.
        if line.indent >= indent && line.text.starts_with('-') {
            return self.items(line);
        }
        if line.indent <= indent {
            return nothing;
        }
        if indent > 0 || line.indent != 2 {
            self.too_far(line, indent);
            return nothing;
        }
        Data {
            span: name,
            kind: Kind::Object(self.object(line.indent)),
        }
    }

    /// Lines with `- value`, all indented like the first one.
    fn items(&mut self, first: Line<'t>) -> Data<'t> {
        let mut items = Vec::new();
        while let Some(line) = self.lines.get(self.at).copied()
            && line.indent == first.indent
            && line.text.starts_with('-')
        {
            self.at += 1;
            let Line { at, text, .. } = line;
            if !text.starts_with("- ") {
                _ = self.wrong::<()>(at..at + text.len(), "an item of a list is `- value`");
            } else if let Ok(item) = self.value(Part { at, text }.after(1)) {
                items.push(item);
            } else {
                self.skip(line.indent);
            }
        }
        Data {
            span: self.span(first.at..first.at + 1),
            kind: Kind::List(items),
        }
    }

    /// A value in one line.
    fn value(&mut self, all: Part<'t>) -> Result<Data<'t>, Wrong> {
        if !all.text.starts_with('[') {
            let (value, rest) = self.scalar(all, false)?;
            if !rest.text.is_empty() {
                return self.wrong(rest.range(), "nothing can stand behind the quotes");
            }
            return Ok(value);
        }
        let mut items = Vec::new();
        let mut rest = all.after(1);
        while !rest.text.starts_with(']') {
            let (item, behind) = if rest.text.is_empty() {
                return self.wrong(all.range(), "a list is `[a, b]`, in one line");
            } else {
                self.scalar(rest, true)?
            };
            items.push(item);
            rest = if behind.text.starts_with(',') {
                behind.after(1)
            } else if behind.text.starts_with(']') {
                behind
            } else {
                return self.wrong(all.range(), "a list is `[a, b]`, in one line");
            };
        }
        let rest = rest.after(1);
        if !rest.text.is_empty() {
            return self.wrong(rest.range(), "nothing can stand behind the `]`");
        }
        Ok(Data {
            span: self.span(all.at..all.at + 1),
            kind: Kind::List(items),
        })
    }

    /// A text with or without quotes, and what stands behind it.
    fn scalar(&mut self, all: Part<'t>, in_list: bool) -> Result<(Data<'t>, Part<'t>), Wrong> {
        if all.text.starts_with(['"', '\'']) {
            return self.quoted(all);
        }
        let end = match in_list {
            true => all.text.find([',', ']']).unwrap_or(all.text.len()),
            false => all.text.len(),
        };
        let text = all.text[..end].trim_end();
        let place = all.at..all.at + text.len();
        if !in_list && text.starts_with(['|', '>']) {
            return self.wrong(place, "a text in a head is in one line");
        }
        // YAML does something else with all of these, and never what somebody means who doesn't know that.
        let is_other = text.is_empty()
            || text.starts_with(|c| "&*!|>{}%@`#,[]?".contains(c))
            || matches!(text, "~" | "-")
            || text.starts_with("- ")
            || text.contains(" #")
            || text.contains(": ")
            || text.ends_with(':');
        if is_other {
            let better = format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
            let mut problem =
                self.error(place.clone(), format!("this text needs quotes: {better}"));
            if text.contains(" #") {
                problem = problem.note("a head has no comments");
            }
            let place = self.span(place);
            self.problems
                .push(problem.fix(FixStatus::Likely, "write the quotes", place, better));
            return Err(Wrong);
        }
        let value = Data {
            span: self.span(place),
            kind: Kind::Plain(text.into()),
        };
        Ok((value, all.after(end)))
    }

    fn quoted(&mut self, all: Part<'t>) -> Result<(Data<'t>, Part<'t>), Wrong> {
        let quote = all.text.as_bytes()[0] as char;
        let mut value = String::new();
        let mut chars = all.text.char_indices().skip(1).peekable();
        while let Some((at, c)) = chars.next() {
            let next = chars.peek().map(|(_, next)| *next);
            if c == quote {
                // Two of them are one in the text.
                if quote == '"' || next != Some(quote) {
                    let data = Data {
                        span: self.span(all.at..all.at + at + 1),
                        kind: Kind::Text(value.into()),
                    };
                    return Ok((data, all.after(at + 1)));
                }
                chars.next();
            }
            if c == '\\' && quote == '"' {
                let sign = match next {
                    Some(c @ ('"' | '\\' | '/')) => c,
                    Some('n') => '\n',
                    Some('t') => '\t',
                    _ => {
                        let next = next.unwrap_or(' ');
                        let start = all.at + at;
                        let end = (start + 1 + next.len_utf8()).min(all.at + all.text.len());
                        let message =
                            format!("`\\{next}` means nothing. A backslash itself is `\\\\`");
                        return self.wrong(start..end, message);
                    }
                };
                value.push(sign);
                chars.next();
            } else {
                value.push(c);
            }
        }
        self.wrong(all.range(), "the quotes have no end")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: FileId = FileId(0);

    fn text_of(file: &str) -> &str {
        &file[split(file).text..]
    }

    /// A value as JSON would write it, with `=` in front of what has no quotes.
    fn shown(data: &Data<'_>) -> String {
        let all = |parts: Vec<String>| parts.join(", ");
        match &data.kind {
            Kind::Null => "null".into(),
            Kind::Plain(text) => format!("={text}"),
            Kind::Text(text) => format!("{text:?}"),
            Kind::List(items) => format!("[{}]", all(items.iter().map(shown).collect())),
            Kind::Object(entries) => {
                let entries = entries.iter();
                let entries = entries.map(|e| format!("{}: {}", e.name, shown(&e.value)));
                format!("{{{}}}", all(entries.collect()))
            }
            other => panic!("no head has {other:?}"),
        }
    }

    /// The value of a head, or its mistakes with the lines of the file, from 1, and what is marked.
    fn head(lines: &str) -> Result<String, Vec<String>> {
        let file = format!("---\n{lines}\n---\nText");
        let problems = match read(FILE, &file) {
            Ok(data) => {
                assert_eq!(data.span, Span::new(FILE, 0, 3));
                return Ok(shown(&data));
            }
            Err(problems) => problems,
        };
        let problems = problems.iter().map(|problem| {
            let (start, end) = (problem.span.start as usize, problem.span.end as usize);
            let line = file[..start].matches('\n').count() + 1;
            format!("{line}: {} <{}>", problem.message, &file[start..end])
        });
        Err(problems.collect())
    }

    fn wrong(lines: &str) -> Vec<String> {
        head(lines).expect_err(lines)
    }

    #[test]
    fn a_file_has_a_head_and_a_text() {
        let file = "---\ntitle: Rice\n---\n\n# Rice\n---\n";
        assert_eq!(&file[split(file).head], "title: Rice\n");
        assert_eq!(text_of(file), "\n# Rice\n---\n");
        assert_eq!(text_of("---\n---\nText"), "Text");
        assert_eq!(text_of("---\r\na: b\r\n---\r\nText"), "Text");
        assert_eq!(text_of("\u{feff}---\na: b\n---  \nText"), "Text");
        assert_eq!(text_of("---\na: b\n---"), "");
    }

    #[test]
    fn a_file_without_a_head_is_all_text() {
        for file in [
            "",
            "Text",
            "---",
            "---\ntitle: Rice\n",
            "----\na\n---\n",
            " ---\n---\n",
        ] {
            assert_eq!(text_of(file), file);
            assert!(split(file).head.is_empty());
            assert!(matches!(read(FILE, file), Ok(data) if shown(&data) == "{}"));
        }
        assert_eq!(text_of("\u{feff}Text"), "Text");
        assert_eq!(split("Text \nMore").first, 0..4);
    }

    #[test]
    fn values() {
        let lines = r#"title: Rice, in a pot
quoted: "a \"b\": \\ #c"
single: 'it''s # so'
signs: "a\n\tb\/"
empty:
tags: [food, "slow, very", 3]
none: []
last: [a, ]
steps:
  - Wash it
  - 'Cook: 12 min'
flat:
- a
place:
  country: no
  height: 12.5
  names:
    - x
  more:

url: https://example.com/#a
time: 12:30
end: true"#;
        let values = [
            "title: =Rice, in a pot",
            r##"quoted: "a \"b\": \\ #c""##,
            r##"single: "it's # so""##,
            r#"signs: "a\n\tb/""#,
            "empty: null",
            r#"tags: [=food, "slow, very", =3]"#,
            "none: []",
            "last: [=a]",
            r#"steps: [=Wash it, "Cook: 12 min"]"#,
            "flat: [=a]",
            "place: {country: =no, height: =12.5, names: [=x], more: null}",
            "url: =https://example.com/#a",
            "time: =12:30",
            "end: =true",
        ];
        assert_eq!(head(lines), Ok(format!("{{{}}}", values.join(", "))));
        // The lines of Windows end in another way.
        let lines = "title: Rice\r\n\r\ntags:\r\n  - a\r";
        assert_eq!(head(lines).as_deref(), Ok("{title: =Rice, tags: [=a]}"));
    }

    #[test]
    fn mistakes_stand_where_they_are() {
        let name = "a line of the head is `name: value`";
        let far = "this line is indented further than the one it belongs to allows";
        let list = "a list is `[a, b]`, in one line";
        for (lines, message) in [
            ("title", format!("2: {name} <title>")),
            (": a", format!("2: {name} <: a>")),
            ("a b: c", format!("2: {name} <a b: c>")),
            (
                "title:Rice",
                "2: a space belongs behind `title:` <title:>".into(),
            ),
            (
                "title: a\n\ntitle: b",
                "4: `title` is there already <title>".into(),
            ),
            (
                "title: a: b",
                "2: this text needs quotes: \"a: b\" <a: b>".into(),
            ),
            (
                "title: a #b",
                "2: this text needs quotes: \"a #b\" <a #b>".into(),
            ),
            ("title: a:", "2: this text needs quotes: \"a:\" <a:>".into()),
            ("title: *a", "2: this text needs quotes: \"*a\" <*a>".into()),
            ("title: ~", "2: this text needs quotes: \"~\" <~>".into()),
            (
                "title: {a: b}",
                "2: this text needs quotes: \"{a: b}\" <{a: b}>".into(),
            ),
            (
                "title: |\n  a\n  b",
                "2: a text in a head is in one line <|>".into(),
            ),
            ("title: \"a", "2: the quotes have no end <\"a>".into()),
            (
                "title: \"a\\",
                "2: `\\ ` means nothing. A backslash itself is `\\\\` <\\>".into(),
            ),
            ("title: 'a", "2: the quotes have no end <'a>".into()),
            (
                "title: \"a\" b",
                "2: nothing can stand behind the quotes <b>".into(),
            ),
            (
                "title: \"\\q\"",
                "2: `\\q` means nothing. A backslash itself is `\\\\` <\\q>".into(),
            ),
            ("tags: [a", format!("2: {list} <[a>")),
            ("tags: [", format!("2: {list} <[>")),
            ("tags: [\"a\" b]", format!("2: {list} <[\"a\" b]>")),
            (
                "tags: [a] b",
                "2: nothing can stand behind the `]` <b>".into(),
            ),
            (
                "tags: [[a]]",
                "2: this text needs quotes: \"[a\" <[a>".into(),
            ),
            (
                "tags: [a, , b]",
                "2: this text needs quotes: \"\" <>".into(),
            ),
            (
                "tags:\n  - a\n  -b\n  - c",
                "4: an item of a list is `- value` <-b>".into(),
            ),
            (
                "place:\n    country: a\n    city: b",
                format!("3: {far} <    >"),
            ),
            ("place:\n  country:\n    a: b", format!("4: {far} <    >")),
            ("title: a\n  b: c\n  d: e", format!("3: {far} <  >")),
            (
                "# title: a",
                "2: a head has no comments <# title: a>".into(),
            ),
            (
                "a: b\n\ttitle: a",
                "3: a tab can't be in front of a line, only spaces <\t>".into(),
            ),
        ] {
            assert_eq!(wrong(lines), [message], "{lines}");
        }
    }

    #[test]
    fn all_mistakes_are_found() {
        let lines = "title\nday: 'a\ntags:\n  - [b]\n  - c: d\nplace:\n  country: *a\norder: 1";
        let lines: Vec<_> = wrong(lines).iter().map(|at| at[..1].to_owned()).collect();
        assert_eq!(lines, ["2", "3", "6", "8"]);
    }

    #[test]
    fn anything_can_stand_there() {
        // No text may stop the reader, whatever it has at its end.
        let parts = [
            "-", ":", " ", "\n", "\"", "'", "[", "]", ",", "a", "\\", "é", "\t", "\r", "#",
        ];
        let mut seed = 7u32;
        for _ in 0..20_000 {
            let mut lines = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                lines += parts[(seed >> 16) as usize % parts.len()];
            }
            _ = head(&lines);
        }
    }
}
