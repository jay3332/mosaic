//! Strings, their interpolations, and characters.

use mosaic_base::{Diagnostic, Edit, FixStatus, Symbol};

use super::{BraceInString, Lexer};
use crate::token::TokenKind as T;

/// What a string starts and ends with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Quote {
    /// `"`: ends on its own line.
    Double,
    /// `"""`
    Triple,
    /// `` ` ``, from JavaScript.
    Backtick,
}

/// A string whose text or interpolation is being read.
pub(super) struct OpenString {
    quote: Quote,
    /// Index of its `StrStart` token.
    start: usize,
    /// Index of the last `StrOpen` token.
    open: usize,
    /// Braces open in the current interpolation.
    pub(super) braces: u32,
    /// For backtick strings, what turns the string into a Mosaic one.
    edits: Vec<Edit>,
}

/// Bytes that end the quick scan of a string.
static SPECIAL: [bool; 256] = {
    let mut table = [false; 256];
    table[b'"' as usize] = true;
    table[b'\\' as usize] = true;
    table[b'$' as usize] = true;
    table[b'{' as usize] = true;
    table[b'\n' as usize] = true;
    table[b'\r' as usize] = true;
    table
};

impl Lexer<'_> {
    /// At `"` or `` ` ``.
    pub(super) fn string(&mut self) {
        let start = self.pos;
        let (quote, len) = if self.bytes[start] == b'`' {
            if self.newline && self.bytes[start..].starts_with(b"```") {
                return self.markdown_fence();
            }
            (Quote::Backtick, 1)
        } else if self.bytes[start..].starts_with(b"\"\"\"") {
            (Quote::Triple, 3)
        } else {
            let mut i = start + 1;
            while self.bytes.get(i).is_some_and(|b| !SPECIAL[*b as usize]) {
                i += 1;
            }
            if self.bytes.get(i) == Some(&b'"') {
                self.pos = i + 1;
                return self.push(T::Str, start, i + 1);
            }
            (Quote::Double, 1)
        };
        self.strings.push(OpenString {
            quote,
            start: self.out.tokens.len(),
            open: 0,
            braces: 0,
            edits: Vec::new(),
        });
        self.emit(T::StrStart, len);
        self.string_body();
    }

    /// Reads string text up to the end of the innermost open string or its next `${`.
    pub(super) fn string_body(&mut self) {
        let Some(quote) = self.strings.last().map(|s| s.quote) else {
            return;
        };
        let mut from = self.pos;
        loop {
            let Some(&b) = self.bytes.get(self.pos) else {
                let end = if quote == Quote::Double {
                    self.guess_end(from, self.pos)
                } else {
                    self.pos
                };
                self.text_piece(from, end);
                return self.unclosed_string(end, quote);
            };
            match b {
                b'"' if quote == Quote::Double => return self.close_string(from, 1),
                b'"' if quote == Quote::Triple => {
                    if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                        return self.close_string(from, 3);
                    }
                    self.pos += 1;
                }
                b'"' => {
                    self.edit_backtick(self.pos, "\\");
                    self.pos += 1;
                }
                b'`' if quote == Quote::Backtick => return self.close_string(from, 1),
                b'\n' | b'\r' if quote == Quote::Double => {
                    let end = self.guess_end(from, self.pos);
                    self.text_piece(from, end);
                    return self.unclosed_string(end, quote);
                }
                b'\\' => self.escape(quote),
                b'$' if self.at(1) == b'{' => {
                    self.text_piece(from, self.pos);
                    let open = self.out.tokens.len();
                    self.emit(T::StrOpen, 2);
                    if let Some(string) = self.strings.last_mut() {
                        string.open = open;
                        string.braces = 0;
                    }
                    return;
                }
                b'$' if self.name_starts(self.pos + 1) => {
                    if quote == Quote::Backtick {
                        self.edit_backtick(self.pos, "\\");
                        self.pos += 1;
                        continue;
                    }
                    self.text_piece(from, self.pos);
                    let start = self.pos;
                    self.pos += 1;
                    self.skip_word();
                    self.push(T::StrName, start, self.pos);
                    from = self.pos;
                }
                b'{' => {
                    self.brace_in_string();
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
    }

    fn name_starts(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(b) if b.is_ascii() => b.is_ascii_alphabetic() || *b == b'_',
            Some(_) => self.text[at..]
                .chars()
                .next()
                .is_some_and(unicode_ident::is_xid_start),
            None => false,
        }
    }

    fn text_piece(&mut self, from: usize, to: usize) {
        if from < to {
            self.push(T::StrText, from, to);
        }
    }

    fn close_string(&mut self, from: usize, quote_len: usize) {
        self.text_piece(from, self.pos);
        self.emit(T::StrEnd, quote_len);
        self.finish_string(false);
    }

    /// The innermost string has its last token. Without interpolation, its tokens become one.
    fn finish_string(&mut self, broken: bool) {
        let Some(string) = self.strings.pop() else {
            return;
        };
        let end = self.pos;
        let tokens = &mut self.out.tokens;
        let plain = tokens[string.start + 1..]
            .iter()
            .all(|t| matches!(t.kind, T::StrText | T::StrEnd));
        let start = tokens[string.start].span;
        if plain {
            tokens.truncate(string.start + 1);
            tokens[string.start].kind = T::Str;
            tokens[string.start].span.end = end as u32;
        }
        if broken && let Some(last) = tokens.last_mut() {
            last.broken = true;
        }
        if string.quote == Quote::Backtick {
            self.report_backtick(start.start as usize, end, broken, string.edits);
        }
    }

    /// ```` ```mosaic ```` around a file that was copied out of a document.
    #[cold]
    fn markdown_fence(&mut self) {
        let start = self.pos;
        let mut end = start;
        while !matches!(self.bytes.get(end), None | Some(b'\n' | b'\r')) {
            end += 1;
        }
        let span = self.span(start, end);
        self.report(
            Diagnostic::error(
                "syntax.markdown",
                span,
                "a file holds only code, without the fence of a Markdown block",
            )
            .fix(FixStatus::Certain, "remove it", span, ""),
        );
        self.pos = end;
        self.push(T::Error, start, end);
    }

    #[cold]
    fn edit_backtick(&mut self, at: usize, text: &str) {
        let edit = Edit {
            span: self.span(at, at),
            text: text.to_owned(),
        };
        if let Some(string) = self.strings.last_mut() {
            string.edits.push(edit);
        }
    }

    #[cold]
    fn report_backtick(&mut self, start: usize, end: usize, broken: bool, inner: Vec<Edit>) {
        let mut diagnostic = Diagnostic::error(
            "syntax.quotes",
            self.span(start, start + 1),
            "strings are written with `\"`, not a backtick",
        )
        .note("Every string interpolates `$name` and `${expression}`.");
        if !broken {
            let quote = if self.bytes[start..end].contains(&b'\n') {
                "\"\"\""
            } else {
                "\""
            };
            let mut edits = vec![Edit {
                span: self.span(start, start + 1),
                text: quote.to_owned(),
            }];
            edits.extend(inner);
            edits.push(Edit {
                span: self.span(end - 1, end),
                text: quote.to_owned(),
            });
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "use double quotes", edits);
        }
        self.report(diagnostic);
    }

    /// The string ends at `end` without its closing quote.
    #[cold]
    fn unclosed_string(&mut self, end: usize, quote: Quote) {
        let start = self.strings.last().map_or(0, |s| s.start);
        let opening = self.out.tokens[start].span;
        let text = match quote {
            Quote::Double => "\"",
            Quote::Triple => "\"\"\"",
            Quote::Backtick => "`",
        };
        self.pos = end;
        self.push(T::StrEnd, end, end);
        let message = if quote == Quote::Double {
            "this string is not closed on its line"
        } else {
            "this string is never closed"
        };
        let mut diagnostic = Diagnostic::error("syntax.unclosed_string", opening, message).fix(
            FixStatus::Likely,
            format!("add `{text}`"),
            self.span(end, end),
            text,
        );
        if quote == Quote::Double {
            diagnostic = diagnostic.note("Text over several lines goes between `\"\"\"`.");
        }
        self.report(diagnostic);
        self.unclosed_at = Some(end);
        self.finish_string(true);
    }

    /// Where a string without a closing quote most likely ends: before closing brackets that match nothing in it.
    fn guess_end(&self, from: usize, line_end: usize) -> usize {
        let text = self.text[from..line_end].trim_end();
        let mut end = text.len();
        // How many more closing than opening brackets there are.
        let mut surplus = [0i32; 3];
        for b in text.bytes() {
            match b {
                b'(' => surplus[0] -= 1,
                b')' => surplus[0] += 1,
                b'[' => surplus[1] -= 1,
                b']' => surplus[1] += 1,
                b'{' => surplus[2] -= 1,
                b'}' => surplus[2] += 1,
                _ => {}
            }
        }
        loop {
            let rest = text[..end].trim_end();
            let Some(last) = rest.bytes().next_back() else {
                break;
            };
            let mut take = |kind: usize| {
                let extra = surplus[kind] > 0;
                surplus[kind] -= i32::from(extra);
                extra
            };
            let strip = match last {
                b')' => take(0),
                b']' => take(1),
                b'}' => take(2),
                b'{' if rest[..rest.len() - 1].trim_end().ends_with(')') => {
                    surplus[2] += 1;
                    true
                }
                b',' => true,
                _ => false,
            };
            if !strip {
                // White space before what was cut is not part of the text either.
                return from + if end == text.len() { end } else { rest.len() };
            }
            end = rest.len() - 1;
        }
        from + end
    }

    /// At a line break in an interpolation. Strings with `"` can't span lines, so they end here.
    pub(super) fn break_strings(&mut self) {
        if let Some(first) = self.strings.iter().position(|s| s.quote == Quote::Double) {
            self.break_from(first);
        }
    }

    /// At the end of the file in an interpolation.
    pub(super) fn break_all_strings(&mut self) {
        self.break_from(0);
    }

    #[cold]
    fn break_from(&mut self, first: usize) {
        let in_comment = self
            .out
            .diagnostics
            .last()
            .is_some_and(|d| d.code == "syntax.unclosed_comment");
        let end = self.out.tokens.last().map_or(0, |t| t.span.end as usize);
        let mut closing = String::new();
        let innermost = self.strings.last().map_or(0, |s| s.open);
        let resume = self.pos;
        self.pos = end;
        while self.strings.len() > first {
            let quote = self.strings.last().map(|s| s.quote);
            closing.push('}');
            closing.push_str(match quote {
                Some(Quote::Triple) => "\"\"\"",
                Some(Quote::Backtick) => "`",
                _ => "\"",
            });
            self.push(T::StrClose, end, end);
            self.push(T::StrEnd, end, end);
            self.finish_string(true);
        }
        self.pos = resume;
        if self.unclosed_at == Some(end)
            && let Some(last) = self.out.diagnostics.last_mut()
        {
            // The same mistake: one fix closes everything.
            for fix in &mut last.fixes {
                for edit in &mut fix.edits {
                    edit.text.push_str(&closing);
                    fix.title = format!("add `{}`", edit.text);
                }
            }
        } else if !in_comment {
            let open = self.out.tokens[innermost].span;
            self.report(
                Diagnostic::error(
                    "syntax.unclosed_string",
                    open,
                    "this `${` is not closed before the string's line ends",
                )
                .fix(
                    FixStatus::Likely,
                    format!("add `{closing}`"),
                    self.span(end, end),
                    closing.clone(),
                ),
            );
        }
    }

    /// At `\` in a string: checks the escape and moves past it.
    fn escape(&mut self, quote: Quote) {
        match self.at(1) {
            b'n' | b'r' | b't' | b'\\' | b'"' | b'\'' | b'0' | b'$' => self.pos += 2,
            b'u' if self.unicode_escape(self.pos + 2).is_some() => {
                self.pos += 2;
                while self.at(0) != b'}' {
                    self.pos += 1;
                }
                self.pos += 1;
            }
            b'`' if quote == Quote::Backtick => {
                let at = self.pos;
                let edit = Edit {
                    span: self.span(at, at + 1),
                    text: String::new(),
                };
                if let Some(string) = self.strings.last_mut() {
                    string.edits.push(edit);
                }
                self.pos += 2;
            }
            _ => self.bad_escape(quote),
        }
    }

    /// The value of `{…}` at `at`, if it is a valid character number.
    fn unicode_escape(&self, at: usize) -> Option<char> {
        let rest = self.bytes.get(at..)?;
        let end = rest.iter().take(8).position(|b| *b == b'}')?;
        let digits = self.text.get(at + 1..at + end)?;
        if rest[0] != b'{' || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        char::from_u32(u32::from_str_radix(digits, 16).ok()?)
    }

    #[cold]
    fn bad_escape(&mut self, quote: Quote) {
        let start = self.pos;
        let Some(c) = self.text[start + 1..].chars().next() else {
            self.pos += 1;
            return;
        };
        if matches!(c, '\n' | '\r') {
            self.pos += 1;
            if quote != Quote::Double {
                let span = self.span(start, start + 1);
                self.report(
                    Diagnostic::error(
                        "syntax.escape",
                        span,
                        "a line break in a string can't be escaped",
                    )
                    .fix(FixStatus::Likely, "write `\\\\`", span, "\\\\"),
                );
            }
            return;
        }
        if c == '('
            && let Some(end) = self.swift_interpolation(start + 1)
        {
            self.report(
                Diagnostic::error(
                    "syntax.interpolation",
                    self.span(start, end),
                    "values are put into strings with `${…}`, not `\\(…)`",
                )
                .fix_edits(
                    FixStatus::Certain,
                    "write `${…}`",
                    vec![
                        Edit {
                            span: self.span(start, start + 2),
                            text: "${".to_owned(),
                        },
                        Edit {
                            span: self.span(end - 1, end),
                            text: "}".to_owned(),
                        },
                    ],
                ),
            );
            self.pos = end;
            return;
        }
        let hex_run = |at: usize, max: usize| {
            self.bytes[at..]
                .iter()
                .take(max)
                .take_while(|b| b.is_ascii_hexdigit())
                .count()
        };
        let (len, better) = match c {
            'u' if hex_run(start + 2, 4) == 4 => (
                6,
                Some(format!("\\u{{{}}}", &self.text[start + 2..start + 6])),
            ),
            'x' if hex_run(start + 2, 2) == 2 => (
                4,
                Some(format!("\\u{{{}}}", &self.text[start + 2..start + 4])),
            ),
            'e' => (2, Some("\\u{1b}".to_owned())),
            'b' => (2, Some("\\u{8}".to_owned())),
            _ if c.is_alphanumeric() => (1 + c.len_utf8(), Some(format!("\\\\{c}"))),
            _ => (1 + c.len_utf8(), Some(c.to_string())),
        };
        let span = self.span(start, start + len);
        let mut diagnostic = Diagnostic::error(
            "syntax.escape",
            span,
            format!("`{}` is not an escape", &self.text[start..start + len]),
        )
        .note("Escapes are `\\n \\r \\t \\\\ \\\" \\' \\0 \\$ \\u{…}`.");
        if let Some(better) = better {
            diagnostic =
                diagnostic.fix(FixStatus::Likely, format!("write `{better}`"), span, better);
        }
        self.report(diagnostic);
        self.pos += len;
    }

    /// End of a balanced `(…)` starting at `at`, on the same line. Strings in it are skipped.
    fn swift_interpolation(&self, at: usize) -> Option<usize> {
        let mut depth = 0u32;
        let mut quoted = false;
        for (i, b) in self.bytes.iter().enumerate().skip(at).take(1024) {
            match b {
                b'\n' => return None,
                b'"' => quoted = !quoted,
                b'(' if !quoted => depth += 1,
                b')' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// At `{` in string text: remembers `{name}` and `{name.other}`.
    fn brace_in_string(&mut self) {
        let start = self.pos;
        if !self.name_starts(start + 1) {
            return;
        }
        self.pos += 1;
        self.skip_word();
        let name_end = self.pos;
        while self.at(0) == b'.' && self.name_starts(self.pos + 1) {
            self.pos += 1;
            self.skip_word();
        }
        if self.at(0) == b'}' {
            let found = BraceInString {
                span: self.span(start, self.pos + 1),
                name: Symbol::new(&self.text[start + 1..name_end]),
            };
            self.out.braces_in_strings.push(found);
        }
        self.pos = start;
    }

    /// At `'`: a character, or a string from another language.
    pub(super) fn quoted_char(&mut self) {
        let start = self.pos;
        // The common case: one plain character.
        if let Some(c) = self.text[start + 1..].chars().next()
            && !matches!(c, '\'' | '\\' | '\n' | '\r')
            && self.bytes.get(start + 1 + c.len_utf8()) == Some(&b'\'')
        {
            self.pos = start + 2 + c.len_utf8();
            return self.push(T::Char, start, self.pos);
        }
        let mut end = start + 1;
        let closed = loop {
            match self.bytes.get(end) {
                None | Some(b'\n' | b'\r') => break false,
                Some(b'\'') => break true,
                Some(b'\\') if !matches!(self.bytes.get(end + 1), None | Some(b'\n' | b'\r')) => {
                    end += 2;
                }
                Some(_) => end += 1,
            }
        };
        if !closed {
            return self.unclosed_char(start, end);
        }
        let content = &self.text[start + 1..end];
        if content.starts_with('\\') && self.is_one_escape(start + 1, end) {
            self.pos = start + 1;
            self.escape(Quote::Double);
            self.pos = end + 1;
            return self.push(T::Char, start, self.pos);
        }
        self.single_quotes(start, end);
    }

    /// True for an escape of any kind, valid or not, that fills `at..end`.
    fn is_one_escape(&self, at: usize, end: usize) -> bool {
        let Some(c) = self.text[at + 1..end].chars().next() else {
            return false;
        };
        let rest = &self.text[at + 1 + c.len_utf8()..end];
        match c {
            'u' | 'x' => {
                rest.bytes().all(|b| b.is_ascii_hexdigit())
                    || (rest.starts_with('{') && rest.find('}') == Some(rest.len() - 1))
            }
            _ => rest.is_empty(),
        }
    }

    #[cold]
    fn unclosed_char(&mut self, start: usize, line_end: usize) {
        let end = self.guess_end(start + 1, line_end);
        let mut diagnostic = Diagnostic::error(
            "syntax.quotes",
            self.span(start, start + 1),
            "this `'` is not closed on its line",
        );
        if end > start + 1 {
            diagnostic = diagnostic.fix_edits(
                FixStatus::Likely,
                "write a string",
                vec![
                    Edit {
                        span: self.span(start, start + 1),
                        text: "\"".to_owned(),
                    },
                    Edit {
                        span: self.span(end, end),
                        text: "\"".to_owned(),
                    },
                ],
            );
        }
        self.report(diagnostic);
        self.pos = end;
        self.push(T::Str, start, end);
        if let Some(last) = self.out.tokens.last_mut() {
            last.broken = true;
        }
    }

    /// `'text'` between `start` and `end`, the positions of its quotes.
    #[cold]
    fn single_quotes(&mut self, start: usize, end: usize) {
        let content = &self.text[start + 1..end];
        let message = if content.is_empty() {
            "a character can't be empty; an empty string is `\"\"`".to_owned()
        } else if content.chars().count() <= 8 && !content.is_ascii() {
            format!("`'{content}'` is more than one Unicode character; use a string")
        } else {
            "strings are written with `\"`; `'a'` is a single character".to_owned()
        };
        let mut better = String::from("\"");
        let mut chars = content.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    let next = chars.next().unwrap_or('\\');
                    if next != '\'' {
                        better.push('\\');
                    }
                    better.push(next);
                }
                '"' => better.push_str("\\\""),
                '$' if chars
                    .peek()
                    .is_some_and(|n| *n == '{' || *n == '_' || unicode_ident::is_xid_start(*n)) =>
                {
                    better.push_str("\\$");
                }
                _ => better.push(c),
            }
        }
        better.push('"');
        let span = self.span(start, end + 1);
        self.report(Diagnostic::error("syntax.quotes", span, message).fix(
            FixStatus::Certain,
            "use double quotes",
            span,
            better,
        ));
        self.pos = end + 1;
        self.push(T::Str, start, self.pos);
    }

    /// `“text”` from a word processor. False when there is no closing quote on the line.
    #[cold]
    pub(super) fn curly_quotes(&mut self, open: char) -> bool {
        let start = self.pos;
        let from = start + open.len_utf8();
        let line = self.text[from..]
            .char_indices()
            .take(4096)
            .take_while(|(_, c)| *c != '\n');
        let Some((at, close)) = line.clone().find(|(_, c)| matches!(c, '”' | '“')) else {
            return false;
        };
        let end = from + at + close.len_utf8();
        let quote = |a: usize, b: usize| Edit {
            span: self.span(a, b),
            text: "\"".to_owned(),
        };
        let edits = vec![quote(start, from), quote(from + at, end)];
        self.report(
            Diagnostic::error(
                "syntax.quotes",
                self.span(start, end),
                "strings are written with straight quotes",
            )
            .fix_edits(FixStatus::Certain, "use `\"`", edits),
        );
        self.pos = end;
        self.push(T::Error, start, end);
        true
    }
}

