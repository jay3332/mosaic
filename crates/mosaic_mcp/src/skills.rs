//! The guides in `skills/`, which are part of the program: so they are always about the version of the language that it
//! checks.
//!
//! Clients get them as resources, `skill://mosaic/SKILL.md`, and as what the extension of the protocol for skills
//! (`io.modelcontextprotocol/skills`) wants to know about them.

use std::sync::LazyLock;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_package::sha256;
use mosaic_tools::{Answer, Failure, Style};

include!(concat!(env!("OUT_DIR"), "/skills.rs"));

/// The file that every skill begins with.
const FIRST: &str = "SKILL.md";
/// What the address of each file begins with.
const SCHEME: &str = "skill://";

/// A guide: a folder with a `SKILL.md`, and with files that it sends to for more.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Skill {
    /// What it is called, and its folder.
    pub name: &'static str,
    /// What it is about, and when to use it.
    pub about: &'static str,
    /// Its files. The first one is `SKILL.md`.
    pub files: Vec<File>,
}

/// A file of a skill.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct File {
    /// Its path in the folder of the skill, with `/`.
    pub path: &'static str,
    /// What is in it.
    pub text: &'static str,
    /// The SHA-256 of the text.
    pub hash: String,
}

/// All skills, by name.
pub static SKILLS: LazyLock<Vec<Skill>> = LazyLock::new(|| {
    let mut skills: Vec<Skill> = Vec::new();
    for (path, text) in FILES {
        let (name, path) = path.split_once('/').unwrap_or((path, FIRST));
        let file = File {
            path,
            text,
            hash: sha256::hex(text.as_bytes()),
        };
        match skills.last_mut() {
            Some(skill) if skill.name == name => skill.files.push(file),
            _ => skills.push(Skill {
                name,
                about: field(text, "description"),
                files: vec![file],
            }),
        }
    }
    skills
});

/// A field at the start of a `SKILL.md`. They are plain words in one line, which a test makes sure of.
fn field(text: &'static str, name: &str) -> &'static str {
    let mut lines = header(text);
    let found = lines.find(|(key, _)| *key == name);
    found.map_or("", |(_, value)| value)
}

/// The fields between the first `---` and the next.
fn header(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let lines = text.lines().skip(1).take_while(|line| *line != "---");
    lines.map(|line| line.split_once(": ").unwrap_or((line, "")))
}

impl Skill {
    /// `skill://mosaic/SKILL.md`
    fn address(&self, file: &File) -> String {
        format!("{SCHEME}{}/{}", self.name, file.path)
    }

    /// What clients with the extension for skills get.
    pub fn json(&self) -> Json {
        let header = header(self.files[0].text);
        let header = header.map(|(name, value)| (name.to_owned(), value.into()));
        let files = self.files.iter().map(|file| {
            obj! {
                "uri" => self.address(file),
                "digest" => format!("sha256:{}", file.hash),
                "size" => file.text.len(),
            }
        });
        obj! {
            "uri" => self.address(&self.files[0]),
            "frontmatter" => Json::Obj(header.collect()),
            "resources" => Json::Arr(files.collect()),
        }
    }
}

/// All files as resources. Only the first of a skill says what it is about, because it says what the others are for.
pub fn resources() -> Vec<Json> {
    let mut all = Vec::new();
    for skill in SKILLS.iter() {
        for file in &skill.files {
            let mut fields = vec![("uri".to_owned(), skill.address(file).into())];
            if file.path == FIRST {
                fields.push(("name".into(), skill.name.into()));
                fields.push(("description".into(), skill.about.into()));
            } else {
                fields.push(("name".into(), file.path.into()));
            }
            fields.push(("mimeType".into(), "text/markdown".into()));
            fields.push(("size".into(), file.text.len().into()));
            all.push(Json::Obj(fields));
        }
    }
    all
}

/// The skill whose `SKILL.md` has this address.
pub fn skill_at(address: &str) -> Option<&'static Skill> {
    let mut all = SKILLS.iter();
    all.find(|skill| skill.address(&skill.files[0]) == address)
}

/// The text at an address.
pub fn text_at(address: &str) -> Option<&'static str> {
    let path = address.strip_prefix(SCHEME)?;
    let found = FILES.iter().find(|(known, _)| *known == path);
    found.map(|(_, text)| *text)
}

