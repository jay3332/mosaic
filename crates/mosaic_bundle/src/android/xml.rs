//! Android's XML, which is never text in a package: a table of texts and numbers in an `.apk`, a protocol buffer in an `.aab`.

use std::collections::HashMap;

const NAMESPACE: &str = "http://schemas.android.com/apk/res/android";

/// The value of an attribute.
#[derive(Clone, Debug)]
pub(super) enum Value {
    Text(String),
    Int(u32),
    Flags(u32),
    Bool(bool),
    /// The number of a resource.
    Resource(u32),
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}

impl From<u32> for Value {
    fn from(value: u32) -> Value {
        Value::Int(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Value {
        Value::Bool(value)
    }
}

/// The numbers of Android's own attributes, which never change.
const ATTRIBUTES: &[(&str, u32)] = &[
    ("theme", 0x0101_0000),
    ("label", 0x0101_0001),
    ("icon", 0x0101_0002),
    ("name", 0x0101_0003),
    ("hasCode", 0x0101_000c),
    ("exported", 0x0101_0010),
    ("authorities", 0x0101_0018),
    ("grantUriPermissions", 0x0101_001b),
    ("launchMode", 0x0101_001d),
    ("configChanges", 0x0101_001f),
    ("value", 0x0101_0024),
    ("mimeType", 0x0101_0026),
    ("scheme", 0x0101_0027),
    ("host", 0x0101_0028),
    ("pathPattern", 0x0101_002c),
    ("drawable", 0x0101_0199),
    ("minSdkVersion", 0x0101_020c),
    ("versionCode", 0x0101_021b),
    ("versionName", 0x0101_021c),
    ("targetSdkVersion", 0x0101_0270),
    ("maxSdkVersion", 0x0101_0271),
    ("required", 0x0101_028e),
    ("supportsRtl", 0x0101_03af),
    ("extractNativeLibs", 0x0101_04ea),
    ("appCategory", 0x0101_0545),
    ("foregroundServiceType", 0x0101_0599),
    ("pathSuffix", 0x0101_061e),
    ("usesPermissionFlags", 0x0101_0644),
    ("localeConfig", 0x0101_065b),
];

struct Attribute {
    name: &'static str,
    /// 0 for one that isn't Android's, as `package`.
    number: u32,
    value: Value,
}

/// An element with what is in it.
pub(super) struct Element {
    name: &'static str,
    attributes: Vec<Attribute>,
    children: Vec<Element>,
}

impl Element {
    pub fn new(name: &'static str) -> Element {
        Element {
            name,
            attributes: Vec::new(),
            children: Vec::new(),
        }
    }

    /// An attribute in Android's namespace.
    pub fn with(mut self, name: &'static str, value: impl Into<Value>) -> Element {
        let known = ATTRIBUTES.iter().find(|a| a.0 == name);
        debug_assert!(known.is_some(), "{name}");
        let number = known.map_or(0, |a| a.1);
        let value = value.into();
        self.attributes.push(Attribute {
            name,
            number,
            value,
        });
        // The system looks for them in this order, and doesn't find them in another.
        self.attributes.sort_by_key(|a| (a.number == 0, a.number));
        self
    }

    /// An attribute without a namespace.
    pub fn with_plain(mut self, name: &'static str, value: impl Into<Value>) -> Element {
        let value = value.into();
        self.attributes.push(Attribute {
            name,
            number: 0,
            value,
        });
        self
    }

    pub fn child(mut self, child: Element) -> Element {
        self.children.push(child);
        self
    }

    pub fn push(&mut self, child: Element) {
        self.children.push(child);
    }

    fn walk<'a>(&'a self, each: &mut impl FnMut(&'a Element)) {
        each(self);
        self.children.iter().for_each(|c| c.walk(each));
    }

    /// The form in an `.apk`.
    pub fn binary(&self) -> Vec<u8> {
        // The names of attributes come first, each at the place where the second table has its number.
        let mut numbers: Vec<(u32, &'static str)> = Vec::new();
        self.walk(&mut |e| {
            let own = e.attributes.iter().filter(|a| a.number != 0);
            numbers.extend(own.map(|a| (a.number, a.name)));
        });
        numbers.sort_unstable();
        numbers.dedup();
        let mut texts = Texts::default();
        for (_, name) in &numbers {
            texts.all.push((*name).to_owned());
        }
        let mut body = Vec::new();
        let prefix = [texts.number("android"), texts.number(NAMESPACE)];
        let start = [&[1, NONE][..], &prefix].concat();
        chunk(&mut body, 0x0100, 16, &start);
        let names: HashMap<&str, u32> = numbers.iter().zip(0..).map(|(n, i)| (n.1, i)).collect();
        self.write(&mut body, &mut texts, &names);
        chunk(&mut body, 0x0101, 16, &start);

        let numbers: Vec<u32> = numbers.iter().map(|n| n.0).collect();
        let mut out = Vec::new();
        out.extend(texts.pool(false));
        chunk(&mut out, 0x0180, 8, &numbers);
        out.extend(body);
        let mut all = vec![3, 0, 8, 0];
        all.extend((out.len() as u32 + 8).to_le_bytes());
        all.extend(out);
        all
    }

    fn write(&self, out: &mut Vec<u8>, texts: &mut Texts, names: &HashMap<&str, u32>) {
        let name = texts.number(self.name);
        // The line in a source that never was, no comment, no namespace, the name, where attributes begin and how long each is, how many
        // there are, and that none of them is an identifier, a class or a style.
        let mut words = vec![1, NONE, NONE, name];
        words.push(20 | 20 << 16);
        words.push(self.attributes.len() as u32);
        words.push(0);
        for a in &self.attributes {
            let (space, key) = match a.number {
                0 => (NONE, texts.number(a.name)),
                _ => (texts.number(NAMESPACE), names[a.name]),
            };
            let (raw, kind, data) = match &a.value {
                Value::Text(text) => {
                    let text = texts.number(text);
                    (text, 3, text)
                }
                Value::Int(v) => (NONE, 0x10, *v),
                Value::Flags(v) => (NONE, 0x11, *v),
                Value::Bool(v) => (NONE, 0x12, if *v { NONE } else { 0 }),
                Value::Resource(v) => (NONE, 1, *v),
            };
            words.extend([space, key, raw, 8 | kind << 24, data]);
        }
        chunk(out, 0x0102, 16, &words);
        self.children
            .iter()
            .for_each(|c| c.write(out, texts, names));
        chunk(out, 0x0103, 16, &[1, NONE, NONE, name]);
    }

    /// The form in an `.aab`.
    pub fn proto(&self) -> Vec<u8> {
        self.node(true)
    }

    fn node(&self, is_root: bool) -> Vec<u8> {
        let mut element = Proto::default();
        if is_root {
            let space = Proto::default().text(1, "android").text(2, NAMESPACE);
            element = element.message(1, space);
        }
        element = element.text(3, self.name);
        for a in &self.attributes {
            let mut one = Proto::default();
            if a.number != 0 {
                one = one.text(1, NAMESPACE);
            }
            one = one.text(2, a.name);
            let number = |v: &u32| (v.to_string(), Proto::default().int(6, *v));
            let (text, primitive) = match &a.value {
                // The store reads it like the text of a source, where a backslash begins something special.
                Value::Text(text) => (text.replace('\\', "\\\\"), None),
                Value::Int(v) => {
                    let (text, v) = number(v);
                    (text, Some(v))
                }
                Value::Flags(v) => (format!("0x{v:08x}"), Some(Proto::default().int(7, *v))),
                Value::Bool(v) => (v.to_string(), Some(Proto::default().bool(8, *v))),
                Value::Resource(_) => (String::new(), None),
            };
            if !text.is_empty() {
                one = one.text(3, &text);
            }
            if a.number != 0 {
                one = one.int(5, a.number);
            }
            if let Some(primitive) = primitive {
                one = one.message(6, Proto::default().message(7, primitive));
            } else if let Value::Resource(v) = a.value {
                let reference = Proto::default().int(2, v);
                one = one.message(6, Proto::default().message(1, reference));
            }
            element = element.message(4, one);
        }
        for child in &self.children {
            element = element.bytes(5, &child.node(false));
        }
        Proto::default().message(1, element).0
    }
}

const NONE: u32 = u32::MAX;

/// A piece of a binary file: its kind, the size of its head, its size, and numbers.
fn chunk(out: &mut Vec<u8>, kind: u16, head: u16, words: &[u32]) {
    out.extend(kind.to_le_bytes());
    out.extend(head.to_le_bytes());
    out.extend((words.len() as u32 * 4 + 8).to_le_bytes());
    words.iter().for_each(|w| out.extend(w.to_le_bytes()));
}

/// Texts by their numbers.
#[derive(Default)]
pub(super) struct Texts {
    pub all: Vec<String>,
}

impl Texts {
    pub fn number(&mut self, text: &str) -> u32 {
        let known = self.all.iter().position(|t| t == text);
        known.unwrap_or_else(|| {
            self.all.push(text.to_owned());
            self.all.len() - 1
        }) as u32
    }

    /// The table in a file. The one for resources is in UTF-8, others in UTF-16, which every version of Android reads.
    pub fn pool(&self, is_utf8: bool) -> Vec<u8> {
        let mut data = Vec::new();
        let mut starts = Vec::new();
        for text in &self.all {
            starts.push(data.len() as u32);
            let units = text.encode_utf16().count();
            if is_utf8 {
                for size in [units, text.len()] {
                    if size > 0x7f {
                        data.push((size >> 8) as u8 | 0x80);
                    }
                    data.push(size as u8);
                }
                data.extend(text.as_bytes());
                data.push(0);
            } else {
                if units > 0x7fff {
                    data.extend(((units >> 16) as u16 | 0x8000).to_le_bytes());
                }
                data.extend((units as u16).to_le_bytes());
                text.encode_utf16()
                    .chain([0])
                    .for_each(|u| data.extend(u.to_le_bytes()));
            }
        }
        data.resize(data.len().next_multiple_of(4), 0);
        let head = 28 + 4 * starts.len() as u32;
        let mut out = vec![1, 0, 28, 0];
        let flags = if is_utf8 { 1 << 8 } else { 0 };
        for v in [
            head + data.len() as u32,
            starts.len() as u32,
            0,
            flags,
            head,
            0,
        ] {
            out.extend(v.to_le_bytes());
        }
        starts.iter().for_each(|s| out.extend(s.to_le_bytes()));
        out.extend(data);
        out
    }
}

/// A message of Protocol Buffers.
#[derive(Default)]
pub(super) struct Proto(pub Vec<u8>);

impl Proto {
    fn number(&mut self, mut v: u64) {
        while v > 127 {
            self.0.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }

    /// Also when it is 0: this is for values where that is different from nothing.
    pub fn int(mut self, field: u32, value: u32) -> Proto {
        self.number(u64::from(field) << 3);
        self.number(value.into());
        self
    }

    pub fn bool(self, field: u32, value: bool) -> Proto {
        self.int(field, value.into())
    }

    pub fn bytes(mut self, field: u32, value: &[u8]) -> Proto {
        self.number(u64::from(field) << 3 | 2);
        self.number(value.len() as u64);
        self.0.extend(value);
        self
    }

    pub fn text(self, field: u32, value: &str) -> Proto {
        self.bytes(field, value.as_bytes())
    }

    pub fn message(self, field: u32, value: Proto) -> Proto {
        self.bytes(field, &value.0)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Whether the binary form has this text, which is there with its length and a zero at the end.
    pub fn has_text(binary: &[u8], text: &str) -> bool {
        let units = [text.encode_utf16().count() as u16].into_iter();
        let units = units.chain(text.encode_utf16()).chain([0]);
        let bytes: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
        binary.windows(bytes.len()).any(|w| w == bytes)
    }

    #[test]
    fn backslashes_stay_what_they_are() {
        let one = Element::new("application").with("label", r"a\b");
        assert!(has_text(&one.binary(), r"a\b"));
        let wanted = Proto::default().text(3, r"a\\b").0;
        assert!(one.proto().windows(wanted.len()).any(|w| w == wanted));
    }
}
