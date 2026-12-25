//! TOML, with the places of keys and values, so that errors can point at them.
//!
//! This reads everything of TOML 1.0. Dates and times are texts here, and a mistake in the files that Mosaic itself has. Of TOML 1.1, it reads
//! tables in braces over several lines, with comments, and with a comma after the last entry.

use std::collections::BTreeMap;
use std::ops::Range;

use mosaic_base::{Diagnostic, Edit, FileId, FixStatus, Span};

/// The code of all errors in `mosaic.toml` and `mosaic.lock`.
pub const CODE: &str = "package.file";

/// How deep values can be nested in a line, by brackets and by the points in keys. The same holds for a header.
const MOST_NESTED: usize = 64;
/// From how many entries on a table remembers where each key is.
const MANY: usize = 32;

/// A value with its place.
#[derive(Clone, PartialEq, Debug)]
pub struct Value {
    /// From the first to the last character. For tables with a header, the header.
    pub span: Span,
    /// What it is.
    pub kind: Kind,
}

/// The kinds of [`Value`].
#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// `"text"`
    Str(String),
    /// `42`
    Int(i64),
    /// `4.2`
    Float(f64),
    /// `true`
    Bool(bool),
    /// `[1, 2]`, and tables with a header such as `[[package]]`.
    Array(Vec<Value>),
    /// `{ a = 1 }`, and tables with a header.
    Table(Table),
}

/// Keys with their values, in the order of the file.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Table {
    /// The entries.
    pub entries: Vec<Entry>,
    /// What has made it, which says what can be added.
    by: By,
    /// Where each key is among the entries, if there are many.
    places: BTreeMap<String, usize>,
}

/// What has made a table.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum By {
    /// The header of a table inside of it: `a` in `[a.b]`. It can still get a header or keys.
    #[default]
    Inner,
    /// `[a]` or `[[a]]`: other headers can add tables to it.
    Header,
    /// The keys: `a` in `a.b = 1`. Others like this can add to it, and headers can add tables.
    Keys,
    /// `{ … }`, to which nothing can be added.
    Braces,
}

/// A key with its value.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    /// The key.
    pub key: String,
    /// Where it is written first.
    pub span: Span,
    /// Its value.
    pub value: Value,
}

impl Value {
    /// What it is, for messages: `a string`.
    pub fn describe(&self) -> &'static str {
        match self.kind {
            Kind::Str(_) => "a string",
            Kind::Int(_) | Kind::Float(_) => "a number",
            Kind::Bool(_) => "`true` or `false`",
            Kind::Array(_) => "a list",
            Kind::Table(_) => "a table",
        }
    }

    /// The text of a string.
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            Kind::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The entries of a table.
    pub fn as_table(&self) -> Option<&Table> {
        match &self.kind {
            Kind::Table(table) => Some(table),
            _ => None,
        }
    }

    /// The items of a list.
    pub fn as_array(&self) -> Option<&[Value]> {
        match &self.kind {
            Kind::Array(items) => Some(items),
            _ => None,
        }
    }
}

impl Table {
    /// The value of a key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.place(key).map(|at| &self.entries[at].value)
    }

    fn place(&self, key: &str) -> Option<usize> {
        if self.places.is_empty() {
            self.entries.iter().position(|entry| entry.key == key)
        } else {
            self.places.get(key).copied()
        }
    }

    /// Adds an entry with a key that isn't there.
    fn push(&mut self, entry: Entry) {
        if !self.places.is_empty() {
            self.places.insert(entry.key.clone(), self.entries.len());
        }
        self.entries.push(entry);
        if self.entries.len() == MANY {
            let keys = self.entries.iter().map(|entry| entry.key.clone());
            self.places = keys.zip(0..).collect();
        }
    }
}

/// Reads a file. After a mistake it goes on with the next line, so what could be read is always there.
pub fn read(file: FileId, text: &str) -> (Table, Vec<Diagnostic>) {
    let (table, _, errors) = read_all(file, text);
    (table, errors)
}

/// The same for a file that somebody has written for a program of their own, with `code` for the errors. A date or time without quotes is a
/// text there, with a `T` between both: `2026-12-25T09:30:00Z`.
pub fn read_data(file: FileId, text: &str, code: &'static str) -> (Table, Vec<Diagnostic>) {
    let (table, _, mut errors) = Reader::new(file, text, true).all();
    errors.iter_mut().for_each(|error| error.code = code);
    (table, errors)
}

