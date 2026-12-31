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
pub const NAMES: &[&str] = &[
    "app",
    "bare",
    "phone",
    "dashboard",
    "site",
    "terminal",
    "tool",
    "game",
    "library",
];

/// Files that a package starts with. In texts, `__name__` is the name of the package, `__Name__` that of its app, and `__title__`
/// the one for people.
struct Template {
    /// What it makes.
    about: &'static str,
    /// The command that shows what it is.
    next: &'static str,
    files: &'static [(&'static str, &'static str)],
}

const MANIFEST: (&str, &str) = (
    "mosaic.toml",
    "name = \"__name__\"\nversion = \"0.1.0\"\nedition = \"2027\"\n",
);

/// What is made anew each time. `audit.md` isn't here, because people write their answers into it.
const IGNORED: (&str, &str) = (".gitignore", "/dist/\n/audit.json\n");

fn template(name: &str) -> Option<Template> {
    let (about, next, files): (_, _, &[_]) = match name {
        "app" => (
            "an app",
            "mosaic run",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/app.mos")),
            ],
        ),
        "bare" => (
            "an app from plain views",
            "mosaic run",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/bare.mos")),
            ],
        ),
        "phone" => (
            "an app for phones",
            "mosaic run",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/phone/main.mos")),
                (
                    "src/account.mos",
                    include_str!("../templates/phone/account.mos"),
                ),
            ],
        ),
        "dashboard" => (
            "a dashboard",
            "mosaic run",
            &[
                MANIFEST,
                (
                    "src/main.mos",
                    include_str!("../templates/dashboard/main.mos"),
                ),
                (
                    "src/sales.mos",
                    include_str!("../templates/dashboard/sales.mos"),
                ),
            ],
        ),
        "site" => (
            "a site",
            "mosaic run",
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
            "mosaic run",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/terminal.mos")),
            ],
        ),
        "tool" => (
            "a program for the command line",
            "mosaic run -- --help",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/tool.mos")),
            ],
        ),
        "game" => (
            "a game",
            "mosaic run",
            &[
                MANIFEST,
                ("src/main.mos", include_str!("../templates/game.mos")),
            ],
        ),
        "library" => (
            "a library",
            // There is nothing to run.
            "mosaic check --watch",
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
    Some(Template { about, next, files })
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
    /// The command to go on with, in the folder.
    pub next: &'static str,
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
    let own = place.file_name().unwrap_or_default().to_string_lossy();
    let name = name_of(&own);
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
    let (app, title) = (app_of(&name, &template), title_of(&own, &name));
    let fill = |text: &str| {
        text.replace("__name__", &name)
            .replace("__Name__", &app)
            .replace("__title__", &title)
    };
    let mut files = Vec::new();
    for (path, text) in template.files.iter().chain([&IGNORED]) {
        let file = place.join(path);
        // Where the repository was made first, it can have one.
        if *path == IGNORED.0 && file.exists() {
            continue;
        }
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
        next: template.next,
    })
}

/// A name that a package can have: `Mina's garden!` gives `minas_garden`.
fn name_of(folder: &str) -> String {
    let mut name = String::new();
    for c in folder.chars() {
        let letter = c.to_lowercase().next().unwrap_or(c);
        match letter {
            'a'..='z' | '0'..='9' => name.push(letter),
            // The second one is a mark that some systems keep apart from its letter.
            '\'' | '’' | '\u{300}'..='\u{36f}' => {}
            _ => match plain(letter) {
                "" if !name.is_empty() && !name.ends_with('_') => name.push('_'),
                plain => name.push_str(plain),
            },
        }
    }
    let mut name = name.trim_end_matches('_').to_owned();
    if name.is_empty() {
        name = "app".into();
    }
    // Nothing in a program begins with a digit.
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "app_");
    }
    // Others have to be able to write it in an import, where `std` is the standard library.
    let is_std = name == "std";
    if is_std
        || mosaic_syntax::lex(FileId::default(), &name).tokens[0]
            .kind
            .is_keyword()
    {
        name.push_str("_app");
    }
    name
}

/// How a small letter is written without its marks. Empty for everything else.
fn plain(letter: char) -> &'static str {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => "",
    }
}

/// The name of the app: `my_garden` as `MyGarden`. An app has the names of components, so it can't have one that its own program
/// uses for something else.
fn app_of(name: &str, template: &Template) -> String {
    let name = in_capitals(name);
    let is_used = |name: &str| {
        template.files.iter().any(|(_, text)| {
            let tokens = mosaic_syntax::lex(FileId::default(), text).tokens;
            let mut words = tokens.iter().map(|token| token.span);
            words.any(|word| text.get(word.start as usize..word.end as usize) == Some(name))
        })
    };
    if !is_used(&name) {
        name
    } else if name.ends_with("App") {
        format!("My{name}")
    } else {
        format!("{name}App")
    }
}

/// `my_garden` as `MyGarden`.
fn in_capitals(name: &str) -> String {
    let mut out = String::new();
    for word in name.split('_') {
        let mut letters = word.chars();
        out.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

/// What people read: the name of the folder as a sentence, without what means something in a text of a program.
fn title_of(folder: &str, name: &str) -> String {
    let is_kept = |c: char| {
        c.is_alphanumeric() || "'’!?&+,.()".contains(c) || matches!(c, '\u{300}'..='\u{36f}')
    };
    let words = folder.replace(|c| !is_kept(c), " ");
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = match words.contains(char::is_alphanumeric) {
        true => words,
        false => name.replace('_', " "),
    };
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.as_str().chars()).collect()
}

/// What each file is for.
fn purpose(path: &str) -> &'static str {
    match path {
        "mosaic.toml" => "name, version and dependencies",
        ".gitignore" => "what is made anew each time",
        "src/main.mos" => "the program, start here",
        "src/account.mos" => "who is signed in, and what asks your server",
        "src/articles.mos" => "what the site tells",
        "src/sales.mos" => "the numbers that it shows",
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
        out.push_str(&format!("  {}\n", style.name(self.next)));
        out
    }

    fn json(&self) -> Json {
        obj! {
            "ok" => true,
            "name" => self.name.as_str(),
            "folder" => self.folder.to_string_lossy().into_owned(),
            "files" => self.files.iter().map(String::as_str).collect::<Vec<_>>(),
            "next" => self.next,
        }
    }
}
