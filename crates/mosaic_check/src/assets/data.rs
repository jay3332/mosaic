//! Files with data, such as `menu.toml` and `articles.json`, as one kind of tree with places.

use std::borrow::Cow;

use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_ir::const_intrinsics::parse_float;
use mosaic_ir::json::tape::{self, Tape};
use mosaic_package::toml;

/// What some editors put before the text.
pub(crate) const MARK: char = '\u{feff}';

/// How such a file is written, which its ending says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Format {
    Json,
    Toml,
    /// The head of a text in Markdown. No ending says this one, because there is a text below it.
    Head,
}

impl Format {
    pub const ENDINGS: [(&str, Self); 2] = [("json", Self::Json), ("toml", Self::Toml)];

    pub fn of(path: &str) -> Option<Self> {
        let ending = super::ending(path)?;
        let mut known = Self::ENDINGS.iter();
        known.find(|(known, _)| *known == ending).map(|(_, f)| *f)
    }
}

/// A value in a file.
#[derive(PartialEq, Debug)]
pub(crate) struct Data<'t> {
    /// All of it, but only the bracket or the header of a list or object.
    pub span: Span,
    pub kind: Kind<'t>,
}

#[derive(PartialEq, Debug)]
pub(crate) enum Kind<'t> {
    Null,
    Bool(bool),
    /// As JSON writes it, or `inf` and `nan`.
    Number(Cow<'t, str>),
    Text(Cow<'t, str>),
    /// What has no quotes in the head of a text. The type that is wanted says whether it is a text, a number, or `true` and `false`.
    Plain(Cow<'t, str>),
    List(Vec<Data<'t>>),
    /// An object or a table.
    Object(Vec<Entry<'t>>),
}

#[derive(PartialEq, Debug)]
pub(crate) struct Entry<'t> {
    pub name: Cow<'t, str>,
    /// Where the name is, with its quotes.
    pub span: Span,
    pub value: Data<'t>,
}

impl Kind<'_> {
    /// What it is, for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Null => "`null`",
            Self::Bool(_) => "a boolean",
            Self::Number(_) => "a number",
            Self::Text(_) => "a text",
            Self::Plain(text) if matches!(&**text, "true" | "false") => "a boolean",
            Self::Plain(text) if parse_float(text).is_some() => "a number",
            Self::Plain(_) => "a text",
            Self::List(_) => "a list",
            Self::Object(_) => "an object",
        }
    }
}

/// Reads a file, or says all that is wrong with how it is written.
pub(crate) fn read(format: Format, file: FileId, text: &str) -> Result<Data<'_>, Vec<Diagnostic>> {
    match format {
        Format::Json => {
            // Some editors put a mark at the start.
            let json = text.strip_prefix(MARK).unwrap_or(text);
            let before = text.len() - json.len();
            let tape = Tape::new(json)
                .map_err(|wrong| vec![not_json(file, text, before + wrong.at, &wrong.message)])?;
            let json = Json { file, before, tape };
            let halves = json.half_texts();
            if halves.is_empty() {
                Ok(json.part(0))
            } else {
                Err(halves)
            }
        }
        Format::Head => super::head::read(file, text),
        Format::Toml => {
            let (table, errors) = toml::read_data(file, text, "asset.content");
            if !errors.is_empty() {
                return Err(errors);
            }
            Ok(Data {
                span: Span::new(file, 0, 0),
                kind: table_of(table),
            })
        }
    }
}

fn table_of(table: toml::Table) -> Kind<'static> {
    let entries = table.entries.into_iter().map(|entry| Entry {
        name: entry.key.into(),
        span: entry.span,
        value: value_of(entry.value),
    });
    Kind::Object(entries.collect())
}

fn value_of(value: toml::Value) -> Data<'static> {
    let kind = match value.kind {
        toml::Kind::Str(text) => Kind::Text(text.into()),
        toml::Kind::Int(number) => Kind::Number(number.to_string().into()),
        toml::Kind::Float(number) => Kind::Number(number.to_string().into()),
        toml::Kind::Bool(value) => Kind::Bool(value),
        toml::Kind::Array(items) => Kind::List(items.into_iter().map(value_of).collect()),
        toml::Kind::Table(table) => table_of(table),
    };
    Data {
        span: value.span,
        kind,
    }
}