/// A line such as `[a.b]` or `[[a]]`.
pub(crate) struct Header {
    /// Where the line starts.
    pub start: usize,
    /// The parts of the key.
    pub path: Vec<String>,
}

/// The same with the headers.
pub(crate) fn read_all(file: FileId, text: &str) -> (Table, Vec<Header>, Vec<Diagnostic>) {
    Reader::new(file, text, false).all()
}

/// The first line that `git` has put into a file where two branches changed the same lines.
fn merged(text: &str) -> Option<Range<usize>> {
    let mut at = 0;
    text.split_inclusive('\n').find_map(|line| {
        let start = at;
        at += line.len();
        let is_mark = line.starts_with("<<<<<<< ");
        is_mark.then(|| start..start + line.trim_end().len())
    })
}

/// Text as a TOML string.
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

struct Reader<'a> {
    file: FileId,
    text: &'a str,
    /// Whether dates and times are texts, and not a mistake.
    has_moments: bool,
    at: usize,
    headers: Vec<Header>,
    errors: Vec<Diagnostic>,
    /// Where reading stopped for a table in braces that is never closed. Whatever it is in isn't closed either.
    end_of_open: Option<usize>,
    /// The last brace that was closed, but maybe by the bracket of another one, because its line ends without a comma.
    suspect: usize,
    /// How many bytes are read twice, since it is known only at the end that a brace isn't closed.
    again: usize,
}

/// An error was reported, and the rest of the line can't be read.
struct Lost;

type Read<T> = Result<T, Lost>;

/// The parts of a key such as `dependencies.charts`, with their places.
type Path = Vec<(String, Span)>;

impl<'a> Reader<'a> {
    fn new(file: FileId, text: &'a str, has_moments: bool) -> Self {
        Self {
            file,
            text,
            has_moments,
            at: 0,
            headers: Vec::new(),
            errors: Vec::new(),
            end_of_open: None,
            suspect: 0,
            again: 0,
        }
    }

    fn all(mut self) -> (Table, Vec<Header>, Vec<Diagnostic>) {
        let table = self.document();
        if self.errors.is_empty() {
            self.control_character();
        }
        if !self.errors.is_empty()
            && let Some(line) = merged(self.text)
        {
            let span = self.span(line.start, line.end);
            let message = "two versions of this file were merged, and somebody has to choose here";
            let error = Diagnostic::error(CODE, span, message).note(
                "Keep the lines that are right, from one side or from both, and remove the ones with `<<<<<<<`, `=======` and `>>>>>>>`.",
            );
            // The others only say what these lines aren't.
            self.errors = vec![error];
        }
        (table, self.headers, self.errors)
    }

    fn document(&mut self) -> Table {
        if self.rest().starts_with('\u{feff}') {
            self.at = 3;
        }
        let mut root = Table::default();
        // Where entries go: the table of the last header, and nowhere if it couldn't be read.
        let mut header: Option<Path> = Some(Vec::new());
        loop {
            self.skip_blank_lines();
            let Some(next) = self.peek() else {
                return root;
            };
            let read = if next == '[' {
                header = None;
                self.header(&mut root).map(|path| header = Some(path))
            } else {
                self.entry(0).and_then(|(path, value)| {
                    let Some(header) = &header else {
                        return Ok(());
                    };
                    let table = self.open(&mut root, header, By::Header)?;
                    self.insert(table, path, value)
                })
            };
            match read.and_then(|()| self.end_of_line()) {
                Ok(()) => {}
                Err(Lost) => self.skip_line(),
            }
            (self.end_of_open, self.suspect) = (None, 0);
        }
    }

