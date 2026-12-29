//! Text → tokens.
//!
//! The lexer never fails. Unreadable text becomes [`TokenKind::Error`] tokens, unclosed literals are closed where
//! they most likely should have been, and a diagnostic explains each.

mod hidden;
mod numbers;
mod raw;
mod strings;
mod text;

use mosaic_base::{Diagnostic, Edit, FileId, FixStatus, Span, Symbol};

use crate::parser::recover::MAX_DIAGNOSTICS;
use crate::token::{Comment, CommentKind, Token, TokenKind as T};

pub(crate) use numbers::unit;
pub use numbers::{color_value, number_value, whole_bytes};
pub(crate) use raw::Marks;
pub(crate) use strings::no_labels;
pub(crate) use text::{dedent, line_breaks, unescape};

/// What [`lex`] gives.
#[derive(Clone, Debug, Default)]
pub struct Lexed {
    /// Every token, ending with [`T::Eof`].
    pub tokens: Vec<Token>,
    /// Every comment.
    pub comments: Vec<Comment>,
    /// Problems, in order of position.
    pub diagnostics: Vec<Diagnostic>,
    /// `{name}` in strings, which may be meant as interpolation. The parser decides, knowing which names exist.
    pub braces_in_strings: Vec<BraceInString>,
    /// Names with characters that aren't ASCII, in order, also those in strings, without their `$`.
    pub names_beyond_ascii: Vec<Span>,
}

/// `{name}` or `{name.other}` in a string.
#[derive(Clone, Copy, Debug)]
pub struct BraceInString {
    /// The braces and what is in them.
    pub span: Span,
    /// The first name.
    pub name: Symbol,
}

/// Splits a file into tokens and comments.
pub fn lex(file: FileId, text: &str) -> Lexed {
    if u32::try_from(text.len()).is_err() {
        let here = Span::new(file, 0, 0);
        return Lexed {
            tokens: vec![Token {
                kind: T::Eof,
                newline_before: true,
                broken: false,
                span: here,
            }],
            diagnostics: vec![Diagnostic::error(
                "syntax.file_size",
                here,
                "files larger than 4 GB are not supported",
            )],
            ..Lexed::default()
        };
    }
    let lexer = Lexer {
        file,
        text,
        bytes: text.as_bytes(),
        pos: 0,
        newline: true,
        out: Lexed {
            tokens: Vec::with_capacity(text.len() / 4 + 8),
            ..Lexed::default()
        },
        strings: Vec::new(),
        unclosed_at: None,
        no_raw_end_before: 0,
        raw_ends: Default::default(),
        no_single_triple: false,
        labels: false,
        lone_returns: None,
    };
    lexer.run()
}

struct Lexer<'a> {
    file: FileId,
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    /// A line break was seen since the last token or comment.
    newline: bool,
    out: Lexed,
    /// Strings with an open interpolation, outermost first.
    strings: Vec<strings::OpenString>,
    /// Where the last string without a closing quote ends.
    unclosed_at: Option<usize>,
    /// Up to here no `r"\"` from another language ends. See [`Lexer::end_after_prefix`].
    no_raw_end_before: usize,
    /// Where `#"` may end: on one line, `#"""` on one line, and `#"""` in the whole file.
    raw_ends: [raw::Ends; 3],
    /// No `'''` is left that could close another one.
    no_single_triple: bool,
    /// A loop with a label was reported.
    labels: bool,
    /// The diagnostic about carriage returns that end lines on their own.
    lone_returns: Option<usize>,
}

/// The text of a file, or what is wrong with its encoding.
pub fn decode(file: FileId, bytes: &[u8]) -> Result<&str, Box<Diagnostic>> {
    // Windows writes files like this, for example when the output of a command goes into one.
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        let start = Span::new(file, 0, 0);
        let message = "this file is saved as UTF-16, and has to be UTF-8";
        let mistake = Diagnostic::error("syntax.encoding", start, message)
            .note("Save it again with the encoding UTF-8.");
        return Err(Box::new(mistake));
    }
    std::str::from_utf8(bytes).map_err(|error| {
        let at = u32::try_from(error.valid_up_to()).unwrap_or(u32::MAX);
        Box::new(Diagnostic::error(
            "syntax.encoding",
            Span::new(file, at, at),
            format!("this is not UTF-8 text: byte {at} can't be read"),
        ))
    })
}