/// One file of the guides, as the answer of a command.
#[derive(Debug)]
pub struct Guide(pub &'static str);

/// The guide that somebody asks for: by the name of a skill, a path as in the links of `SKILL.md`, or an address. `None` if these words are
/// about something else.
///
/// ```
/// let guide = mosaic_mcp::guide("references/state.md")?;
/// assert!(guide.is_some());
/// assert!(mosaic_mcp::guide("Button")?.is_none());
/// assert!(mosaic_mcp::guide("references/nothing.md").is_err());
/// # Ok::<_, mosaic_tools::Failure>(())
/// ```
pub fn guide(words: &str) -> Result<Option<Guide>, Failure> {
    let words = words.trim();
    match text_at(words).or_else(|| text_called(words)) {
        Some(text) => Ok(Some(Guide(text))),
        None if is_address(words) => {
            let failure = Failure::usage(format!("there is no guide `{words}`"));
            Err(failure.hint("Begin with skill://mosaic/SKILL.md."))
        }
        None => Ok(None),
    }
}

impl Answer for Guide {
    fn text(&self, _: Style) -> String {
        format!("{}\n", self.0.trim_end())
    }

    fn json(&self) -> Json {
        obj! { "guide" => self.0 }
    }
}

/// Whether somebody wants a file of a skill, whether it is there or not.
fn is_address(text: &str) -> bool {
    text.starts_with(SCHEME) || text.ends_with(".md")
}

/// The text that is meant by what the guides call each other: the name of a skill, or a path as in the links of `SKILL.md`.
fn text_called(name: &str) -> Option<&'static str> {
    if let Some(skill) = SKILLS.iter().find(|skill| skill.name == name) {
        return Some(skill.files[0].text);
    }
    let mut files = SKILLS.iter().flat_map(|skill| &skill.files);
    let ends = |file: &&File| {
        let before = file.path.strip_suffix(name);
        before.is_some_and(|before| before.is_empty() || before.ends_with('/'))
    };
    let known = FILES.iter().find(|(path, _)| *path == name);
    let known = known.map(|(_, text)| *text);
    known.or_else(|| files.find(ends).map(|file| file.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_are_there() {
        let names: Vec<_> = SKILLS.iter().map(|skill| skill.name).collect();
        assert_eq!(names, ["mosaic", "mosaic-design", "mosaic-port"]);
        for skill in SKILLS.iter() {
            assert_eq!(skill.files[0].path, FIRST);
            assert!(!skill.about.is_empty());
            for file in &skill.files {
                assert_eq!(text_at(&skill.address(file)), Some(file.text));
            }
        }
        assert!(text_at("skill://mosaic/references/layout.md").is_some());
        for other in [
            "skill://mosaic",
            "skill://mosaic/../mosaic/SKILL.md",
            "skill://nowhere/SKILL.md",
            "file:///etc/passwd",
            "mosaic/SKILL.md",
        ] {
            assert_eq!(text_at(other), None, "{other}");
            assert_eq!(skill_at(other), None, "{other}");
        }
    }

    #[test]
    fn as_guides_call_each_other() {
        let first = |name: &str| text_called(name).and_then(|text| text.lines().next());
        for (name, line) in [
            ("references/layout.md", "# Layout"),
            ("layout.md", "# Layout"),
            ("mosaic/references/layout.md", "# Layout"),
            ("mosaic-design", "---"),
            ("mosaic-design/SKILL.md", "---"),
        ] {
            assert_eq!(first(name), Some(line), "{name}");
        }
        assert_eq!(text_called("SKILL.md"), Some(SKILLS[0].files[0].text));
        for other in ["", "out.md", "layout", "references", ".md"] {
            assert_eq!(text_called(other), None, "{other}");
        }
        // Every link in a guide leads somewhere.
        for (path, text) in FILES {
            for link in text.split("](").skip(1) {
                let link = link.split(')').next().unwrap_or_default();
                let is_file = link.ends_with(".md") && !link.contains("://");
                assert!(!is_file || text_called(link).is_some(), "{link} in {path}");
            }
        }
    }

    /// Clients compare the fields that they get with those in the file, so these must be read as YAML reads them.
    #[test]
    fn headers_are_plain() {
        for skill in SKILLS.iter() {
            let text = skill.files[0].text;
            assert!(text.starts_with("---\n"), "{}", skill.name);
            assert_eq!(field(text, "name"), skill.name);
            for (name, value) in header(text) {
                let is_plain = !value.is_empty()
                    && value.trim() == value
                    && value.starts_with(|c: char| c.is_ascii_alphabetic())
                    && !value.contains(": ")
                    && !value.contains(" #");
                assert!(
                    is_plain,
                    "`{name}` of {} isn't one line of plain words",
                    skill.name
                );
            }
        }
    }
}
