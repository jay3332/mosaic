//! A small JSON value: enough for tool output, the language server and tests.

use std::borrow::Cow;
use std::fmt::Write as _;

/// A JSON value. Object keys keep their order.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Json {
    /// `null`
    #[default]
    Null,
    /// `true` or `false`
    Bool(bool),
    /// A number.
    Num(f64),
    /// A string.
    Str(String),
    /// An array.
    Arr(Vec<Json>),
    /// An object.
    Obj(Vec<(String, Json)>),
}

/// Builds a [`Json`] object: `obj! { "line" => 3, "path" => "a.mos" }`.
#[macro_export]
macro_rules! obj {
    ($($key:expr => $value:expr),* $(,)?) => {
        $crate::json::Json::Obj(vec![$(($key.to_string(), $crate::json::Json::from($value))),*])
    };
}

impl From<bool> for Json {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
macro_rules! from_num {
    ($($t:ty),*) => {$(impl From<$t> for Json {
        #[allow(clippy::cast_lossless, clippy::cast_precision_loss)]
        fn from(v: $t) -> Self { Self::Num(v as f64) }
    })*};
}
from_num!(i32, u32, i64, u64, usize, f64, f32);
impl From<&str> for Json {
    fn from(v: &str) -> Self {
        Self::Str(v.into())
    }
}
impl From<String> for Json {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}
impl From<crate::Symbol> for Json {
    fn from(v: crate::Symbol) -> Self {
        Self::Str(v.as_str().into())
    }
}
impl<T: Into<Self>> From<Vec<T>> for Json {
    fn from(v: Vec<T>) -> Self {
        Self::Arr(v.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<Self>> From<Option<T>> for Json {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Null, Into::into)
    }
}

impl std::fmt::Display for Json {
    /// Compact text.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        self.write(&mut out, None, 0);
        f.write_str(&out)
    }
}

impl Json {
    /// Indented text.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(2), 0);
        out
    }

    fn write(&self, out: &mut String, indent: Option<usize>, depth: usize) {
        let line = |out: &mut String, depth: usize| {
            if let Some(n) = indent {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', n * depth));
            }
        };
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Num(n) if n.is_finite() => {
                let _ = write!(out, "{n}");
            }
            Self::Num(_) => out.push_str("null"),
            Self::Str(s) => write_text(out, s),
            Self::Arr(items) if items.is_empty() => out.push_str("[]"),
            Self::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    item.write(out, indent, depth + 1);
                }
                line(out, depth);
                out.push(']');
            }
            Self::Obj(fields) if fields.is_empty() => out.push_str("{}"),
            Self::Obj(fields) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    write_text(out, key);
                    out.push(':');
                    if indent.is_some() {
                        out.push(' ');
                    }
                    value.write(out, indent, depth + 1);
                }
                line(out, depth);
                out.push('}');
            }
        }
    }

    /// Field `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    /// Follows a dotted path of object keys and array indexes.
    pub fn at(&self, path: &str) -> Option<&Self> {
        path.split('.').try_fold(self, |v, key| match v {
            Self::Arr(items) => items.get(key.parse::<usize>().ok()?),
            _ => v.get(key),
        })
    }
    /// The string, if this is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
    /// The number, if this is one.
    pub const fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }
    /// The number as an integer, if it is one exactly.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::float_cmp
    )]
    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64()
            .filter(|n| (*n as i64) as f64 == *n)
            .map(|n| n as i64)
    }
    /// The bool, if this is one.
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    /// The items, if this is an array.
    pub fn as_arr(&self) -> Option<&[Self]> {
        match self {
            Self::Arr(items) => Some(items),
            _ => None,
        }
    }

    /// Parses JSON text.
    ///
    /// # Errors
    /// Returns a message with the byte offset of the problem.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut reader = Reader::new(text);
        let value = reader.value()?;
        reader.end()?;
        Ok(value)
    }
}

/// Writes a text with its quotes, for whoever writes JSON without making a [`Json`] of everything first.
pub fn write_text(out: &mut String, text: &str) {
    out.push('"');
    let mut rest = text;
    // Few texts have something in them that can't stay as it is.
    let is_special = |byte: u8| byte < 0x20 || matches!(byte, b'"' | b'\\');
    while let Some(at) = rest.bytes().position(is_special) {
        out.push_str(&rest[..at]);
        match rest.as_bytes()[at] {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            byte => {
                let _ = write!(out, "\\u{byte:04x}");
            }
        }
        rest = &rest[at + 1..];
    }
    out.push_str(rest);
    out.push('"');
}

