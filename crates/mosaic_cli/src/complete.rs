//! Completing commands in shells.
//!
//! The script for a shell is small: it asks this program what can come next, with a command that isn't in the help. So
//! completions never differ from what the program understands.

use std::ffi::OsString;

use mosaic_tools::dependencies::Dependencies;
use mosaic_tools::docs::Library;
use mosaic_tools::stage;
use mosaic_tools::{Exit, Failure, Loader, Project, Workspace};

use crate::arguments::{COMMON, Call, Command, Value};
use crate::commands::COMMANDS;
use crate::output::Output;

/// What scripts call, with everything after `mosaic` up to the place of the cursor.
pub const COMMAND: &str = "__complete";

/// The shells that there are scripts for.
pub const SHELLS: &[&str] = &["bash", "zsh", "fish"];

/// What scripts get instead of words when a file or folder fits.
const FILES: &str = "\u{1}files";
const FOLDERS: &str = "\u{1}folders";

/// `mosaic completions <shell>`
pub fn script(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.write(match call.words().as_str() {
        "bash" => include_str!("scripts/mosaic.bash"),
        "zsh" => include_str!("scripts/mosaic.zsh"),
        _ => include_str!("scripts/mosaic.fish"),
    })?;
    Ok(Exit::Fine)
}

/// Writes what can stand in the place of the last word: one on each line, with a description after a tab.
pub fn complete(words: &[OsString], output: &mut Output) -> Result<Exit, Failure> {
    let words: Vec<String> = words
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let mut out = String::new();
    for (word, about) in candidates(COMMANDS, &words) {
        let about = about.replace(['\n', '\t'], " ");
        out.push_str(&word);
        if !about.is_empty() {
            out.push('\t');
            out.push_str(&about);
        }
        out.push('\n');
    }
    output.write(&out)?;
    Ok(Exit::Fine)
}

fn candidates(commands: &'static [Command], words: &[String]) -> Vec<(String, String)> {
    let Some((last, before)) = words.split_last() else {
        return Vec::new();
    };
    let mut command: Option<&Command> = None;
    let mut arguments = 0;
    let mut expected: Option<Value> = None;
    let mut only_arguments = false;
    for word in before {
        let own = command.map_or(&[][..], |command| command.options);
        if expected
            .take()
            .is_some_and(|value| value.takes(word.as_ref()))
        {
            continue;
        }
        if word == "--" && !only_arguments {
            only_arguments = true;
        } else if !only_arguments && word.starts_with('-') && word != "-" {
            let option = own.iter().chain(COMMON).find(|option| {
                word.strip_prefix("--") == Some(option.name)
                    || option
                        .letter
                        .is_some_and(|letter| *word == format!("-{letter}"))
            });
            expected = option.and_then(|option| option.value);
        } else if command.is_none() {
            command = commands.iter().find(|command| command.name == word);
            if command.is_none() {
                return Vec::new();
            }
        } else {
            arguments += 1;
        }
    }
    let own = command.map_or(&[][..], |command| command.options);
    let only = expected.filter(|value| !matches!(value, Value::Maybe(_)));
    let found = if let Some(value) = only {
        // The last of several, with those before it.
        let before = match value {
            Value::Several(..) => last.rfind(',').map_or("", |at| &last[..=at]),
            _ => "",
        };
        let found = values(&value).into_iter();
        found
            .map(|(word, about)| (format!("{before}{word}"), about))
            .collect()
    } else if let Some((option, _)) = last.split_once('=').filter(|_| last.starts_with("--")) {
        let found = own
            .iter()
            .chain(COMMON)
            .find(|o| option.strip_prefix("--") == Some(o.name));
        let values = found
            .and_then(|option| option.value)
            .map_or(Vec::new(), |value| values(&value));
        let values = values
            .into_iter()
            .filter(|(word, _)| !word.starts_with('\u{1}'));
        values
            .map(|(word, about)| (format!("{option}={word}"), about))
            .collect()
    } else if last.starts_with('-') && !only_arguments {
        let options = own.iter().chain(COMMON);
        options
            .map(|o| (format!("--{}", o.name), o.about.to_owned()))
            .collect()
    } else {
        match command {
            None => self::commands(),
            Some(command) => {
                let last = command.arguments.last().filter(|argument| argument.many);
                let argument = command.arguments.get(arguments).or(last);
                let mut found = expected.as_ref().map_or(Vec::new(), values);
                found.extend(argument.map_or(Vec::new(), |argument| values(&argument.value)));
                found
            }
        }
    };
    let fits = |word: &str| {
        word.starts_with('\u{1}') || word.to_lowercase().starts_with(&last.to_lowercase())
    };
    found.into_iter().filter(|(word, _)| fits(word)).collect()
}