/// `...numbers: int[]`, `numbers: int...` and `numbers ...int`, where a parameter stands for any number of values.
#[cold]
pub(crate) fn any_number(dots: Span) -> Diagnostic {
    let message = "a parameter takes one value, and any number of them as a list";
    Diagnostic::error("syntax.parameter", dots, message)
        .note("The call writes the list: `f([1, 2])`.")
}

/// ASCII bytes that continue a word.
static WORD: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 128 {
        let b = i as u8;
        table[i] = b.is_ascii_alphanumeric() || b == b'_';
        i += 1;
    }
    table
};

impl Lexer<'_> {
    fn run(mut self) -> Lexed {
        if self.text.starts_with('\u{feff}') {
            self.pos = 3;
        }
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b' ' | b'\t' => self.pos += 1,
                b'\r' if self.at(1) != b'\n' => self.lone_return(),
                b'\n' | b'\r' => {
                    if !self.strings.is_empty() {
                        self.break_strings();
                    }
                    self.newline = true;
                    self.pos += 1;
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(),
                b'0'..=b'9' => self.number(),
                b'"' | b'`' => self.string(),
                b'\'' => self.quoted_char(),
                b'#' => self.hash(),
                b'/' if self.at(1) == b'/' => self.line_comment(),
                b'/' if self.at(1) == b'*' => self.block_comment(),
                b'}' if self.strings.last().is_some_and(|s| s.braces == 0) => {
                    self.emit(T::StrClose, 1);
                    self.string_body();
                }
                0x80.. => self.unicode(),
                _ => self.symbol(b),
            }
        }
        if !self.strings.is_empty() {
            self.break_all_strings();
        }
        self.newline |= self.out.tokens.is_empty();
        let end = self.bytes.len();
        self.push(T::Eof, end, end);
        self.find_hidden();
        self.out
    }

    /// A carriage return without a line feed, which ended lines on old Macs.
    #[cold]
    fn lone_return(&mut self) {
        let span = self.span(self.pos, self.pos + 1);
        let edit = Edit {
            span,
            text: "\n".to_owned(),
        };
        match self.lone_returns {
            Some(index) => self.out.diagnostics[index].fixes[0].edits.push(edit),
            None => {
                self.report(
                    Diagnostic::error(
                        "syntax.character",
                        span,
                        "lines end with a line feed, not with a carriage return alone",
                    )
                    .fix_edits(
                        FixStatus::Certain,
                        "write line feeds",
                        vec![edit],
                    ),
                );
                self.lone_returns = Some(self.out.diagnostics.len() - 1);
            }
        }
        if !self.strings.is_empty() {
            self.break_strings();
        }
        self.newline = true;
        self.pos += 1;
    }

    /// The byte `n` after the current one, or 0.
    fn at(&self, n: usize) -> u8 {
        self.bytes.get(self.pos + n).copied().unwrap_or(0)
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.file, start as u32, end as u32)
    }

    fn push(&mut self, kind: T, start: usize, end: usize) {
        self.out.tokens.push(Token {
            kind,
            newline_before: self.newline,
            broken: false,
            span: self.span(start, end),
        });
        self.newline = false;
    }

    /// Adds a token of `len` bytes at the current position and moves past it.
    fn emit(&mut self, kind: T, len: usize) {
        let start = self.pos;
        self.pos += len;
        self.push(kind, start, self.pos);
    }

    /// Adds a diagnostic. Beyond the limit it takes the place of the last one, as in the parser.
    fn report(&mut self, diagnostic: Diagnostic) {
        if self.out.diagnostics.len() > MAX_DIAGNOSTICS {
            self.out.diagnostics.truncate(MAX_DIAGNOSTICS);
            self.lone_returns.take_if(|index| *index == MAX_DIAGNOSTICS);
        }
        self.out.diagnostics.push(diagnostic);
    }

    fn word(&mut self) {
        let start = self.pos;
        self.skip_name();
        let kind = if self.pos - start == 1 && self.bytes[start] == b'_' {
            T::Underscore
        } else {
            T::of_word(&self.text[start..self.pos])
        };
        self.push(kind, start, self.pos);
    }

    /// Moves past a name, and remembers it if it has other letters than those of ASCII.
    fn skip_name(&mut self) {
        let start = self.pos;
        if self.skip_word() {
            let span = self.span(start, self.pos);
            let names = &mut self.out.names_beyond_ascii;
            // After a quote that is missing, a part of the text is read again.
            while names.pop_if(|n| n.start >= span.start).is_some() {}
            names.push(span);
        }
    }

    /// Moves past letters, digits and underscores. True if some of them aren't ASCII.
    fn skip_word(&mut self) -> bool {
        let mut beyond_ascii = false;
        loop {
            let rest = &self.bytes[self.pos..];
            self.pos += rest
                .iter()
                .position(|b| !WORD[*b as usize])
                .unwrap_or(rest.len());
            if self.at(0) < 0x80 {
                return beyond_ascii;
            }
            match self.text[self.pos..].chars().next() {
                Some(c) if unicode_ident::is_xid_continue(c) => self.pos += c.len_utf8(),
                _ => return beyond_ascii,
            }
            beyond_ascii = true;
        }
    }

    fn symbol(&mut self, b: u8) {
        let next = self.at(1);
        let (kind, len) = match (b, next) {
            (b'(', _) => (T::LParen, 1),
            (b')', _) => (T::RParen, 1),
            (b'{', _) => {
                if let Some(string) = self.strings.last_mut() {
                    string.braces += 1;
                }
                (T::LBrace, 1)
            }
            (b'}', _) => {
                if let Some(string) = self.strings.last_mut() {
                    string.braces -= 1;
                }
                (T::RBrace, 1)
            }
            (b'[', _) => (T::LBracket, 1),
            (b']', _) => (T::RBracket, 1),
            (b',', _) => (T::Comma, 1),
            (b';', _) => (T::Semi, 1),
            (b':', _) => (T::Colon, 1),
            (b'.', b'.') => match self.at(2) {
                b'<' => (T::DotDotLt, 3),
                c @ (b'=' | b'.') => return self.odd_range(c),
                _ => (T::DotDot, 2),
            },
            (b'.', _) => (T::Dot, 1),
            (b'?', b'.') => (T::QuestionDot, 2),
            (b'?', b'?') => (T::QuestionQuestion, 2),
            (b'?', _) => (T::Question, 1),
            (b'=', b'>') => (T::FatArrow, 2),
            (b'=', b'=') if self.at(2) == b'=' => return self.triple_equals(T::EqEq, "=="),
            (b'=', b'=') => (T::EqEq, 2),
            (b'=', _) => (T::Eq, 1),
            (b'!', b'=') if self.at(2) == b'=' => return self.triple_equals(T::NotEq, "!="),
            (b'!', b'=') => (T::NotEq, 2),
            (b'!', _) => (T::Not, 1),
            (b'<', b'=') => (T::Le, 2),
            (b'<', b'<') if self.at(2) == b'=' => (T::ShlEq, 3),
            (b'<', b'<') => (T::Shl, 2),
            (b'<', _) => (T::Lt, 1),
            // `>>` is two tokens because it also closes type arguments; the parser joins them.
            (b'>', b'=') => (T::Ge, 2),
            (b'>', _) => (T::Gt, 1),
            (b'+', b'=') => (T::PlusEq, 2),
            (b'+', _) => (T::Plus, 1),
            (b'-', b'=') => (T::MinusEq, 2),
            (b'-', b'>') => (T::Arrow, 2),
            (b'-', _) => (T::Minus, 1),
            (b'*', b'=') => (T::StarEq, 2),
            (b'*', _) => (T::Star, 1),
            (b'/', b'=') => (T::SlashEq, 2),
            (b'/', _) => (T::Slash, 1),
            (b'%', b'=') => (T::PercentEq, 2),
            (b'%', _) => (T::Percent, 1),
            (b'&', b'&') => (T::AmpAmp, 2),
            (b'&', b'=') => (T::AmpEq, 2),
            (b'&', _) => (T::Amp, 1),
            (b'|', b'|') => (T::PipePipe, 2),
            (b'|', b'=') => (T::PipeEq, 2),
            (b'|', _) => (T::Pipe, 1),
            (b'^', b'=') => (T::CaretEq, 2),
            (b'^', _) => (T::Caret, 1),
            (b'@', _) => (T::AtSign, 1),
            (b'$', _) => (T::Dollar, 1),
            _ => return self.unknown(b as char),
        };
        self.emit(kind, len);
    }

    #[cold]
    fn odd_range(&mut self, third: u8) {
        let span = self.span(self.pos, self.pos + 3);
        let after_open = self
            .out
            .tokens
            .last()
            .is_some_and(|t| matches!(t.kind, T::LParen | T::LBracket | T::LBrace | T::Comma));
        let name = &self.text[self.pos + 3..];
        let after = name.trim_start_matches(|c: char| c == '_' || c.is_alphanumeric());
        if third == b'.' && after_open && after.len() < name.len() && after.starts_with(':') {
            // `...numbers: int[]`, from TypeScript
            self.report(any_number(span).fix(FixStatus::Likely, "remove `...`", span, ""));
            return self.emit(T::Error, 3);
        }
        if third == b'.' && after_open {
            self.report(
                Diagnostic::error("syntax.spread", span, "there is no spread operator")
                    .note("Join lists with `a.concat(b)`; change parts of a struct with `a.with(name: value)`."),
            );
            return self.emit(T::Error, 3);
        }
        let found = if third == b'=' { "..=" } else { "..." };
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                format!("ranges that include their end are written `..`, not `{found}`"),
            )
            .fix(FixStatus::Certain, "write `..`", span, ".."),
        );
        self.emit(T::DotDot, 3);
    }

    #[cold]
    fn triple_equals(&mut self, kind: T, right: &str) {
        let span = self.span(self.pos, self.pos + 3);
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                format!("`{right}=` is not an operator; `{right}` compares values"),
            )
            .fix(FixStatus::Certain, format!("write `{right}`"), span, right),
        );
        self.emit(kind, 3);
    }

    fn line_comment(&mut self) {
        let start = self.pos;
        self.pos = memchr_newline(self.bytes, start);
        let text = &self.bytes[start..self.pos];
        let kind = match text {
            [_, _, b'/', b'/', ..] => CommentKind::Line,
            [_, _, b'/', ..] => CommentKind::Doc,
            [_, _, b'!', ..] => CommentKind::ModuleDoc,
            _ => CommentKind::Line,
        };
        // The last one can belong to the line break.
        let first = text.iter().position(|b| *b == b'\r');
        let returns = first.is_some_and(|i| i + 1 < text.len() || self.pos == self.bytes.len());
        self.comment(kind, start);
        if returns {
            self.lines_in_comment(self.out.comments.len() - 1);
        }
    }

    fn comment(&mut self, kind: CommentKind, start: usize) {
        let mut end = self.pos;
        while end > start && matches!(self.bytes[end - 1], b' ' | b'\t' | b'\r') {
            end -= 1;
        }
        self.out.comments.push(Comment {
            kind,
            newline_before: self.newline,
            span: self.span(start, end),
        });
    }

    fn block_comment(&mut self) {
        let start = self.pos;
        self.pos += 2;
        let mut depth = 1u32;
        while depth > 0 {
            match (self.at(0), self.at(1)) {
                (b'*', b'/') => {
                    depth -= 1;
                    self.pos += 2;
                }
                (b'/', b'*') => {
                    depth += 1;
                    self.pos += 2;
                }
                _ if self.pos >= self.bytes.len() => {
                    self.pos = self.bytes.len();
                    self.report(
                        Diagnostic::error(
                            "syntax.unclosed_comment",
                            self.span(start, start + 2),
                            "this comment is never closed",
                        )
                        .note("`/*` inside a comment needs its own `*/`.")
                        .fix(
                            FixStatus::Likely,
                            "add `*/` at the end",
                            self.span(self.pos, self.pos),
                            " */",
                        ),
                    );
                    self.comment(CommentKind::Block, start);
                    return;
                }
                _ => self.pos += 1,
            }
        }
        self.comment(CommentKind::Block, start);
        if self.bytes[start..self.pos].contains(&b'\n') {
            if !self.strings.is_empty() {
                self.break_strings();
            }
            self.newline = true;
        }
    }

    fn hash(&mut self) {
        if self.raw_string() {
            return;
        }
        let start = self.pos;
        self.pos += 1;
        self.skip_word();
        let digits = &self.text[start + 1..self.pos];
        if digits.is_empty() {
            return self.python_comment(start);
        }
        let hex = digits.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex || !matches!(digits.len(), 6 | 8) {
            let span = self.span(start, self.pos);
            let mut diagnostic = Diagnostic::error(
                "syntax.color",
                span,
                format!("`#{digits}` is not a color; colors are `#rrggbb` or `#rrggbbaa`"),
            );
            if hex && matches!(digits.len(), 3 | 4) {
                let long: String = digits.chars().flat_map(|c| [c, c]).collect();
                diagnostic = diagnostic.fix(
                    FixStatus::Certain,
                    format!("write `#{long}`"),
                    span,
                    format!("#{long}"),
                );
            }
            self.report(diagnostic);
        }
        self.push(T::Color, start, self.pos);
    }

    /// `# text`, a comment in other languages. Anything else after `#` is unreadable.
    #[cold]
    fn python_comment(&mut self, start: usize) {
        if self.at(0) == b'[' || (self.at(0) == b'!' && self.at(1) == b'[') {
            return self.rust_attribute(start);
        }
        let first_on_line = self.newline;
        if self.unopened_raw(start) {
            return;
        }
        if first_on_line || matches!(self.at(0), b' ' | b'\t' | b'#') {
            let span = self.span(start, start + 1);
            self.pos = memchr_newline(self.bytes, start);
            self.report(
                Diagnostic::error("syntax.comment", span, "comments start with `//`, not `#`").fix(
                    FixStatus::Certain,
                    "write `//`",
                    span,
                    "//",
                ),
            );
            self.comment(CommentKind::Line, start);
        } else {
            let span = self.span(start, start + 1);
            self.report(Diagnostic::error(
                "syntax.character",
                span,
                "`#` starts a color such as `#2bc0de`, but no digits follow",
            ));
            self.push(T::Error, start, start + 1);
        }
    }

    /// `#[derive(Debug)]`
    #[cold]
    fn rust_attribute(&mut self, start: usize) {
        // Many can be on a long line, so none looks further than this for its end.
        let limit = self.bytes.len().min(start + 256);
        let mut end = if limit == self.bytes.len() {
            limit
        } else {
            start + 2
        };
        let mut depth = 0u32;
        for (i, b) in self.bytes[start..limit].iter().enumerate() {
            match b {
                b'\n' => {
                    end = start + i;
                    break;
                }
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        let span = self.span(start, end);
        self.report(
            Diagnostic::error(
                "syntax.attribute",
                span,
                format!(
                    "there are no attributes such as `{}`",
                    &self.text[start..end]
                ),
            )
            .fix(FixStatus::Likely, "remove it", span, ""),
        );
        self.pos = end;
        self.push(T::Error, start, end);
    }

    fn unicode(&mut self) {
        let Some(c) = self.text[self.pos..].chars().next() else {
            return;
        };
        if unicode_ident::is_xid_start(c) {
            let start = self.pos;
            self.skip_name();
            self.push(T::Ident, start, self.pos);
        } else {
            self.unknown(c);
        }
    }

    /// Characters outside the grammar. A run of the same one is one mistake.
    #[cold]
    fn unknown(&mut self, c: char) {
        let start = self.pos;
        if matches!(c, '“' | '”' | '„') && self.curly_quotes(c) {
            return;
        }
        while self.text[self.pos..].starts_with(c) {
            self.pos += c.len_utf8();
        }
        let span = self.span(start, self.pos);
        let invisible = hidden::is_invisible(c);
        let after = self.at(0);
        let elision = c == '…'
            && !(after.is_ascii_alphanumeric() || matches!(after, b'(' | b'_' | b'<' | b'.'));
        let message = if elision {
            "`…` stands for code that is left out, and that code is needed here".to_owned()
        } else if invisible {
            format!(
                "invisible character U+{:04X} is not allowed here",
                u32::from(c)
            )
        } else {
            format!("`{c}` has no meaning here")
        };
        // `~n`, from C
        let flips = c == '~'
            && self.pos == start + 1
            && self.text[self.pos..]
                .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '('));
        let mut diagnostic = if flips {
            let message = "there is no `~`; `!` flips the bits of a whole number";
            Diagnostic::error("syntax.operator", span, message)
        } else {
            Diagnostic::error("syntax.character", span, message)
        };
        let better = match c {
            '‘' | '’' => Some("'"),
            '→' => Some("->"),
            '⇒' => Some("=>"),
            '≠' => Some("!="),
            '≤' => Some("<="),
            '≥' => Some(">="),
            '–' | '—' | '−' => Some("-"),
            '×' | '·' => Some("*"),
            '÷' => Some("/"),
            '…' if !elision => Some(".."),
            '，' => Some(","),
            '；' => Some(";"),
            '：' => Some(":"),
            '（' => Some("("),
            '）' => Some(")"),
            _ if hidden::is_ignorable(c) => Some(""),
            _ if invisible => Some(" "),
            _ => None,
        };
        if let Some(better) = better {
            let title = match better {
                "" => "remove it".to_owned(),
                " " => "replace it with a space".to_owned(),
                _ => format!("write `{better}`"),
            };
            diagnostic = diagnostic.fix(FixStatus::Certain, title, span, better);
        } else if elision {
            // Only the author knows what was left out.
        } else if flips {
            diagnostic = diagnostic.fix(FixStatus::Certain, "write `!`", span, "!");
        } else if c == '~' {
            diagnostic = diagnostic.note("`!x` flips every bit of a whole number `x`.");
        } else if c == '\\'
            && let Some((of, member)) = key_path(&self.text[self.pos..])
        {
            let read = &self.text[self.pos + of..self.pos + member];
            let text = format!("x => x{read}");
            let whole = self.span(start, self.pos + member);
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("write `{text}`"), whole, text);
        } else if c == '\\' {
            // Only up to what follows: a long line can have many of them.
            let rest = self.text[self.pos..].trim_start_matches([' ', '\t']);
            let is_last = rest.is_empty() || rest.starts_with(['\r', '\n']);
            diagnostic = diagnostic.note(if is_last || rest.starts_with("//") {
                "A statement continues on the next line when that line starts with an operator."
            } else {
                "A function without a name is written `x => x.count`."
            });
        } else {
            diagnostic = diagnostic.fix(FixStatus::Likely, "remove it", span, "");
        }
        self.report(diagnostic);
        if invisible {
            self.newline |= matches!(c, '\u{2028}' | '\u{2029}');
        }
        self.push(if flips { T::Not } else { T::Error }, start, self.pos);
    }
}

