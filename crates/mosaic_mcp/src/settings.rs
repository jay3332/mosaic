//! The server in the settings of programs that have no plugins.
//!
//! These files belong to people, who write comments into them. So nothing is written new: the entry goes in where it belongs, and every
//! other character stays. Whoever calls this asks first if the file is there already.

use std::path::{Path, PathBuf};
use std::{fs, io};

use mosaic_tools::Failure;
use mosaic_tools::files::{describe, shown};

/// The settings of a program, from its documentation in December 2026.
struct Place {
    /// The program has been used if this folder is there.
    folder: &'static str,
    file: &'static str,
    /// The object with the servers.
    servers: &'static str,
    entry: &'static str,
}

const ZED: &str = r#"{ "command": "mosaic", "args": ["mcp"], "env": {} }"#;

/// Paths begin in a home folder.
const PLACES: &[Place] = &[
    Place {
        folder: ".config/zed",
        file: "settings.json",
        servers: "context_servers",
        entry: ZED,
    },
    Place {
        folder: "AppData/Roaming/Zed",
        file: "settings.json",
        servers: "context_servers",
        entry: ZED,
    },
];

/// Settings that don't have the server yet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    /// Where they are, or should be.
    pub file: PathBuf,
    /// What they have now, if the file is there.
    old: Option<String>,
    /// What they should have. Nothing if they are written in a way that isn't understood here.
    new: Option<String>,
    /// What a person can add.
    pub lines: String,
}

/// Looks for settings in a home folder that should have the server and don't.
pub fn missing(home: &Path) -> Vec<Missing> {
    let places = PLACES
        .iter()
        .filter(|place| home.join(place.folder).is_dir());
    let found = places.filter_map(|place| {
        let file = home.join(place.folder).join(place.file);
        let old = match fs::read_to_string(&file) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            // It is something else than a file with text, so nobody adds anything there.
            Err(_) => return None,
        };
        let new = match &old {
            Some(old) if !old.trim().is_empty() => match added(old, place.servers, place.entry) {
                Added::There => return None,
                Added::New(text) => Some(text),
                Added::Unknown => None,
            },
            _ => Some(whole(place.servers, place.entry)),
        };
        let lines = whole(place.servers, place.entry);
        Some(Missing {
            file,
            old,
            new,
            lines,
        })
    });
    found.collect()
}

impl Missing {
    /// Whether somebody has written settings there, so that they have to be asked.
    pub fn is_there(&self) -> bool {
        self.old.is_some()
    }

    /// Whether [`Self::add`] can do it.
    pub fn can_add(&self) -> bool {
        self.new.is_some()
    }

    /// Adds the server, unless the file has changed since somebody was asked.
    pub fn add(&self) -> Result<(), Failure> {
        let failed = |reason: &str| {
            let file = shown(&self.file);
            Failure::tool(format!("nothing was written into `{file}`: {reason}"))
        };
        let Some(new) = &self.new else {
            return Err(failed("it isn't clear where the server belongs"));
        };
        if fs::read_to_string(&self.file).ok() != self.old {
            return Err(failed("somebody has changed it just now"));
        }
        fs::write(&self.file, new).map_err(|error| failed(&describe(&error)))
    }
}

fn whole(servers: &str, entry: &str) -> String {
    format!("{{\n  \"{servers}\": {{\n    \"mosaic\": {entry}\n  }}\n}}\n")
}

#[derive(PartialEq, Eq, Debug)]
enum Added {
    There,
    New(String),
    Unknown,
}

/// Adds the server to settings: into the object with servers if there is one, or else that object at the beginning.
fn added(text: &str, servers: &str, entry: &str) -> Added {
    let Some(outer) = Object::at(text, 0) else {
        return Added::Unknown;
    };
    let with = |object: &Object, line: String, indent: &str| {
        let comma = if object.fields.is_empty() { "" } else { "," };
        let (before, after) = text.split_at(object.begin);
        // An empty object can be on one line.
        let end = if object.fields.is_empty() && !after.starts_with(['\n', '\r']) {
            format!("\n{}", &indent[2..])
        } else {
            String::new()
        };
        Added::New(format!("{before}\n{indent}{line}{comma}{end}{after}"))
    };
    let Some((_, place)) = outer.fields.iter().find(|(name, _)| *name == servers) else {
        let line = format!("\"{servers}\": {{\n    \"mosaic\": {entry}\n  }}");
        return with(&outer, line, "  ");
    };
    match Object::at(text, *place) {
        None => Added::Unknown,
        Some(inner) if inner.fields.iter().any(|(name, _)| *name == "mosaic") => Added::There,
        Some(inner) => with(&inner, format!("\"mosaic\": {entry}"), "    "),
    }
}

/// An object in JSON with comments and commas at the end.
struct Object<'a> {
    /// After its `{`.
    begin: usize,
    /// Names, and where their values begin.
    fields: Vec<(&'a str, usize)>,
}

impl<'a> Object<'a> {
    /// The object at a place, or nothing if something else is there or it doesn't end.
    fn at(text: &'a str, place: usize) -> Option<Self> {
        let mut at = skip(text, place)?;
        if !text[at..].starts_with('{') {
            return None;
        }
        let begin = at + 1;
        let mut fields = Vec::new();
        at = skip(text, begin)?;
        while !text[at..].starts_with('}') {
            let end = string(text, at)?;
            let name = &text[at + 1..end - 1];
            at = skip(text, end)?;
            if !text[at..].starts_with(':') {
                return None;
            }
            let value = skip(text, at + 1)?;
            fields.push((name, value));
            at = skip(text, self::value(text, value)?)?;
            if text[at..].starts_with(',') {
                at = skip(text, at + 1)?;
            } else if !text[at..].starts_with('}') {
                return None;
            }
        }
        Some(Self { begin, fields })
    }
}

