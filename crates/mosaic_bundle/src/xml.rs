//! XML, and property lists written in it.

use crate::hash::base64;

/// Text as it stands between tags and in attributes. Signs that XML can't have are left out.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A value of a property list.
#[derive(Clone, Debug)]
pub(crate) enum Plist {
    Text(String),
    Int(i64),
    Bool(bool),
    Data(Vec<u8>),
    List(Vec<Plist>),
    Dict(Vec<(String, Plist)>),
}

impl From<&str> for Plist {
    fn from(text: &str) -> Plist {
        Plist::Text(text.to_owned())
    }
}

impl From<String> for Plist {
    fn from(text: String) -> Plist {
        Plist::Text(text)
    }
}

impl From<bool> for Plist {
    fn from(value: bool) -> Plist {
        Plist::Bool(value)
    }
}

impl From<i64> for Plist {
    fn from(value: i64) -> Plist {
        Plist::Int(value)
    }
}

impl<T: Into<Plist>> From<Vec<T>> for Plist {
    fn from(values: Vec<T>) -> Plist {
        Plist::List(values.into_iter().map(Into::into).collect())
    }
}

/// A dictionary that is written in the order in which it is made.
#[derive(Default)]
pub(crate) struct Dict(Vec<(String, Plist)>);

impl Dict {
    pub fn new() -> Dict {
        Dict::default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn set(&mut self, key: &str, value: impl Into<Plist>) {
        self.0.push((key.to_owned(), value.into()));
    }

    pub fn with(mut self, key: &str, value: impl Into<Plist>) -> Dict {
        self.set(key, value);
        self
    }
}

impl From<Dict> for Plist {
    fn from(dict: Dict) -> Plist {
        Plist::Dict(dict.0)
    }
}

impl Plist {
    /// The whole file.
    pub fn file(&self) -> Vec<u8> {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n",
        );
        self.write(&mut out, 0);
        out.push_str("</plist>\n");
        out.into_bytes()
    }

    fn write(&self, out: &mut String, depth: usize) {
        let indent = "\t".repeat(depth);
        out.push_str(&indent);
        match self {
            Plist::Text(text) => out.push_str(&format!("<string>{}</string>\n", escape(text))),
            Plist::Int(value) => out.push_str(&format!("<integer>{value}</integer>\n")),
            Plist::Bool(value) => out.push_str(&format!("<{value}/>\n")),
            Plist::Data(data) => out.push_str(&format!("<data>{}</data>\n", base64(data))),
            Plist::List(values) => {
                out.push_str("<array>\n");
                values.iter().for_each(|v| v.write(out, depth + 1));
                out.push_str(&format!("{indent}</array>\n"));
            }
            Plist::Dict(entries) => {
                out.push_str("<dict>\n");
                for (key, value) in entries {
                    out.push_str(&format!("{indent}\t<key>{}</key>\n", escape(key)));
                    value.write(out, depth + 1);
                }
                out.push_str(&format!("{indent}</dict>\n"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_lists_escape_and_nest() {
        let list = Dict::new().with("a & b", "<1>").with(
            "n",
            vec![Plist::from(true), Plist::from(7), Plist::Data(vec![1])],
        );
        let text = String::from_utf8(Plist::from(list).file()).unwrap();
        let wanted = "<dict>\n\t<key>a &amp; b</key>\n\t<string>&lt;1&gt;</string>\n\t<key>n</key>\n\t<array>\n\t\t<true/>\n\t\t\
                      <integer>7</integer>\n\t\t<data>AQ==</data>\n\t</array>\n</dict>\n</plist>\n";
        assert!(text.ends_with(wanted), "{text}");
    }
}