/// Position of the next line break at or after `from`, or the end.
fn memchr_newline(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|b| *b == b'\n')
        .map_or(bytes.len(), |i| from + i)
}

/// `P.count` after the `\` of a key path from Swift: where `.count` starts and ends.
fn key_path(text: &str) -> Option<(usize, usize)> {
    let name_end = |from: usize| {
        let rest = &text[from..];
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
        from + end.unwrap_or(rest.len())
    };
    let of = match text.starts_with(char::is_uppercase) {
        true => name_end(0),
        false => 0,
    };
    let mut end = of;
    while text[end..].starts_with('.')
        && text[end + 1..].starts_with(|c: char| c.is_lowercase() || c == '_')
    {
        end = name_end(end + 1);
    }
    (end > of).then_some((of, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_utf_8_says_what_it_is() {
        let message = |bytes: &[u8]| match decode(FileId::default(), bytes) {
            Ok(text) => text.to_owned(),
            Err(mistake) => format!("{}: {}", mistake.span.start, mistake.message),
        };
        assert_eq!(message("const é = 1".as_bytes()), "const é = 1");
        assert_eq!(
            message(b"a \xff"),
            "2: this is not UTF-8 text: byte 2 can't be read"
        );
        // Both orders of the two bytes of a character.
        for bytes in [&b"\xff\xfea\0"[..], b"\xfe\xff\0a"] {
            assert_eq!(
                message(bytes),
                "0: this file is saved as UTF-16, and has to be UTF-8"
            );
        }
    }
}