    /// `[a.b]` or `[[a.b]]`
    fn header(&mut self, root: &mut Table) -> Read<Path> {
        let start = self.at;
        self.at += 1;
        let is_list = self.eat('[');
        self.skip_spaces();
        let path = self.path()?;
        self.skip_spaces();
        let closed = if is_list {
            self.eat(']') && self.eat(']')
        } else {
            self.eat(']')
        };
        if !closed {
            let bracket = if is_list { "`]]`" } else { "`]`" };
            return self.expected(&format!("{bracket} at the end of the header"));
        }
        let span = self.span(start, self.at);
        self.headers.push(Header {
            start: self.text[..start].rfind('\n').map_or(0, |end| end + 1),
            path: path.iter().map(|(key, _)| key.clone()).collect(),
        });
        let Some(((last, last_span), outer)) = path.split_last() else {
            return Err(Lost);
        };
        let outer = self.open(root, outer, By::Header)?;
        let Some(place) = outer.place(last) else {
            let table = Value {
                span,
                kind: Kind::Table(Table {
                    by: By::Header,
                    ..Table::default()
                }),
            };
            let value = if is_list {
                Value {
                    span,
                    kind: Kind::Array(vec![table]),
                }
            } else {
                table
            };
            outer.push(Entry {
                key: last.clone(),
                span: *last_span,
                value,
            });
            return Ok(path);
        };
        let entry = &mut outer.entries[place];
        let first = entry.span;
        match &mut entry.value.kind {
            // `[[package]]` again.
            Kind::Array(items) if is_list && has_headers(items) => {
                items.push(Value {
                    span,
                    kind: Kind::Table(Table {
                        by: By::Header,
                        ..Table::default()
                    }),
                });
                Ok(path)
            }
            // `[a]` after `[a.b]`.
            Kind::Table(table) if !is_list && table.by == By::Inner => {
                table.by = By::Header;
                entry.value.span = span;
                Ok(path)
            }
            _ => self.twice(last, *last_span, first),
        }
    }

    /// `key = value`
    fn entry(&mut self, depth: usize) -> Read<(Path, Value)> {
        let path = self.path()?;
        self.skip_spaces();
        if !self.eat('=') {
            if self.peek() == Some(':') {
                let span = self.span(self.at, self.at + 1);
                let error = Diagnostic::error(
                    CODE,
                    span,
                    "a key and its value are separated by `=`",
                )
                .fix(FixStatus::Certain, "write `=`", span, " =");
                self.errors.push(error);
                return Err(Lost);
            }
            return self.expected("`=` after the key");
        }
        self.skip_spaces();
        let value = self.value(depth + path.len())?;
        Ok((path, value))
    }