/// Reads JSON part by part, for whoever knows what comes: a [`Json`] of something with thousands of parts takes longer than all else about it.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    text: &'a str,
    /// The next byte.
    at: usize,
    depth: usize,
}

/// Every error says what isn't right, with the byte where that is.
#[allow(clippy::missing_errors_doc)]
impl<'a> Reader<'a> {
    /// Begins at the start of a text.
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            depth: 0,
        }
    }

    /// Reads an object. `field` gets the name of each field and has to read its value.
    pub fn object(
        &mut self,
        mut field: impl FnMut(&mut Self, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.eat(b'{')?;
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.space();
            let name = self.string()?;
            self.eat(b':')?;
            field(self, &name)?;
            if self.peek() != Some(b',') {
                return self.eat(b'}');
            }
            self.at += 1;
        }
    }

    /// Reads an array. `item` has to read each item.
    pub fn array(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.eat(b'[')?;
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(());
        }
        loop {
            item(self)?;
            if self.peek() != Some(b',') {
                return self.eat(b']');
            }
            self.at += 1;
        }
    }

    /// Reads anything, with all that is in it.
    pub fn value(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > 512 {
            return Err("nested too deeply".into());
        }
        let value = match self.peek() {
            Some(b'{') => {
                let mut fields = Vec::new();
                self.object(|reader, name| {
                    fields.push((name.to_owned(), reader.value()?));
                    Ok(())
                })?;
                Json::Obj(fields)
            }
            Some(b'[') => {
                let mut items = Vec::new();
                self.array(|reader| {
                    items.push(reader.value()?);
                    Ok(())
                })?;
                Json::Arr(items)
            }
            Some(b'"') => Json::Str(self.string()?.into_owned()),
            Some(b't') => self.word("true", Json::Bool(true))?,
            Some(b'f') => self.word("false", Json::Bool(false))?,
            Some(b'n') => self.word("null", Json::Null)?,
            Some(b'-' | b'0'..=b'9') => {
                let from = self.at;
                let is_part = |b: &u8| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9');
                while self.byte().as_ref().is_some_and(is_part) {
                    self.at += 1;
                }
                let number = self.text[from..self.at].parse();
                Json::Num(number.map_err(|_| format!("bad number at {from}"))?)
            }
            _ => return Err(format!("expected a value at {}", self.at)),
        };
        self.depth -= 1;
        Ok(value)
    }

    /// Nothing may come after what was read.
    pub fn end(&mut self) -> Result<(), String> {
        match self.peek() {
            None => Ok(()),
            Some(_) => Err(format!("unexpected text at {}", self.at)),
        }
    }

    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.byte() {
            self.at += 1;
        }
    }

    fn eat(&mut self, b: u8) -> Result<(), String> {
        if self.peek() == Some(b) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` at {}", b as char, self.at))
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.space();
        self.byte()
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.text.as_bytes()[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(format!("expected `{word}` at {}", self.at))
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let hex = self.text.get(self.at..self.at + 4).ok_or("bad escape")?;
        self.at += 4;
        u32::from_str_radix(hex, 16).map_err(|_| format!("bad escape at {}", self.at))
    }

    /// A string. Most have nothing in them that is written in another way, and stay where they are.
    fn string(&mut self) -> Result<Cow<'a, str>, String> {
        if self.byte() != Some(b'"') {
            return Err(format!("expected a string at {}", self.at));
        }
        self.at += 1;
        let mut out = Cow::Borrowed("");
        loop {
            let from = self.at;
            while self.byte().is_some_and(|b| !matches!(b, b'"' | b'\\')) {
                self.at += 1;
            }
            out += &self.text[from..self.at];
            match self.byte() {
                None => return Err("unfinished string".into()),
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                _ => {
                    self.at += 1;
                    let letter = self.escape()?;
                    out.to_mut().push(letter);
                }
            }
        }
    }

    /// What comes after a `\`.
    fn escape(&mut self) -> Result<char, String> {
        let kind = self.byte();
        self.at += 1;
        Ok(match kind {
            Some(b'n') => '\n',
            Some(b't') => '\t',
            Some(b'r') => '\r',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(c @ (b'"' | b'\\' | b'/')) => c as char,
            Some(b'u') => {
                let first = self.hex4()?;
                let rest = &self.text.as_bytes()[self.at..];
                let code = if (0xd800..0xdc00).contains(&first) && rest.starts_with(b"\\u") {
                    self.at += 2;
                    let second = self.hex4()?;
                    0x10000 + ((first - 0xd800) << 10) + (second.wrapping_sub(0xdc00) & 0x3ff)
                } else {
                    first
                };
                char::from_u32(code).unwrap_or('\u{fffd}')
            }
            _ => return Err(format!("bad escape at {}", self.at)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let v = obj! { "a" => vec![1, 2], "b" => obj! { "c" => "x\n\"y\"", "d" => None::<bool> }, "e" => 1.5 };
        assert_eq!(
            v.to_string(),
            r#"{"a":[1,2],"b":{"c":"x\n\"y\"","d":null},"e":1.5}"#
        );
        assert_eq!(Json::parse(&v.to_string()).unwrap(), v);
        assert_eq!(Json::parse(&v.pretty()).unwrap(), v);
        assert_eq!(v.at("a.1").and_then(Json::as_i64), Some(2));
        assert_eq!(
            Json::parse(r#""\ud83d\ude00""#).unwrap(),
            Json::Str("😀".into())
        );
        assert!(Json::parse("[1,]").is_err());
        assert!(Json::parse("{} x").is_err());
    }

    #[test]
    fn what_is_wrong_is_said_with_its_place() {
        for (text, why) in [
            ("", "expected a value at 0"),
            ("[1 2]", "expected `]` at 3"),
            ("{\"a\" 1}", "expected `:` at 5"),
            ("{a: 1}", "expected a string at 1"),
            ("[tru]", "expected `true` at 1"),
            ("[-]", "bad number at 1"),
            ("\"a", "unfinished string"),
            ("\"\\", "bad escape at 3"),
            ("\"\\x\"", "bad escape at 3"),
            ("\"\\u12\"", "bad escape"),
            ("\"\\u12g4\"", "bad escape at 7"),
            ("{} x", "unexpected text at 3"),
            (&"[".repeat(600), "nested too deeply"),
        ] {
            assert_eq!(Json::parse(text), Err(why.to_owned()), "{text}");
        }
    }

    #[test]
    fn parts_are_read_one_by_one() {
        let text = r#" {"skip": [{}, 1], "a\u0062": [1, 2.5], "none": [], "empty": {}} "#;
        let mut reader = Reader::new(text);
        let mut all = Vec::new();
        let mut names = Vec::new();
        let done = reader.object(|reader, name| {
            names.push(name.to_owned());
            match name {
                "ab" | "none" => reader.array(|reader| {
                    all.extend(reader.value()?.as_f64());
                    Ok(())
                }),
                "empty" => reader.object(|_, name| Err(format!("there is no `{name}`"))),
                _ => reader.value().map(drop),
            }
        });
        assert_eq!((done, reader.end()), (Ok(()), Ok(())));
        assert_eq!(names, ["skip", "ab", "none", "empty"]);
        assert_eq!(all, [1.0, 2.5]);
        let mut reader = Reader::new("{\"b\": 1}");
        let wrong = reader.object(|_, name| Err(format!("there is no `{name}`")));
        assert_eq!(wrong, Err("there is no `b`".to_owned()));
        // Nobody has read the value.
        assert!(Reader::new("{\"b\": 1}").object(|_, _| Ok(())).is_err());
        assert!(Reader::new("[1]").array(|_| Ok(())).is_err());
    }

    #[test]
    fn texts_keep_every_letter() {
        let all: String = (0..0x80)
            .map(char::from)
            .chain("é😀\u{2028}".chars())
            .collect();
        let mut out = String::new();
        write_text(&mut out, &all);
        assert!(out.starts_with(r#""\u0000\u0001"#), "{out}");
        assert!(out.contains(r"\t\n\u000b\u000c\r\u000e"), "{out}");
        assert_eq!(Json::parse(&out).unwrap(), Json::Str(all));
    }
}