/// Appends `raw` with its escapes resolved. Escapes the lexer has rejected are kept as written.
pub(crate) fn unescape(raw: &str, out: &mut String) {
    let mut rest = raw;
    while let Some(at) = rest.find(['\\', '\r']) {
        out.push_str(&rest[..at]);
        let mut chars = rest[at..].chars();
        let first = chars.next();
        if first == Some('\r') {
            // Line breaks are `\n` whatever the file uses.
            if !rest[at + 1..].starts_with('\n') {
                out.push('\n');
            }
            rest = &rest[at + 1..];
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(c @ ('\\' | '"' | '\'' | '$')) => out.push(c),
            Some('u') if chars.as_str().starts_with('{') => {
                let after = chars.as_str();
                let value = after.find('}').and_then(|end| {
                    let c = char::from_u32(u32::from_str_radix(&after[1..end], 16).ok()?)?;
                    Some((c, end))
                });
                match value {
                    Some((c, end)) => {
                        out.push(c);
                        rest = &after[end + 1..];
                        continue;
                    }
                    None => out.push('u'),
                }
            }
            Some(c) => {
                out.push('\\');
                out.push(c);
            }
            None => out.push('\\'),
        }
        rest = chars.as_str();
    }
    out.push_str(rest);
}

/// Removes the first line break and the indentation shared by every line from the text of a `"""` string, whose
/// interpolations lie between the pieces. The line with the closing quotes takes part, blank lines don't.
pub(crate) fn dedent(pieces: &[&str]) -> Vec<String> {
    if !pieces.iter().any(|p| p.contains('\n')) {
        return pieces.iter().map(|p| (*p).to_owned()).collect();
    }
    let mut pieces: Vec<&str> = pieces.to_vec();
    let opening = pieces[0].trim_start_matches([' ', '\t']);
    let starts_line = opening.starts_with('\n') || opening.starts_with("\r\n");
    if starts_line {
        pieces[0] = &opening[opening.find('\n').map_or(0, |i| i + 1)..];
    }
    let indent_of = |rest: &str| {
        let content = rest.trim_start_matches([' ', '\t']);
        let blank = content.starts_with('\n') || content.starts_with("\r\n");
        (rest.len() - content.len(), blank)
    };
    let mut common: Option<&str> = None;
    for (i, piece) in pieces.iter().enumerate() {
        let mut at = if i == 0 && starts_line {
            Some(0)
        } else {
            next_line(piece, 0)
        };
        while let Some(start) = at {
            let rest = &piece[start..];
            let (indent, blank) = indent_of(rest);
            if !blank {
                let here = &rest[..indent];
                common = Some(match common {
                    None => here,
                    Some(c) => {
                        let same = c
                            .bytes()
                            .zip(here.bytes())
                            .take_while(|(a, b)| a == b)
                            .count();
                        &c[..same]
                    }
                });
            }
            at = next_line(piece, start);
        }
    }
    let common = common.map_or(0, str::len);
    let mut out = Vec::with_capacity(pieces.len());
    for (i, piece) in pieces.iter().enumerate() {
        let mut text = String::with_capacity(piece.len());
        let mut start = 0;
        let mut line_start = i == 0 && starts_line;
        loop {
            let end = next_line(piece, start).unwrap_or(piece.len());
            let mut line = &piece[start..end];
            if line_start {
                let (indent, blank) = indent_of(line);
                line = &line[if blank { indent } else { common.min(indent) }..];
            }
            text.push_str(line);
            if end == piece.len() && !piece[start..end].ends_with('\n') {
                break;
            }
            start = end;
            line_start = true;
        }
        out.push(text);
    }
    out
}

