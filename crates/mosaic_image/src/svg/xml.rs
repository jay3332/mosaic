//! Reads XML into a flat list of elements, as far as pictures need it.

use std::borrow::Cow;
use std::ops::Range;

use super::budget::TEXT;
use crate::Error;

/// How deep elements can be nested. Drawing takes some stack for each level.
pub(super) const MAX_DEPTH: usize = 128;

pub(super) struct Element<'a> {
    /// The name without a prefix, or nothing if it is not an SVG element.
    pub name: &'a str,
    /// The index after the last element inside this one.
    pub end: usize,
    /// The index of the element around this one. For the first one, that is itself.
    pub parent: usize,
    attributes: Range<usize>,
}

/// All elements in the order in which they start.
#[derive(Default)]
pub(super) struct Document<'a> {
    pub elements: Vec<Element<'a>>,
    /// Names and values. Names that belong neither to SVG nor to links are empty.
    attributes: Vec<(&'a str, Cow<'a, str>)>,
    /// The text of all style elements.
    pub styles: String,
    /// Other prefixes than the usual ones for the names of SVG, and for links.
    prefixes: Vec<(&'a str, bool)>,
    /// The names of the entities that the document type declares, in order, with the index of the value.
    entities: Vec<(&'a str, usize)>,
    values: Vec<&'a str>,
    /// How many bytes entities can still add.
    growth: usize,
    /// Whether there was a document type with declarations. Sorting what each of very many declares would take very long.
    has_type: bool,
}

impl<'a> Document<'a> {
    /// Reads all elements, or only the first one.
    pub fn read(text: &'a str, only_first: bool) -> Result<Document<'a>, Error> {
        let mut document = Document {
            growth: 8 * text.len(),
            ..Document::default()
        };
        let mut open: Vec<usize> = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find('<') {
            let is_style = open
                .last()
                .is_some_and(|&i| document.elements[i].name == "style");
            if is_style {
                let text = document.decode(&rest[..at])?;
                document.styles.push_str(&text);
            }
            rest = &rest[at + 1..];
            if let Some(comment) = rest.strip_prefix("!--") {
                rest = after(comment, "-->")?.1;
            } else if let Some(data) = rest.strip_prefix("![CDATA[") {
                let (data, after) = after(data, "]]>")?;
                if is_style {
                    document.styles.push_str(data);
                }
                rest = after;
            } else if rest.starts_with('?') {
                rest = after(rest, "?>")?.1;
            } else if rest.starts_with('!') {
                rest = document.read_type(rest)?;
            } else if rest.starts_with('/') {
                rest = after(rest, ">")?.1;
                let Some(element) = open.pop() else { break };
                document.elements[element].end = document.elements.len();
                if open.is_empty() {
                    return Ok(document);
                }
            } else {
                let parent = open.last().copied().unwrap_or(0);
                let (is_empty, after) = document.read_element(rest, parent)?;
                rest = after;
                if only_first || is_empty && open.is_empty() {
                    return Ok(document);
                }
                if !is_empty {
                    open.push(document.elements.len() - 1);
                    if open.len() > MAX_DEPTH {
                        return Err(Error::Unsupported("elements nested this deeply"));
                    }
                }
            }
        }
        Err(Error::Truncated)
    }

    /// Reads a document type and returns what follows. Of the declarations in it, only those of entities matter. A file has only one, so others
    /// are skipped.
    fn read_type(&mut self, text: &'a str) -> Result<&'a str, Error> {
        let (_, end) = split_outside_quotes(text, ['[', '>'])?;
        let Some(mut rest) = end.strip_prefix('[') else {
            return Ok(&end[1..]);
        };
        let is_first = !std::mem::replace(&mut self.has_type, true);
        loop {
            rest = &rest[rest.find(['<', ']']).ok_or(Error::Truncated)?..];
            if rest.starts_with(']') {
                break;
            }
            if let Some(comment) = rest.strip_prefix("<!--") {
                rest = after(comment, "--")?.1;
                continue;
            }
            let (declaration, after) = split_outside_quotes(rest, ['>'; 2])?;
            rest = after;
            if is_first
                && let Some(entity) = declaration.strip_prefix("<!ENTITY")
                && let Some((name, value)) = entity
                    .trim_ascii()
                    .split_once(|c: char| c.is_ascii_whitespace())
                && let value = value.trim_ascii()
                && let Some(value) = value
                    .strip_prefix(['"', '\''])
                    .and_then(|v| v.strip_suffix(['"', '\'']))
            {
                self.entities.push((name, self.values.len()));
                self.values.push(value);
            }
        }
        if is_first {
            // The first one with a name counts.
            self.entities.sort();
            self.entities.dedup_by_key(|(name, _)| *name);
        }
        Ok(after(rest, ">")?.1)
    }

    /// Replaces references to characters and entities. Unknown ones stay as they are, and so do those in the values of
    /// entities.
    fn decode(&mut self, text: &'a str) -> Result<Cow<'a, str>, Error> {
        if !text.contains('&') {
            return Ok(Cow::Borrowed(text));
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            // No name is longer than this.
            let end = rest.bytes().take(64).position(|b| b == b';').unwrap_or(0);
            let name = rest.get(1..end).unwrap_or("");
            if let Some(c) = character(name) {
                out.push(c);
                rest = &rest[end + 1..];
            } else if let Ok(i) = self.entities.binary_search_by_key(&name, |(name, _)| name) {
                let value = self.values[self.entities[i].1];
                self.growth = self
                    .growth
                    .checked_sub(value.len())
                    .ok_or(Error::Unsupported("entities with this much text"))?;
                out.push_str(value);
                rest = &rest[end + 1..];
            } else {
                out.push('&');
                rest = &rest[1..];
            }
        }
        out.push_str(rest);
        Ok(Cow::Owned(out))
    }

    /// Which names a prefix is for, if this one matters: those of SVG, or those for links.
    fn is_link(&self, prefix: &str) -> Option<bool> {
        match prefix {
            "svg" => Some(false),
            "xlink" => Some(true),
            _ => {
                let mut known = self.prefixes.iter();
                known
                    .find(|(p, _)| *p == prefix)
                    .map(|(_, is_link)| *is_link)
            }
        }
    }

    /// Reads from the name of an element to the end of its tag. Returns whether nothing can be in it, and the rest.
    fn read_element(&mut self, text: &'a str, parent: usize) -> Result<(bool, &'a str), Error> {
        const WRONG: Error = Error::Corrupt("the XML is wrong");
        let is_end = |c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/' | '=');
        let (name, mut rest) = text.split_at(text.find(is_end).ok_or(Error::Truncated)?);
        let first = self.attributes.len();
        let is_empty = loop {
            rest = rest.trim_ascii_start();
            if let Some(after) = rest.strip_prefix("/>") {
                rest = after;
                break true;
            }
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break false;
            }
            let (name, after_name) = rest.split_at(rest.find(is_end).ok_or(Error::Truncated)?);
            let value = after_name
                .trim_ascii_start()
                .strip_prefix('=')
                .ok_or(WRONG)?
                .trim_ascii_start();
            let quote = value.chars().next().ok_or(Error::Truncated)?;
            if name.is_empty() || !matches!(quote, '"' | '\'') {
                return Err(WRONG);
            }
            let (value, after) = value[1..].split_once(quote).ok_or(Error::Truncated)?;
            let value = self.decode(value)?;
            if let Some(prefix) = name.strip_prefix("xmlns:") {
                let is_link = match &*value {
                    "http://www.w3.org/2000/svg" => Some(false),
                    "http://www.w3.org/1999/xlink" => Some(true),
                    _ => None,
                };
                if let Some(is_link) = is_link
                    && self.is_link(prefix).is_none()
                    && self.prefixes.len() < 8
                {
                    self.prefixes.push((prefix, is_link));
                }
            } else {
                self.attributes.push((name, value));
            }
            rest = after;
        };
        // The prefix can be declared after it is used.
        for i in first..self.attributes.len() {
            if let Some((prefix, name)) = self.attributes[i].0.split_once(':') {
                let is_link = self.is_link(prefix) == Some(true);
                self.attributes[i].0 = if is_link { name } else { "" };
            }
        }
        let end = self.elements.len() + 1;
        let name = match name.split_once(':') {
            None => name,
            Some((prefix, name)) if self.is_link(prefix) == Some(false) => name,
            Some(_) => "",
        };
        self.elements.push(Element {
            name,
            end,
            parent,
            attributes: first..self.attributes.len(),
        });
        Ok((is_empty, rest))
    }

    /// The names and values of an element's attributes.
    pub fn attributes(&self, element: usize) -> &[(&'a str, Cow<'a, str>)] {
        &self.attributes[self.elements[element].attributes.clone()]
    }

    /// The value of an attribute.
    pub fn get(&self, element: usize, name: &str) -> Option<&str> {
        self.attributes(element)
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| &**value)
    }

    /// How many steps it takes to go through an element's attributes. The data of shapes is counted when it is read.
    pub fn cost(&self, element: usize) -> u64 {
        let costs = self.attributes(element).iter().map(|(name, value)| {
            let is_data = matches!(*name, "d" | "points");
            30 + if is_data {
                0
            } else {
                TEXT * value.len() as u64
            }
        });
        costs.sum()
    }

    /// The elements directly inside another one.
    pub fn children(&self, element: usize) -> impl Iterator<Item = usize> {
        let end = self.elements[element].end;
        let mut next = element + 1;
        std::iter::from_fn(move || {
            let child = next;
            (child < end).then(|| {
                next = self.elements[child].end;
                child
            })
        })
    }
}

/// Splits at the first `end`, which is left out.
fn after<'a>(text: &'a str, end: &str) -> Result<(&'a str, &'a str), Error> {
    text.split_once(end).ok_or(Error::Truncated)
}

/// Splits before the first `ends` that isn't in quotes.
fn split_outside_quotes(text: &str, ends: [char; 2]) -> Result<(&str, &str), Error> {
    let mut quote = None;
    let at = text.find(|c| {
        match quote {
            Some(open) if c == open => quote = None,
            None if ends.contains(&c) => return true,
            None if matches!(c, '"' | '\'') => quote = Some(c),
            _ => {}
        }
        false
    });
    Ok(text.split_at(at.ok_or(Error::Truncated)?))
}

/// The character that a reference stands for without any declaration.
fn character(name: &str) -> Option<char> {
    let number = |digits: &str, base| {
        u32::from_str_radix(digits, base)
            .ok()
            .and_then(char::from_u32)
    };
    match name {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => match name.strip_prefix('#')?.strip_prefix('x') {
            Some(hex) => number(hex, 16),
            None => number(&name[1..], 10),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_attributes_and_styles_are_found() {
        let text = "<?xml version='1.0'?><!DOCTYPE svg [<!ENTITY a 'b'>]><!-- <x> -->\n<svg:svg a='1' xlink:href = \"#&lt;&#65;&#x42;&no;&\">\
             <style>.a{x:y}</style><g inkscape:label='z'><rect/><x:y/></g><style><![CDATA[a>b{}]]></style><path d=''></path></svg:svg> x";
        let document = Document::read(text, false).unwrap();
        let names: Vec<_> = document.elements.iter().map(|e| (e.name, e.end)).collect();
        assert_eq!(
            names,
            [
                ("svg", 7),
                ("style", 2),
                ("g", 5),
                ("rect", 4),
                ("", 5),
                ("style", 6),
                ("path", 7)
            ]
        );
        assert_eq!(document.get(0, "href"), Some("#<AB&no;&"));
        assert_eq!(document.get(2, "label"), None);
        assert_eq!(document.styles, ".a{x:y}a>b{}");
        assert_eq!(document.children(0).collect::<Vec<_>>(), [1, 2, 5, 6]);
        assert_eq!(document.children(2).collect::<Vec<_>>(), [3, 4]);
        assert_eq!(Document::read(text, true).unwrap().elements.len(), 1);
    }

    #[test]
    fn entities_are_replaced_once() {
        let start = "<!DOCTYPE svg PUBLIC 'a[b>' \"c\" [\n<!-- ']> <!ENTITY a 'no'> -->\
                     <!ELEMENT a ANY><!ENTITY a \"it's > & [&b;]\" >\n<!ENTITY % c 'd'>%c;\
                     <!ENTITY b\n'B'><!ENTITY a 'second'><!ENTITY e SYSTEM 'file'><?x ]>?> ] >";
        let text = format!("{start}<svg a='&b;&a;&c;&e;'><style>&b;{{}}</style></svg>");
        let document = Document::read(&text, false).unwrap();
        assert_eq!(document.get(0, "a"), Some("Bit's > & [&b;]&c;&e;"));
        assert_eq!(document.styles, "B{}");

        let long = "a".repeat(1000);
        let text = format!(
            "<!DOCTYPE svg [<!ENTITY a '{long}'>]><svg a='{}'/>",
            "&a;".repeat(1000)
        );
        assert_eq!(
            Document::read(&text, false).err(),
            Some(Error::Unsupported("entities with this much text"))
        );
        for text in [
            "<!DOCTYPE a [",
            "<!DOCTYPE a [<!ENTITY",
            "<!DOCTYPE a [<!----",
            "<!DOCTYPE a [é",
        ] {
            assert_eq!(Document::read(text, false).err(), Some(Error::Truncated));
        }
    }

    #[test]
    fn wrong_text_is_an_error() {
        for text in [
            "",
            "<svg>",
            "<svg",
            "<svg a>",
            "<svg a=b/>",
            "<svg a='b",
            "<!-- <svg/>",
            "</svg>",
            "<svg><g></svg>",
            "<svg ='a'/>",
        ] {
            assert!(Document::read(text, false).is_err(), "{text}");
        }
        let deep = "<g>".repeat(1000);
        assert_eq!(
            Document::read(&deep, false).err(),
            Some(Error::Unsupported("elements nested this deeply"))
        );
    }
}
