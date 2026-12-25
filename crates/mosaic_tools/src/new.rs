//! Making a package to start from.

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use mosaic_base::json::Json;
use mosaic_base::{FileId, obj};

use crate::answer::{Answer, Failure};
use crate::files::{describe, shown};
use crate::style::{Style, table};
use crate::workspace::one_path;

/// The names of the templates, the usual one first.
pub const NAMES: &[&str] = &["app", "site", "terminal", "library"];

/// Files that a package starts with. In paths and texts, `__name__` is the name of the package, `__Name__` that of its app,
/// and `__title__` the one for people.
struct Template {
    /// What it makes.
    about: &'static str,
    files: &'static [(&'static str, &'static str)],
}

const MANIFEST: (&str, &str) = ("mosaic.toml", "name = \"__name__\"\nversion = \"0.1.0\"\n");

fn template(name: &str) -> Option<Template> {
    let (about, files): (_, &[_]) = match name {
        "app" => (
            "an app",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/app.mos")),
            ],
        ),
        "site" => (
            "a site",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/site/main.mos")),
                (
                    "src/articles.mos",
                    include_str!("../templates/site/articles.mos"),
                ),
            ],
        ),
        "terminal" => (
            "a program for terminals",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/terminal.mos")),
            ],
        ),
        "library" => (
            "a library",
            &[
                MANIFEST,
                (
                    "src/price_tag.mos",
                    include_str!("../templates/library/price_tag.mos"),
                ),
                (
                    "src/money.mos",
                    include_str!("../templates/library/money.mos"),
                ),
            ],
        ),
        _ => return None,
    };
    Some(Template { about, files })
}

/// A package that was made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Created {
    /// Its name.
    pub name: String,
    /// What it is.
    pub about: &'static str,
    /// Where it is.
    pub folder: PathBuf,
    /// Its files, as paths in the folder.
    pub files: Vec<String>,
}

/// Makes a package in a new or empty folder. Its name is made from that of the folder.
pub fn new(folder: &Path, template_name: &str) -> Result<Created, Failure> {
    let Some(template) = template(template_name) else {
        return Err(
            Failure::usage(format!("there is no template `{template_name}`"))
                .hint(format!("There are `{}`.", NAMES.join("`, `"))),
        );
    };
    let place = one_path(folder);
    let name = name_of(&place.file_name().unwrap_or_default().to_string_lossy());
    if place.is_file() {
        return Err(Failure::usage(format!("`{}` is a file", folder.display()))
            .hint("Give another name for the folder."));
    }
    // What version control and the system put into a folder doesn't matter.
    let entries = fs::read_dir(&place).into_iter().flatten().flatten();
    let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
    if let Some(other) = names.into_iter().find(|name| !name.starts_with('.')) {
        return Err(Failure::usage(format!(
            "the folder `{}` isn't empty, there is `{other}` in it",
            folder.display()
        ))
        .hint("Give another name, or move away what is there."));
    }
    let app = app_name(&name, &template);
    let fill = |text: &str| {
        text.replace("__name__", &name)
            .replace("__Name__", &app)
            .replace("__title__", &in_capitals(&name, " "))
    };
    let mut files = Vec::new();
    for (path, text) in template.files {
        let file = place.join(path);
        let result = fs::create_dir_all(file.parent().unwrap_or(&place))
            .and_then(|()| fs::write(&file, fill(text)));
        if let Err(error) = result {
            let reason = describe(&error);
            return Err(Failure::tool(format!(
                "`{}` can't be written: {reason}",
                shown(&file)
            )));
        }
        files.push((*path).to_owned());
    }
    Ok(Created {
        name,
        about: template.about,
        folder: place,
        files,
    })
}

/// A name that a package can have: `Mina's garden!` gives `minas_garden`.
fn name_of(folder: &str) -> String {
    let mut name = String::new();
    for c in folder.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' => name.push(c.to_ascii_lowercase()),
            '\'' | '’' => {}
            _ if !name.is_empty() && !name.ends_with('_') => name.push('_'),
            _ => {}
        }
    }
    let start = name.trim_start_matches(|c: char| !c.is_ascii_lowercase());
    let mut name = start.trim_end_matches('_').to_owned();
    if name.is_empty() {
        name = "app".into();
    }
    // Others have to be able to write it in an import.
    if mosaic_syntax::lex(FileId::default(), &name).tokens[0]
        .kind
        .is_keyword()
    {
        name.push_str("_app");
    }
    name
}

/// The name of the program in the source. If the template uses it already, as it does `App`, it is `MyApp`.
fn app_name(name: &str, template: &Template) -> String {
    let own = in_capitals(name, "");
    let is_used = template.files.iter().any(|(_, text)| {
        let tokens = mosaic_syntax::lex(FileId::default(), text).tokens;
        let mut words = tokens
            .iter()
            .map(|token| &text[token.span.start as usize..token.span.end as usize]);
        words.any(|word| word == own)
    });
    if is_used { format!("My{own}") } else { own }
}

/// `my_garden` as `MyGarden` or `My garden`.
fn in_capitals(name: &str, between: &str) -> String {
    let mut out = String::new();
    for (i, word) in name.split('_').enumerate() {
        out.push_str(if i > 0 { between } else { "" });
        // A title is a sentence, and a name has a capital letter for every word.
        let mut letters = word.chars();
        match letters.next().filter(|_| i == 0 || between.is_empty()) {
            Some(first) => {
                out.push(first.to_ascii_uppercase());
                out.push_str(letters.as_str());
            }
            None => out.push_str(word),
        }
    }
    out
}

/// What each file is for.
fn purpose(path: &str) -> &'static str {
    match path {
        "mosaic.toml" => "name, version and dependencies",
        "src/main.mos" => "the program, start here",
        "src/articles.mos" => "what the site tells",
        "src/price_tag.mos" => "a component for others, start here",
        "src/money.mos" => "what it calculates with",
        _ => "",
    }
}

impl Answer for Created {
    fn text(&self, style: Style) -> String {
        let folder = shown(&self.folder);
        let mut out = format!(
            "{} {} with the name `{}` in {folder}\n",
            style.good("made"),
            self.about,
            self.name
        );
        let rows = self
            .files
            .iter()
            .map(|path| (path.clone(), purpose(path).to_owned()));
        out.push_str(&table(&rows.collect::<Vec<_>>(), style, 2));
        out.push_str("\nNow run\n");
        if folder != "." {
            // Names with spaces need quotes, and quotes in names something else in every shell.
            let is_plain = |c: char| c.is_alphanumeric() || "/._-~".contains(c);
            let quote = if folder.chars().all(is_plain) {
                ""
            } else {
                "\""
            };
            out.push_str(&format!(
                "  {}\n",
                style.name(&format!("cd {quote}{folder}{quote}"))
            ));
        }
        out.push_str(&format!("  {}\n", style.name("mosaic check --watch")));
        out
    }

    fn json(&self) -> Json {
        obj! {
            "ok" => true,
            "name" => self.name.as_str(),
            "folder" => self.folder.to_string_lossy().into_owned(),
            "files" => self.files.iter().map(String::as_str).collect::<Vec<_>>(),
        }
    }
}