/// Start of the line after the one holding `from`.
fn next_line(text: &str, from: usize) -> Option<usize> {
    text[from..].find('\n').map(|i| from + i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> String {
        dedent(&[text]).remove(0)
    }

    #[test]
    fn indentation() {
        assert_eq!(one("abc"), "abc");
        assert_eq!(one("\n    a\n      b\n    "), "a\n  b\n");
        assert_eq!(one("\n    a\n      b"), "a\n  b");
        assert_eq!(one("\n    a\n\n    b\n  "), "  a\n\n  b\n");
        assert_eq!(one("\n    a\n   \n    b\n    "), "a\n\nb\n");
        assert_eq!(one("first\n  second\n  "), "first\nsecond\n");
        assert_eq!(one("\r\n  a\r\n  "), "a\r\n");
        assert_eq!(one("  \n  a"), "a");
        assert_eq!(one("\n"), "");
        assert_eq!(one("\n\ta\n  b"), "\ta\n  b");
        assert_eq!(
            dedent(&["\n  a ", " b\n  ", " c\n  "]),
            ["a ", " b\n", " c\n"]
        );
        assert_eq!(dedent(&["\n    ", "\n      x\n    "]), ["", "\n  x\n"]);
    }

    #[test]
    fn escapes() {
        let get = |raw: &str| {
            let mut out = String::new();
            unescape(raw, &mut out);
            out
        };
        assert_eq!(get(r#"a\n\t\\\"\'\0\$\u{1F600}b"#), "a\n\t\\\"'\0$😀b");
        assert_eq!(get("a\r\nb\rc"), "a\nb\nc");
        assert_eq!(get(r"\q\u{zz}\"), r"\qu{zz}\");
    }
}
