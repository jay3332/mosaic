//! Strings, their interpolations, and characters.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};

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

/// `'rows: for …`, `rows: for …` and `break 'rows`. All of them in a file are one mistake.
#[cold]
pub(crate) fn no_labels(label: Span) -> Diagnostic {
    Diagnostic::error("syntax.unexpected", label, "loops have no labels").note(
        "`break` and `continue` are for the innermost loop. A function leaves all of its loops with `return`.",
    )
}

/// A string whose text or interpolation is being read.
pub(super) struct OpenString {
    quote: Quote,
    /// Index of the outermost string with `"` that is open, which may be this one.
    first_double: Option<usize>,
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
        if self
            .strings
            .last()
            .is_some_and(|s| s.quote == Quote::Double)
            && self.bytes[start] == b'"'
            && self.last_quote_on_line()
        {
            return self.close_early();
        }
        if self.bytes[start] == b'"'
            && self.is_after_raw_prefix()
            && let Some(end) = self.end_after_prefix(start)
        {
            self.pos = end;
            return self.push(T::Str, start, self.pos);
        }
        let (quote, len) = if self.bytes[start] == b'`' {
            if self.newline && self.bytes[start..].starts_with(b"```") {
                return self.markdown_fence();
            }
            (Quote::Backtick, 1)
        } else if self.bytes[start..].starts_with(b"\"\"\"") {
            (Quote::Triple, 3)
        } else {
            let rest = &self.bytes[start + 1..];
            let plain = rest.iter().position(|b| SPECIAL[*b as usize]);
            let i = start + 1 + plain.unwrap_or(rest.len());
            if self.bytes.get(i) == Some(&b'"') {
                self.pos = i + 1;
                return self.push(T::Str, start, i + 1);
            }
            (Quote::Double, 1)
        };
        let outer = self.strings.last().and_then(|s| s.first_double);
        let this = (quote == Quote::Double).then_some(self.strings.len());
        self.strings.push(OpenString {
            quote,
            first_double: outer.or(this),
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
        let in_line = self.is_in_line();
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
                // Also in a `"""…"""` between the braces of a `"…"`.
                b'\n' | b'\r' if in_line => {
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
                b'$' if self.at(1) == b'_' && !self.name_continues(self.pos + 2) => {
                    self.lone_underscore(quote);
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
                    self.skip_name();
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

    /// `$_`, which names nothing.
    #[cold]
    fn lone_underscore(&mut self, quote: Quote) {
        if quote == Quote::Backtick {
            self.edit_backtick(self.pos, "\\");
        } else {
            let span = self.span(self.pos, self.pos + 2);
            self.report(
                Diagnostic::error("syntax.interpolation", span, "`_` alone is not a name").fix(
                    FixStatus::Likely,
                    "write a plain `$`",
                    span.at_start(),
                    "\\",
                ),
            );
        }
        self.pos += 2;
    }

    fn name_continues(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(b) if b.is_ascii() => b.is_ascii_alphanumeric() || *b == b'_',
            Some(_) => self.text[at..]
                .chars()
                .next()
                .is_some_and(unicode_ident::is_xid_continue),
            None => false,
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

    /// At `"`: true when no other one follows on the line.
    fn last_quote_on_line(&self) -> bool {
        !self.bytes[self.pos + 1..]
            .iter()
            .take_while(|b| **b != b'\n')
            .any(|b| *b == b'"')
    }

    /// At the `"` of `"a ${name"`, which ends the string around the interpolation.
    #[cold]
    fn close_early(&mut self) {
        let Some(string) = self.strings.last() else {
            return;
        };
        let open = self.out.tokens[string.open].span;
        let end = self
            .out
            .tokens
            .last()
            .map_or(self.pos, |t| t.span.end as usize);
        self.report(
            Diagnostic::error(
                "syntax.unclosed_string",
                open,
                "this `${` is not closed before the string ends",
            )
            .fix(FixStatus::Likely, "add `}`", self.span(end, end), "}"),
        );
        if let Some(last) = self.out.tokens.last_mut() {
            last.broken = true;
        }
        self.push(T::StrClose, end, end);
        self.emit(T::StrEnd, 1);
        self.finish_string(false);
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
            // `"""` takes away the indentation that the lines have in common, and the other quotes keep it.
            let (quote, status) = if self.bytes[start..end].contains(&b'\n') {
                ("\"\"\"", FixStatus::Likely)
            } else {
                ("\"", FixStatus::Certain)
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
            diagnostic = diagnostic.fix_edits(status, "use double quotes", edits);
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
        let in_line = quote != Quote::Double && self.is_in_line();
        let message = if quote == Quote::Double || in_line {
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
        } else if in_line {
            diagnostic = diagnostic.note("The `\"…\"` around it ends with its line.");
        }
        self.report(diagnostic);
        self.unclosed_at = Some(end);
        self.finish_string(true);
    }

    /// Where a string without a closing quote most likely ends: before closing brackets that match nothing in it.
    pub(super) fn guess_end(&self, from: usize, line_end: usize) -> usize {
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
        if let Some(first) = self.strings.last().and_then(|s| s.first_double) {
            self.break_from(first);
        }
    }

    /// Whether a string that must stay on its line is open.
    pub(super) fn is_in_line(&self) -> bool {
        (self.strings.last()).is_some_and(|s| s.first_double.is_some())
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
        if c == 'u' && self.bytes.get(start + 2) == Some(&b'{') && self.bad_number(start) {
            return;
        }
        let hex_run = |at: usize, max: usize| {
            self.bytes[at..]
                .iter()
                .take(max)
                .take_while(|b| b.is_ascii_hexdigit())
                .count()
        };
        // The first or second half of a character that takes two in UTF-16.
        let half = |at: usize| {
            let is_escape = self.bytes[at..].starts_with(b"\\u") && hex_run(at + 2, 4) == 4;
            let value = is_escape.then(|| u32::from_str_radix(&self.text[at + 2..at + 6], 16).ok());
            value.flatten().filter(|v| (0xd800..0xe000).contains(v))
        };
        let (len, better) = match (c, half(start)) {
            (_, Some(first)) => {
                let whole = half(start + 6).and_then(|second| {
                    let high = first.checked_sub(0xd800).filter(|v| *v < 0x400)?;
                    let low = second.checked_sub(0xdc00)?;
                    char::from_u32(0x1_0000 + (high << 10) + low)
                });
                let better = whole.map(|c| format!("\\u{{{:X}}}", u32::from(c)));
                (if whole.is_some() { 12 } else { 6 }, better)
            }
            ('u', _) if hex_run(start + 2, 4) == 4 => (
                6,
                Some(format!("\\u{{{}}}", &self.text[start + 2..start + 6])),
            ),
            ('x', _) if hex_run(start + 2, 2) == 2 => (
                4,
                Some(format!("\\u{{{}}}", &self.text[start + 2..start + 4])),
            ),
            ('e', _) => (2, Some("\\u{1b}".to_owned())),
            ('b', _) => (2, Some("\\u{8}".to_owned())),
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

    /// `\u{…}` at `start` with something that is no number of a character: says what is wrong with it. False if there
    /// is no `}`.
    fn bad_number(&mut self, start: usize) -> bool {
        let rest = &self.text[start + 3..];
        let end = rest
            .bytes()
            .take(40)
            .position(|b| !b.is_ascii_graphic() || matches!(b, b'}' | b'"'));
        let Some(end) = end.filter(|end| rest.as_bytes()[*end] == b'}') else {
            return false;
        };
        let digits = &rest[..end];
        let message = if digits.is_empty() {
            "the number of a character belongs between the braces".to_owned()
        } else if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            format!("`{digits}` is not a number in hexadecimal digits")
        } else if matches!(u32::from_str_radix(digits, 16), Ok(0xd800..0xe000)) {
            format!("U+{digits} is only half of a character, and stands for none")
        } else if digits.trim_start_matches('0').len() > 5 {
            "the last character is `\\u{10FFFF}`".to_owned()
        } else {
            "the number of a character has at most 6 digits".to_owned()
        };
        self.pos = start + 3 + end + 1;
        let span = self.span(start, self.pos);
        self.report(Diagnostic::error("syntax.escape", span, message));
        true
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
        // Who writes `\${name}` means it as it is.
        if !self.name_starts(start + 1) || self.text[..start].ends_with("\\$") {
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
        if self.at(1) == b'\'' && self.at(2) == b'\'' && self.single_triple() {
            return;
        }
        // The common case: one plain character.
        if let Some(c) = self.text[start + 1..].chars().next()
            && !matches!(c, '\'' | '\\' | '\n' | '\r')
            && self.bytes.get(start + 1 + c.len_utf8()) == Some(&b'\'')
        {
            self.pos = start + 2 + c.len_utf8();
            return self.push(T::Char, start, self.pos);
        }
        if self.loop_label(start) || self.lifetime(start) {
            return;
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

    /// `read<'a, 'b, T>`, `Item<'a>` and `&'a T`, from Rust. Leaves out what is only about lifetimes.
    #[cold]
    fn lifetime(&mut self, start: usize) -> bool {
        let text = self.text;
        let name = |at: usize| {
            let rest = &text[at..];
            let is_part = |c: char| c == '_' || unicode_ident::is_xid_continue(c);
            let len = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            (len > 0).then_some(at + len)
        };
        let past_spaces = |at: usize| {
            let rest = &text[at..];
            at + rest.len() - rest.trim_start_matches(' ').len()
        };
        let Some(mut end) = name(start + 1) else {
            return false;
        };
        let (from, to) = match text[..start].chars().next_back() {
            Some('&') => {
                let next = past_spaces(end);
                let goes_on = text[next..].starts_with(|c: char| {
                    matches!(c, '[' | '(') || unicode_ident::is_xid_start(c)
                });
                if next == end || !goes_on {
                    return false;
                }
                (start, next)
            }
            // Without a space in front of the `<`, it isn't a comparison.
            Some('<') if !text[..start - 1].ends_with([' ', '<']) => loop {
                let next = past_spaces(end);
                if text[next..].starts_with('>') {
                    break (start, next);
                }
                if !text[next..].starts_with(',') {
                    return false;
                }
                let after = past_spaces(next + 1);
                match text[after..].starts_with('\'').then(|| name(after + 1)) {
                    Some(Some(further)) => end = further,
                    Some(None) => return false,
                    None => break (start, after),
                }
            },
            _ => return false,
        };
        // `<'a>` goes with its brackets.
        let is_all = text[..from].ends_with('<') && text[to..].starts_with('>');
        let last_is_open = self.out.tokens.last().is_some_and(|t| t.kind == T::Lt);
        let (from, to) = match is_all && last_is_open {
            true => {
                self.out.tokens.pop();
                (from - 1, to + 1)
            }
            false => (from, to),
        };
        let span = self.span(from, to);
        let shown = text[from..to].trim_end();
        self.report(
            Diagnostic::error("syntax.unexpected", span, "there are no lifetimes")
                .note("a value is there for as long as something uses it, and what is lent ends with the call")
                .fix(FixStatus::Certain, format!("remove `{shown}`"), span, ""),
        );
        self.pos = to;
        true
    }

    /// `'rows: for …` and `break 'rows`, from Rust.
    fn loop_label(&mut self, start: usize) -> bool {
        let word = |text: &str| {
            let end = |c: char| c != '_' && !unicode_ident::is_xid_continue(c);
            text.find(end).unwrap_or(text.len())
        };
        let mut end = start + 1 + word(&self.text[start + 1..]);
        let label = self.span(start, end);
        let last = self.out.tokens.last().map(|t| t.kind);
        if self.newline || !matches!(last, Some(T::Break | T::Continue)) {
            let after = self.text[end..].trim_start_matches([' ', '\t']);
            let Some(after) = after.strip_prefix(':').map(str::trim_start) else {
                return false;
            };
            if !matches!(&after[..word(after)], "for" | "while" | "loop") {
                return false;
            }
            end = self.text.len() - after.len();
        } else if end == start + 1 {
            return false;
        }
        if !std::mem::replace(&mut self.labels, true) {
            self.report(no_labels(label));
        }
        self.push(T::Error, start, end);
        self.pos = end;
        true
    }

    /// `'''text'''`, from Python. False if nothing closes it.
    #[cold]
    fn single_triple(&mut self) -> bool {
        let (start, from) = (self.pos, self.pos + 3);
        let end = match self.no_single_triple {
            true => None,
            false => self.text[from..].find("'''"),
        };
        let Some(end) = end else {
            self.no_single_triple = true;
            return false;
        };
        let end = from + end;
        let mut diagnostic = Diagnostic::error(
            "syntax.quotes",
            self.span(start, end + 3),
            "strings of several lines are written with `\"\"\"`",
        );
        let content = &self.text[from..end];
        if !content.contains("\"\"\"") && !content.ends_with('"') {
            let quotes = |at: usize| Edit {
                span: self.span(at, at + 3),
                text: "\"\"\"".to_owned(),
            };
            // `$` and the indentation of the lines can mean something there.
            let status = match content.contains(['$', '\n']) {
                true => FixStatus::Likely,
                false => FixStatus::Certain,
            };
            let edits = vec![quotes(start), quotes(end)];
            diagnostic = diagnostic.fix_edits(status, "write `\"\"\"`", edits);
        }
        self.report(diagnostic);
        self.pos = end + 3;
        self.push(T::Str, start, self.pos);
        true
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
        // Two lifetimes from Rust, as in `<'a>(x: &'a T)`, look like one string.
        let before = start.checked_sub(1).map(|at| self.bytes[at]);
        let status = match before {
            Some(b'<' | b'&') => FixStatus::Likely,
            _ => FixStatus::Certain,
        };
        self.report(Diagnostic::error("syntax.quotes", span, message).fix(
            status,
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
        // A `"` between them would end the string.
        let status = match self.text[from..from + at].contains('"') {
            true => FixStatus::Likely,
            false => FixStatus::Certain,
        };
        self.report(
            Diagnostic::error(
                "syntax.quotes",
                self.span(start, end),
                "strings are written with straight quotes",
            )
            .fix_edits(status, "use `\"`", edits),
        );
        self.pos = end;
        self.push(T::Str, start, end);
        true
    }
}