struct Json<'t> {
    file: FileId,
    /// How many bytes the file has before the text.
    before: usize,
    tape: Tape<'t>,
}

impl<'t> Json<'t> {
    fn part(&self, at: usize) -> Data<'t> {
        let tape = &self.tape;
        let kind = match tape.kind(at) {
            tape::Kind::Null => Kind::Null,
            tape::Kind::True => Kind::Bool(true),
            tape::Kind::False => Kind::Bool(false),
            tape::Kind::Number => Kind::Number(tape.number(at).into()),
            tape::Kind::Text(_) => Kind::Text(self.text(at)),
            tape::Kind::List => Kind::List(tape.inside(at).map(|at| self.part(at)).collect()),
            tape::Kind::Object => {
                let entries = tape.entries(at).map(|(key, value)| Entry {
                    name: self.text(key),
                    span: self.span(key),
                    value: self.part(value),
                });
                Kind::Object(entries.collect())
            }
        };
        Data {
            span: self.span(at),
            kind,
        }
    }

    fn text(&self, part: usize) -> Cow<'t, str> {
        self.tape.string(part).expect("only whole characters")
    }

    /// Texts and names with half of a character in them, as in `"\ud83d"`. No type can have one.
    fn half_texts(&self) -> Vec<Diagnostic> {
        let tape = &self.tape;
        let is_half =
            |at: &usize| tape.kind(*at) == tape::Kind::Text(true) && tape.string(*at).is_none();
        let halves = (0..tape.after(0)).filter(is_half);
        let message = "the text has half of a character in it";
        halves
            .map(|at| Diagnostic::error("asset.content", self.span(at), message))
            .collect()
    }

    fn span(&self, part: usize) -> Span {
        let place = self.tape.place(part);
        let at = |at: usize| (self.before + at) as u32;
        Span::new(self.file, at(place.start), at(place.end))
    }
}

/// Says what stands where JSON has something else.
fn not_json(file: FileId, text: &str, at: usize, message: &str) -> Diagnostic {
    let at = (0..=at.min(text.len()))
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0);
    let rest = &text[at..];
    let found = rest.chars().next();
    let len = found.map_or(0, char::len_utf8);
    let error = |len: usize, message: String| {
        let span = Span::new(file, at as u32, (at + len) as u32);
        Diagnostic::error("asset.content", span, message)
    };
    let before = text[..at].trim_end();
    let Some(found) = found else {
        return error(0, "the file ends too early".to_owned());
    };
    if message.contains("too deep") {
        return error(len, message.to_owned());
    }
    if rest.starts_with("//") || rest.starts_with("/*") || found == '#' {
        let len = rest
            .lines()
            .next()
            .map_or(len, |line| line.trim_end().len());
        return error(len, "JSON has no comments".to_owned())
            .note("TOML has them, as in `# This is one`, and `asset.value` reads it as well");
    }
    if matches!(found, ']' | '}') && before.ends_with(',') {
        let comma = Span::new(file, before.len() as u32 - 1, before.len() as u32);
        return Diagnostic::error(
            "asset.content",
            comma,
            "JSON has no comma after the last entry",
        )
        .fix(
            mosaic_base::FixStatus::Certain,
            "leave the comma out",
            comma,
            "",
        );
    }
    if found == '\'' {
        return error(len, "a text in JSON is between `\"`".to_owned());
    }
    if found == '\n' || found == '\r' {
        return error(0, "a text ends in the line where it begins".to_owned())
            .note("`\\n` is a line break in it");
    }
    let word: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if word.len() > len {
        return error(word.len(), format!("`{word}` isn't a value of JSON"));
    }
    error(len, format!("JSON has no `{}` here", found.escape_debug()))
}