    /// Finds the table at a path for a header or for keys with dots, and makes the tables on the way that aren't there. In
    /// a header, a list of tables stands for the last of them.
    fn open<'t>(
        &mut self,
        root: &'t mut Table,
        path: &[(String, Span)],
        by: By,
    ) -> Read<&'t mut Table> {
        let mut table = root;
        for (key, span) in path {
            let place = table.place(key).unwrap_or_else(|| {
                table.push(Entry {
                    key: key.clone(),
                    span: *span,
                    value: Value {
                        span: *span,
                        kind: Kind::Table(Table::default()),
                    },
                });
                table.entries.len() - 1
            });
            let entry = &mut table.entries[place];
            let first = entry.span;
            table = match &mut entry.value.kind {
                Kind::Table(table) => {
                    let is_open = match by {
                        By::Header => table.by != By::Braces,
                        _ => matches!(table.by, By::Inner | By::Keys),
                    };
                    if !is_open {
                        return self.twice(key, *span, first);
                    }
                    if by == By::Keys {
                        table.by = By::Keys;
                    }
                    table
                }
                Kind::Array(items) if by == By::Header && has_headers(items) => {
                    match items.last_mut().map(|item| &mut item.kind) {
                        Some(Kind::Table(table)) => table,
                        _ => return self.twice(key, *span, first),
                    }
                }
                _ => return self.twice(key, *span, first),
            };
        }
        Ok(table)
    }

    fn insert(&mut self, table: &mut Table, path: Path, value: Value) -> Read<()> {
        let Some(((key, span), outer)) = path.split_last() else {
            return Err(Lost);
        };
        let table = self.open(table, outer, By::Keys)?;
        if let Some(place) = table.place(key) {
            let first = table.entries[place].span;
            return self.twice(key, *span, first);
        }
        table.push(Entry {
            key: key.clone(),
            span: *span,
            value,
        });
        Ok(())
    }

    fn twice<T>(&mut self, key: &str, span: Span, first: Span) -> Read<T> {
        let error = Diagnostic::error(CODE, span, format!("`{key}` already has a value"));
        self.errors.push(error.label(first, "it is here"));
        Err(Lost)
    }

    fn path(&mut self) -> Read<Path> {
        let mut path = Vec::new();
        loop {
            self.skip_spaces();
            let start = self.at;
            let key = match self.peek() {
                Some('"') => self.basic_string()?,
                Some('\'') => self.literal_string()?,
                _ => {
                    let is_bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                    let len = self
                        .rest()
                        .find(|c| !is_bare(c))
                        .unwrap_or(self.rest().len());
                    if len == 0 {
                        return self.expected("a key");
                    }
                    self.at += len;
                    self.text[start..self.at].to_owned()
                }
            };
            if path.len() == MOST_NESTED {
                self.at = start;
                return self.expected("a key with fewer parts");
            }
            path.push((key, self.span(start, self.at)));
            self.skip_spaces();
            if !self.eat('.') {
                return Ok(path);
            }
        }
    }

    fn value(&mut self, depth: usize) -> Read<Value> {
        let start = self.at;
        if depth > MOST_NESTED {
            return self.expected("a value that isn't nested this deep");
        }
        let kind = match self.peek() {
            Some('"') => Kind::Str(if self.rest().starts_with("\"\"\"") {
                self.long_string("\"\"\"")?
            } else {
                self.basic_string()?
            }),
            Some('\'') => Kind::Str(if self.rest().starts_with("'''") {
                self.long_string("'''")?
            } else {
                self.literal_string()?
            }),
            Some('[') => self.array(depth)?,
            Some('{') => self.inline_table(depth)?,
            Some(c) if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '_') => {
                self.word()?
            }
            _ => return self.expected("a value"),
        };
        Ok(Value {
            span: self.span(start, self.at),
            kind,
        })
    }

    /// A number, `true` or `false`.
    fn word(&mut self) -> Read<Kind> {
        let start = self.at;
        let is_part =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '_' | ':' | '/');
        let len = self
            .rest()
            .find(|c| !is_part(c))
            .unwrap_or(self.rest().len());
        self.at += len;
        let word = &self.text[start..self.at];
        match word {
            "true" => return Ok(Kind::Bool(true)),
            "false" => return Ok(Kind::Bool(false)),
            _ => {}
        }
        if let Some(number) = number(word) {
            return Ok(number);
        }
        if self.has_moments && is_moment(word) {
            // There can be a space between the date and the time.
            let time = self.rest().strip_prefix(' ').unwrap_or_default();
            let len = time.find(|c| !is_part(c)).unwrap_or(time.len());
            let time = &time[..len];
            if word.len() == 10 && !word.contains(':') && is_moment(time) && time.contains(':') {
                let whole = format!("{word}T{time}");
                self.at += 1 + len;
                return Ok(Kind::Str(whole));
            }
            return Ok(Kind::Str(word.to_owned()));
        }
        let span = self.span(start, self.at);
        let is_like_moment =
            word.starts_with(|c: char| c.is_ascii_digit()) && word.contains([':', '-']);
        let error = if is_like_moment && !self.has_moments {
            Diagnostic::error(CODE, span, "dates and times can't be used here")
        } else {
            Diagnostic::error(CODE, span, format!("`{word}` isn't a value"))
        };
        let error = error.fix(FixStatus::Likely, "write it as a string", span, quote(word));
        self.errors.push(error);
        Err(Lost)
    }

    fn array(&mut self, depth: usize) -> Read<Kind> {
        let start = self.at;
        self.at += 1;
        let mut items = Vec::new();
        loop {
            self.skip_blank_lines();
            if self.eat(']') {
                return Ok(Kind::Array(items));
            }
            if self.peek().is_none() {
                return self.unclosed(start, "`]`");
            }
            items.push(self.value(depth + 1)?);
            self.skip_blank_lines();
            if !self.eat(',') && self.peek() != Some(']') {
                if self.peek().is_none() {
                    return self.unclosed(start, "`]`");
                }
                return self.expected("`,` or `]`");
            }
        }
    }

    /// `{ a = 1, b = 2 }`, also over several lines.
    ///
    /// Only the first mistake in it is reported, because others often follow from that one.
    fn inline_table(&mut self, depth: usize) -> Read<Kind> {
        let start = self.at;
        let count = self.errors.len();
        self.at += 1;
        let mut table = Table::default();
        // After the last thing that could be read.
        let mut end = self.at;
        // Where a comma is missing.
        let mut missing = Vec::new();
        // The same for the end of the first line, where somebody may have wanted to close it instead.
        let mut doubt = None;
        let mut is_wrong = false;
        let mut has_lines = self.skip_lines();
        let is_closed = loop {
            if self.eat('}') {
                break true;
            }
            // No key starts like a header.
            if self.peek().is_none() || self.peek() == Some('[') && self.is_first_in_line() {
                break false;
            }
            match self.entry(depth) {
                Ok((path, value)) => is_wrong |= self.insert(&mut table, path, value).is_err(),
                Err(Lost) if self.end_of_open.is_some() => break false,
                Err(Lost) if !has_lines => return Err(Lost),
                Err(Lost) => {
                    is_wrong = true;
                    self.errors.truncate(count + 1);
                    self.skip_line();
                    end = self.at;
                    self.skip_lines();
                    continue;
                }
            }
            end = self.at;
            let is_next_line = self.skip_lines();
            let is_first_line = !has_lines;
            has_lines |= is_next_line;
            let is_key = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '"' | '\'');
            if self.eat(',') {
                end = self.at;
                has_lines |= self.skip_lines();
            } else if is_next_line && self.peek() != Some('}') || self.peek().is_some_and(is_key) {
                missing.push(end);
                if is_next_line && is_first_line {
                    doubt = Some(end);
                    // A file could be written so that all of it is read again for each of its lines.
                    if self.again > self.text.len() {
                        break false;
                    }
                }
            } else if !matches!(self.peek(), None | Some('}')) {
                is_wrong = true;
                let lost = self.expected("`,` or `}`");
                if !has_lines {
                    return lost;
                }
                self.errors.truncate(count + 1);
                self.skip_line();
                end = self.at;
                self.skip_lines();
            }
        };
        if !is_closed {
            // One in this has said it already.
            let is_known = self.end_of_open.is_some();
            let stop = *self.end_of_open.get_or_insert(end);
            if let Some(end) = doubt {
                // Then the next lines have nothing to do with this.
                self.errors.truncate(count);
                self.again += stop - end;
                self.at = end;
                return self.unclosed(start, "`}`");
            }
            if has_lines || !is_known {
                self.at = stop;
            }
            if !is_wrong && !is_known {
                self.errors.truncate(count);
                return self.unclosed(start.max(self.suspect), "`}`");
            }
            return Err(Lost);
        }
        if is_wrong {
            self.errors.truncate(count + 1);
            return Err(Lost);
        }
        if let Some(&first) = missing.first() {
            if doubt.is_some() {
                self.suspect = start;
            }
            self.errors.truncate(count);
            self.missing_commas(first, &missing);
        }
        close(&mut table);
        Ok(Kind::Table(table))
    }

    fn basic_string(&mut self) -> Read<String> {
        let start = self.at;
        self.at += 1;
        let mut text = String::new();
        loop {
            let rest = self.rest();
            let plain = rest.split(['"', '\\', '\n', '\r']).next();
            let plain = plain.unwrap_or_default();
            text.push_str(plain);
            self.at += plain.len();
            match self.next_char() {
                Some('"') => return Ok(text),
                Some('\\') => self.escape(&mut text, false)?,
                _ => return self.unclosed(start, "`\"`"),
            }
        }
    }

    fn literal_string(&mut self) -> Read<String> {
        let start = self.at;
        // Not further than the line: with many of these in a long one, each would look at all of the rest.
        let rest = &self.rest()[1..];
        match rest.find(['\'', '\n']) {
            Some(len) if rest[len..].starts_with('\'') => {
                self.at += len + 2;
                Ok(self.text[start + 1..self.at - 1].to_owned())
            }
            _ => self.unclosed(start, "`'`"),
        }
    }

    /// `"""text"""` or `'''text'''`
    fn long_string(&mut self, quotes: &str) -> Read<String> {
        let start = self.at;
        self.at += 3;
        // A line break right after the quotes doesn't count.
        let _ = self.eat('\r');
        let _ = self.eat('\n');
        let mut text = String::new();
        loop {
            if self.rest().starts_with(quotes) {
                self.at += 3;
                // One or two more quotes belong to the text.
                for _ in 0..2 {
                    if self.rest().starts_with(&quotes[..1]) {
                        text.push_str(&quotes[..1]);
                        self.at += 1;
                    }
                }
                return Ok(text);
            }
            match self.next_char() {
                Some('\\') if quotes.starts_with('"') => self.escape(&mut text, true)?,
                Some(c) => text.push(c),
                None => return self.unclosed(start, &format!("`{quotes}`")),
            }
        }
    }

    /// After `\`.
    fn escape(&mut self, text: &mut String, long: bool) -> Read<()> {
        let start = self.at - 1;
        let digits = match self.next_char() {
            Some('b') => return push(text, '\u{8}'),
            Some('t') => return push(text, '\t'),
            Some('n') => return push(text, '\n'),
            Some('f') => return push(text, '\u{c}'),
            Some('r') => return push(text, '\r'),
            Some('"') => return push(text, '"'),
            Some('\\') => return push(text, '\\'),
            Some('u') => 4,
            Some('U') => 8,
            Some(' ' | '\t' | '\r' | '\n') if long => {
                // At the end of a line: the break and all that is blank after it are left out.
                let rest = &self.text[start + 1..];
                let text = rest.trim_start_matches([' ', '\t', '\r', '\n']);
                let blank = &rest[..rest.len() - text.len()];
                if blank.contains('\n') {
                    self.at = start + 1 + blank.len();
                    return Ok(());
                }
                0
            }
            _ => 0,
        };
        let code = self
            .rest()
            .get(..digits)
            .filter(|code| digits > 0 && !code.starts_with('+'));
        let c = code
            .and_then(|code| u32::from_str_radix(code, 16).ok())
            .and_then(char::from_u32);
        match c {
            Some(c) => {
                self.at += digits;
                push(text, c)
            }
            None => {
                let span = self.span(start, self.at);
                let error = Diagnostic::error(CODE, span, "this escape doesn't exist")
                    .note("Write `\\\\` for a backslash, or put the text between `'`, where it has no meaning.")
                    .fix(FixStatus::Likely, "write a backslash", span.at_start(), "\\");
                self.errors.push(error);
                Err(Lost)
            }
        }
    }

    // Moving on.

    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += c.len_utf8();
        }
        found
    }

    fn skip_spaces(&mut self) {
        while self.eat(' ') || self.eat('\t') {}
    }

    /// Spaces, line breaks and comments.
    fn skip_blank_lines(&mut self) {
        loop {
            self.skip_spaces();
            match self.peek() {
                Some('\n' | '\r') => self.at += 1,
                Some('#') => self.skip_line(),
                _ => return,
            }
        }
    }

    /// The same, and whether there was a line break.
    fn skip_lines(&mut self) -> bool {
        let start = self.at;
        self.skip_blank_lines();
        self.text[start..self.at].contains('\n')
    }

    fn is_first_in_line(&self) -> bool {
        let before = self.text[..self.at].trim_end_matches([' ', '\t']);
        before.is_empty() || before.ends_with('\n')
    }

    /// To the end of this line, which isn't passed.
    fn skip_line(&mut self) {
        let len = self.rest().find('\n').unwrap_or(self.rest().len());
        self.at += len;
    }

    fn end_of_line(&mut self) -> Read<()> {
        self.skip_spaces();
        match self.peek() {
            None | Some('\n' | '\r' | '#') => Ok(()),
            _ => self.expected("the end of the line"),
        }
    }

    // Errors.

    /// The first character that can't be in a file at all, in strings and comments either.
    fn control_character(&mut self) {
        let found = self.text.char_indices().find(|&(at, c)| match c {
            '\t' | '\n' => false,
            '\r' => !self.text[at + 1..].starts_with('\n'),
            _ => c.is_ascii_control(),
        });
        if let Some((at, c)) = found {
            let code = u32::from(c);
            let span = self.span(at, at + 1);
            let message = format!("the control character U+{code:04X} can't be in this file");
            let error = Diagnostic::error(CODE, span, message)
                .note(format!("In a string between `\"`, it is `\\u{code:04X}`."));
            self.errors.push(error);
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.file, start as u32, end as u32)
    }

    fn expected<T>(&mut self, what: &str) -> Read<T> {
        let len = self
            .peek()
            .filter(|c| !c.is_whitespace())
            .map_or(0, char::len_utf8);
        let span = self.span(self.at, self.at + len);
        self.errors
            .push(Diagnostic::error(CODE, span, format!("expected {what}")));
        Err(Lost)
    }

    /// All at once, for who isn't used to them.
    fn missing_commas(&mut self, first: usize, places: &[usize]) {
        let edits = places.iter().map(|&at| Edit {
            span: self.span(at, at),
            text: ",".to_owned(),
        });
        let title = if places.len() == 1 {
            "add the comma"
        } else {
            "add the commas"
        };
        let error = Diagnostic::error(CODE, self.span(first, first), "expected `,` or `}`")
            .fix_edits(FixStatus::Certain, title, edits.collect());
        self.errors.push(error);
    }

    fn unclosed<T>(&mut self, start: usize, closing: &str) -> Read<T> {
        let span = self.span(start, start + 1);
        let message = format!("this is never closed: {closing} is missing");
        self.errors.push(Diagnostic::error(CODE, span, message));
        Err(Lost)
    }
}