fn values(value: &Value) -> Vec<(String, String)> {
    match value {
        Value::Path => vec![(FILES.into(), String::new())],
        Value::Folder => vec![(FOLDERS.into(), String::new())],
        Value::Choice(words) => words
            .iter()
            .map(|word| ((*word).into(), String::new()))
            .collect(),
        Value::Word(_, all) | Value::Several(_, all) => all(),
        Value::PathOr(_, all) => {
            let mut found = all();
            found.push((FILES.into(), String::new()));
            found
        }
        Value::Maybe(word) => vec![((*word).into(), String::new())],
        Value::Each(_) => Vec::new(),
    }
}

/// The package around the current folder, for a key that is pressed: that must not wait for the network, or write a file.
fn here() -> Option<Workspace> {
    let loader = Loader {
        offline: true,
        save_lock: false,
        ..Loader::default()
    };
    Workspace::open_with(".".as_ref(), loader).ok()
}

/// The components of the package around the current folder.
pub fn components() -> Vec<(String, String)> {
    here().map_or(Vec::new(), |workspace| stage::components(&workspace))
}

/// The tests of the package.
pub fn tests() -> Vec<(String, String)> {
    here().map_or(Vec::new(), |workspace| stage::test_names(&workspace))
}

/// The themes that there are.
pub fn themes() -> Vec<(String, String)> {
    let workspace = here().unwrap_or_else(|| Workspace::in_memory(""));
    stage::themes(&workspace)
}

/// Implementations of services that the package has, as `http=FakeHttp`.
pub fn stand_ins() -> Vec<(String, String)> {
    let workspace = here().unwrap_or_else(|| Workspace::in_memory(""));
    stage::stand_ins(&workspace)
}

/// Sizes that are common.
pub fn sizes() -> Vec<(String, String)> {
    let all = [
        ("390x844", "a phone"),
        ("820x1180", "a tablet"),
        ("1280x800", "a window on a desk"),
    ];
    all.map(|(size, about)| (size.into(), about.into())).into()
}

/// The names of all commands.
pub fn commands() -> Vec<(String, String)> {
    let all = COMMANDS.iter();
    all.map(|command| (command.name.into(), command.about.into()))
        .collect()
}

/// All codes of messages.
pub fn codes() -> Vec<(String, String)> {
    let all = mosaic_tools::explain::all();
    all.map(|entry| (entry.code.into(), entry.title.into()))
        .collect()
}

/// The dependencies of the package around the current folder.
pub fn dependencies() -> Vec<(String, String)> {
    let dependencies = Dependencies::of(".".as_ref());
    let names = dependencies.map_or(Vec::new(), |dependencies| dependencies.names());
    names
        .into_iter()
        .map(|name| (name, String::new()))
        .collect()
}

/// The languages with a file in the package around the current folder.
pub fn languages() -> Vec<(String, String)> {
    let known = here().map_or(Vec::new(), |workspace| {
        mosaic_tools::languages::known(&workspace)
    });
    known
        .into_iter()
        .map(|language| (language.tag, language.name))
        .collect()
}

/// All languages that there are.
pub fn all_languages() -> Vec<(String, String)> {
    let all = mosaic_tools::languages::all().into_iter();
    all.map(|language| (language.tag, language.name)).collect()
}

/// All names in the documentation.
pub fn names() -> Vec<(String, String)> {
    let of = |library: Library| {
        let pages = library.pages.iter().flat_map(|page| {
            let docs = &page.declarations[0].docs;
            let docs = mosaic_tools::declarations::first_sentence(docs);
            // `File`, and `markdown.File` because another one has the same name.
            let mut names = vec![page.name.clone(), library.question(page)];
            names.dedup();
            names.into_iter().map(move |name| (name, docs.clone()))
        });
        pages.collect()
    };
    match here() {
        Some(workspace) => of(Library::of(&workspace)),
        None => of(Library::new(&Project::new())),
    }
}