/// The next place with something else than spaces and comments.
fn skip(text: &str, mut at: usize) -> Option<usize> {
    loop {
        let rest = &text[at..];
        let trimmed = rest.trim_start_matches([' ', '\t', '\n', '\r', '\u{feff}']);
        at += rest.len() - trimmed.len();
        if trimmed.starts_with("//") {
            at += trimmed.find('\n')?;
        } else if trimmed.starts_with("/*") {
            at += trimmed.find("*/")? + 2;
        } else {
            return (!trimmed.is_empty()).then_some(at);
        }
    }
}

/// The end of a string that begins here.
fn string(text: &str, at: usize) -> Option<usize> {
    let mut chars = text[at..].char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    while let Some((index, next)) = chars.next() {
        match next {
            '"' => return Some(at + index + 1),
            '\\' => drop(chars.next()),
            _ => {}
        }
    }
    None
}

/// The end of a value that begins here.
fn value(text: &str, mut at: usize) -> Option<usize> {
    let mut depth = 0_usize;
    loop {
        match text[at..].chars().next()? {
            '"' => at = string(text, at)?,
            '{' | '[' => {
                depth += 1;
                at += 1;
            }
            '}' | ']' => {
                depth = depth.checked_sub(1)?;
                at += 1;
            }
            ',' | ':' if depth > 0 => at += 1,
            _ => {
                // A number, `true`, `false` or `null`.
                let word = |ch: char| ch.is_ascii_alphanumeric() || "+-.".contains(ch);
                let length = text[at..].find(|ch| !word(ch))?;
                if length == 0 {
                    return None;
                }
                at += length;
            }
        }
        if depth == 0 {
            return Some(at);
        }
        at = skip(text, at)?;
    }
}

#[cfg(test)]
mod tests {
    use std::{env, process};

    use super::*;

    fn new(text: &str) -> String {
        match added(text, "servers", "1") {
            Added::New(text) => text,
            other => panic!("{other:?} for {text}"),
        }
    }

    #[test]
    fn only_the_entry_is_new() {
        assert_eq!(
            new(
                "{\n  // Mine\n  \"a\": [1, {\"b\": \"}\"}], /* } */\n  \"servers\": {\n    \"x\": null, // \"\n  },\n}\n"
            ),
            "{\n  // Mine\n  \"a\": [1, {\"b\": \"}\"}], /* } */\n  \"servers\": {\n    \"mosaic\": 1,\n    \"x\": null, // \"\n  },\n}\n"
        );
        assert_eq!(
            new("// Settings\n{\n  \"a\": true\n}\n"),
            "// Settings\n{\n  \"servers\": {\n    \"mosaic\": 1\n  },\n  \"a\": true\n}\n"
        );
        assert_eq!(new("{}"), "{\n  \"servers\": {\n    \"mosaic\": 1\n  }\n}");
        assert_eq!(
            new("{\n  \"servers\": {}\n}\n"),
            "{\n  \"servers\": {\n    \"mosaic\": 1\n  }\n}\n"
        );
        assert_eq!(
            new("{\"a\": \"\\\"servers\\\": {\", \"servers\": {\"x\": 2}}"),
            "{\"a\": \"\\\"servers\\\": {\", \"servers\": {\n    \"mosaic\": 1,\"x\": 2}}"
        );
    }

    #[test]
    fn what_is_there_or_unclear_stays() {
        let there = "{ \"servers\": { \"mosaic\": { \"command\": \"mine\" } } }";
        assert_eq!(added(there, "servers", "1"), Added::There);
        for text in [
            "[]",
            "{",
            "{ \"a\" 1 }",
            "{ \"servers\": [] }",
            "{ \"a\": 1 \"b\": 2 }",
            "{ a: 1 }",
            "// {}",
        ] {
            assert_eq!(added(text, "servers", "1"), Added::Unknown, "{text}");
        }
    }

    #[test]
    fn a_file_is_only_changed_as_it_was() {
        let home = env::temp_dir().join(format!("mosaic settings {}", process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(missing(&home), []);
        fs::create_dir_all(home.join(".config/zed")).unwrap();
        let [new] = &missing(&home)[..] else {
            panic!("one place");
        };
        assert!(!new.is_there() && new.can_add());
        new.add().unwrap();
        assert_eq!(fs::read_to_string(&new.file).unwrap(), new.lines);
        assert_eq!(missing(&home), []);

        fs::write(&new.file, "{ \"theme\": \"One\" }\n").unwrap();
        let [old] = &missing(&home)[..] else {
            panic!("one place");
        };
        assert!(old.is_there() && old.can_add());
        fs::write(&new.file, "{ \"theme\": \"Two\" }\n").unwrap();
        assert!(old.add().is_err());
        assert_eq!(
            fs::read_to_string(&new.file).unwrap(),
            "{ \"theme\": \"Two\" }\n"
        );
        fs::remove_dir_all(&home).unwrap();
    }
}