fn push(text: &mut String, c: char) -> Read<()> {
    text.push(c);
    Ok(())
}

/// Whether these are tables such as `[[package]]`. A list in brackets has none, or tables in braces.
fn has_headers(items: &[Value]) -> bool {
    let last = items.last().and_then(Value::as_table);
    last.is_some_and(|table| table.by == By::Header)
}

/// For a table in braces, and those in it that keys with dots have made.
fn close(table: &mut Table) {
    table.by = By::Braces;
    for entry in &mut table.entries {
        if let Kind::Table(table) = &mut entry.value.kind {
            close(table);
        }
    }
}

fn number(word: &str) -> Option<Kind> {
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = word.strip_prefix(prefix) {
            let digits = without_marks(digits, radix)?;
            let digits = Some(digits).filter(|digits| !digits.starts_with(['+', '-']));
            return digits
                .and_then(|digits| i64::from_str_radix(&digits, radix).ok())
                .map(Kind::Int);
        }
    }
    let plain = without_marks(word, 10)?;
    let unsigned = plain.strip_prefix(['+', '-']).unwrap_or(&plain);
    match unsigned {
        "inf" if plain.starts_with('-') => return Some(Kind::Float(f64::NEG_INFINITY)),
        "inf" => return Some(Kind::Float(f64::INFINITY)),
        "nan" => return Some(Kind::Float(f64::NAN)),
        _ => {}
    }
    let whole = unsigned
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(unsigned.len());
    // No zeros in front, and digits on both sides of the point.
    if whole == 0 || whole > 1 && unsigned.starts_with('0') {
        return None;
    }
    if whole == unsigned.len() {
        return plain.parse().ok().map(Kind::Int);
    }
    let rest = &unsigned[whole..];
    let after_point = rest.strip_prefix('.');
    if after_point.is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
        || rest
            .contains(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')))
    {
        return None;
    }
    plain.parse().ok().map(Kind::Float)
}

/// Whether a word has the form of a date, a time, or both. Whoever needs one looks at the numbers.
fn is_moment(word: &str) -> bool {
    let has_form = |form: &str| {
        let start = word.as_bytes().get(..form.len());
        start.is_some_and(|start| {
            let mut all = start.iter().zip(form.bytes());
            all.all(|(c, form)| {
                if form == b'0' {
                    c.is_ascii_digit()
                } else {
                    *c == form
                }
            })
        })
    };
    let is_part = |c: char| c.is_ascii_digit() || "-+:.TtZz".contains(c);
    (has_form("0000-00-00") || has_form("00:00")) && word.chars().all(is_part)
}

/// Digits without `_`, which can only stand between two of them.
fn without_marks(digits: &str, radix: u32) -> Option<String> {
    let parts: Vec<&str> = digits.split('_').collect();
    let is_digit = |c: char| c.is_digit(radix);
    let is_right = parts
        .windows(2)
        .all(|pair| pair[0].ends_with(is_digit) && pair[1].starts_with(is_digit));
    is_right.then(|| parts.concat())
}
