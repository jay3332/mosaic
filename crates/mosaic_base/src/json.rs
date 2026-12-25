//! A small JSON value: enough for tool output, the language server and tests.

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
        let mut p = Parser {
            s: text.as_bytes(),
            text,
            i: 0,
            depth: 0,
        };
        let v = p.value()?;
        p.space();
        if p.i == p.s.len() {
            Ok(v)
        } else {
            Err(format!("unexpected text at {}", p.i))
        }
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

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self
            .s
            .get(self.i)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.i += 1;
        }
    }
    fn eat(&mut self, b: u8) -> Result<(), String> {
        self.space();
        if self.s.get(self.i) == Some(&b) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` at {}", b as char, self.i))
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.space();
        self.s.get(self.i).copied()
    }
    fn value(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > 512 {
            return Err("nested too deeply".into());
        }
        let v =
            match self.peek() {
                Some(b'{') => {
                    self.i += 1;
                    let mut fields = Vec::new();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                    } else {
                        loop {
                            self.space();
                            let key = self.string()?;
                            self.eat(b':')?;
                            fields.push((key, self.value()?));
                            if self.peek() == Some(b',') {
                                self.i += 1;
                            } else {
                                self.eat(b'}')?;
                                break;
                            }
                        }
                    }
                    Json::Obj(fields)
                }
                Some(b'[') => {
                    self.i += 1;
                    let mut items = Vec::new();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                    } else {
                        loop {
                            items.push(self.value()?);
                            if self.peek() == Some(b',') {
                                self.i += 1;
                            } else {
                                self.eat(b']')?;
                                break;
                            }
                        }
                    }
                    Json::Arr(items)
                }
                Some(b'"') => Json::Str(self.string()?),
                Some(b't') => self.word("true", Json::Bool(true))?,
                Some(b'f') => self.word("false", Json::Bool(false))?,
                Some(b'n') => self.word("null", Json::Null)?,
                Some(b'-' | b'0'..=b'9') => {
                    let from = self.i;
                    while self.s.get(self.i).is_some_and(|b| {
                        matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                    }) {
                        self.i += 1;
                    }
                    Json::Num(
                        self.text[from..self.i]
                            .parse()
                            .map_err(|_| format!("bad number at {from}"))?,
                    )
                }
                _ => return Err(format!("expected a value at {}", self.i)),
            };
        self.depth -= 1;
        Ok(v)
    }
    fn word(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.s[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(value)
        } else {
            Err(format!("expected `{word}` at {}", self.i))
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let hex = self.text.get(self.i..self.i + 4).ok_or("bad escape")?;
        self.i += 4;
        u32::from_str_radix(hex, 16).map_err(|_| format!("bad escape at {}", self.i))
    }
    fn string(&mut self) -> Result<String, String> {
        if self.s.get(self.i) != Some(&b'"') {
            return Err(format!("expected a string at {}", self.i));
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            let from = self.i;
            while self
                .s
                .get(self.i)
                .is_some_and(|b| !matches!(b, b'"' | b'\\'))
            {
                self.i += 1;
            }
            out.push_str(&self.text[from..self.i]);
            match self.s.get(self.i) {
                None => return Err("unfinished string".into()),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                _ => {
                    let esc = self.s.get(self.i + 1).copied();
                    self.i += 2;
                    match esc {
                        Some(b'n') => out.push('\n'),
                        Some(b't') => out.push('\t'),
                        Some(b'r') => out.push('\r'),
                        Some(b'b') => out.push('\u{8}'),
                        Some(b'f') => out.push('\u{c}'),
                        Some(c @ (b'"' | b'\\' | b'/')) => out.push(c as char),
                        Some(b'u') => {
                            let hi = self.hex4()?;
                            let code = if (0xd800..0xdc00).contains(&hi)
                                && self.s[self.i..].starts_with(b"\\u")
                            {
                                self.i += 2;
                                let lo = self.hex4()?;
                                0x10000 + ((hi - 0xd800) << 10) + (lo.wrapping_sub(0xdc00) & 0x3ff)
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err(format!("bad escape at {}", self.i)),
                    }
                }
            }
        }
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
