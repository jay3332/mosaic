//! Reading what stands after `mosaic`: a command, its options and what it is about.
//!
//! Commands are described as data in [`crate::commands`]. The same description makes the help and the completions of
//! shells, so all three always agree.

#[cfg(test)]
mod tests;

use std::ffi::{OsStr, OsString};
use std::iter::Peekable;
use std::path::PathBuf;

use mosaic_base::diagnostic::closest;
use mosaic_base::source::is_code;
use mosaic_tools::{Color, Exit, Failure};

use crate::output::Output;

/// Something that `mosaic` can do.
#[derive(Debug)]
pub struct Command {
    /// The word after `mosaic`.
    pub name: &'static str,
    /// What it does, as one short sentence without a period.
    pub about: &'static str,
    /// More about it, for its own help. May be empty.
    pub details: &'static str,
    /// What can stand after it.
    pub arguments: &'static [Argument],
    /// Its options. Those of [`COMMON`] are there for all.
    pub options: &'static [Opt],
    /// A command that somebody would really type.
    pub example: &'static str,
    /// What it does.
    pub run: fn(&Call, &mut Output) -> Result<Exit, Failure>,
}

/// Something after a command that isn't an option.
#[derive(Debug)]
pub struct Argument {
    /// `path`
    pub name: &'static str,
    /// What it means.
    pub about: &'static str,
    /// What can be there.
    pub value: Value,
    /// Whether the command makes sense without it.
    pub needed: bool,
    /// Whether there can be several.
    pub many: bool,
}

/// An option. All start with `--`, and one that is used every day can have a letter.
#[derive(Clone, Copy, Debug)]
pub struct Opt {
    /// The name, without `--`.
    pub name: &'static str,
    /// A letter for the short form.
    pub letter: Option<char>,
    /// What it does.
    pub about: &'static str,
    /// What follows it, if anything.
    pub value: Option<Value>,
}

/// What can be given.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    /// A file or folder that is there, or `-`.
    Path,
    /// A new or old folder.
    Folder,
    /// One of these words.
    Choice(&'static [&'static str]),
    /// Anything, with a name for the help. The function gives what fits to what has been typed, for completions.
    Word(&'static str, fn() -> Vec<(String, String)>),
    /// The same, or a file or folder.
    PathOr(&'static str, fn() -> Vec<(String, String)>),
    /// The same as a word, but there can be several with commas in between, and an option that is there twice has both.
    Several(&'static str, fn() -> Vec<(String, String)>),
    /// The same as a word, but an option that is there several times has all of them, each by itself.
    Each(&'static str),
    /// This word, or nothing.
    Maybe(&'static str),
}

impl Value {
    /// `path`, `app|site`: what the help shows.
    pub fn describe(&self) -> String {
        match self {
            Self::Path => "path".into(),
            Self::Folder => "folder".into(),
            Self::Choice(words) => words.join("|"),
            Self::Word(name, _)
            | Self::PathOr(name, _)
            | Self::Several(name, _)
            | Self::Each(name)
            | Self::Maybe(name) => (*name).into(),
        }
    }

    /// Whether an option takes the word after it.
    pub fn takes(&self, word: &OsStr) -> bool {
        !matches!(self, Self::Maybe(only) if word != *only)
    }
}

/// Options that every command has.
pub const COMMON: &[Opt] = &[
    Opt {
        name: "json",
        letter: None,
        about: "Answers with one JSON value, for programs",
        value: None,
    },
    Opt {
        name: "color",
        letter: None,
        about: "When to use colors. `auto` is on terminals that want them",
        value: Some(Value::Choice(&["auto", "always", "never"])),
    },
    Opt {
        name: "quiet",
        letter: Some('q'),
        about: "Doesn't show what is being done, nor how long each step took",
        value: None,
    },
    Opt {
        name: "help",
        letter: Some('h'),
        about: "Shows how a command is used",
        value: None,
    },
    Opt {
        name: "version",
        letter: Some('V'),
        about: "Shows the version",
        value: None,
    },
];

/// The command that hands on what stands after `--` to the program that it runs.
const HANDS_ON: &str = "run";

/// Words that other programs use for a command.
const OTHER_NAMES: &[(&str, &str)] = &[
    ("completion", "completions"),
    ("create", "new"),
    ("dev", "run"),
    ("doc", "docs"),
    ("documentation", "docs"),
    ("find", "docs"),
    ("format", "fmt"),
    ("i18n", "languages"),
    ("icon", "icons"),
    ("info", "doctor"),
    ("init", "new"),
    ("inspect", "tree"),
    ("install", "add"),
    ("lint", "check"),
    ("locales", "languages"),
    ("ls", "outline"),
    ("open", "run"),
    ("outdated", "update"),
    ("preview", "run"),
    ("rm", "remove"),
    ("screenshot", "render"),
    ("serve", "run"),
    ("snapshot", "tree"),
    ("start", "run"),
    ("symbols", "outline"),
    ("translate", "languages"),
    ("translations", "languages"),
    ("typecheck", "check"),
    ("uninstall", "remove"),
    ("upgrade", "update"),
    ("verify", "check"),
    ("watch", "run"),
];

/// Words that other programs have a command for and this one doesn't, each with what helps instead.
const MISSING: &[(&str, &str)] = &[
    (
        "publish",
        "A package is published as a Git repository with a tag such as `v1.0.0`. Others add it with `mosaic add`.",
    ),
    ("version", "`mosaic --version` shows it."),
];

/// A command with everything that was given to it.
#[derive(Debug)]
pub struct Call {
    /// What to do. `None` if nothing was named.
    pub command: Option<&'static Command>,
    /// Whether the answer is for programs.
    pub json: bool,
    /// When to use colors.
    pub color: Color,
    /// `--quiet`
    pub quiet: bool,
    /// `--help`
    pub help: bool,
    /// `--version`
    pub version: bool,
    options: Vec<(&'static str, Option<OsString>)>,
    arguments: Vec<OsString>,
    /// What is for the program that `mosaic run` runs.
    for_program: Vec<OsString>,
}

impl Call {
    /// Reads the words after `mosaic`.
    pub fn read(
        commands: &'static [Command],
        words: impl IntoIterator<Item = OsString>,
    ) -> Result<Self, Failure> {
        let mut call = Self {
            command: None,
            json: false,
            color: Color::Auto,
            quiet: false,
            help: false,
            version: false,
            options: Vec::new(),
            arguments: Vec::new(),
            for_program: Vec::new(),
        };
        let mut words = words.into_iter().peekable();
        let mut only_arguments = false;
        while let Some(word) = words.next() {
            let text = word.to_str().unwrap_or_default();
            if only_arguments || !text.starts_with('-') || text == "-" {
                match call.command {
                    Some(_) => call.arguments.push(word),
                    None => call.command = Some(command(commands, &word)?),
                }
            } else if text == "--" {
                if call.command.is_some_and(|command| command.name == HANDS_ON) {
                    call.for_program.extend(words);
                    break;
                }
                only_arguments = true;
            } else {
                call.option(commands, text, &mut words)?;
            }
        }
        if !call.help && !call.version {
            call.count_arguments()?;
        }
        Ok(call)
    }

    fn option(
        &mut self,
        commands: &'static [Command],
        text: &str,
        words: &mut Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<(), Failure> {
        let (name, given) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        let own = self.command.map_or(&[][..], |command| command.options);
        let mut all = own.iter().chain(COMMON);
        let found = all.find(|option| match name.strip_prefix("--") {
            Some(name) => option.name == name,
            None => {
                let letter = option.letter;
                letter.is_some_and(|letter| {
                    name.strip_prefix('-') == Some(letter.encode_utf8(&mut [0; 4]))
                })
            }
        });
        let Some(option) = found else {
            return Err(self.unknown_option(commands, name));
        };
        let value = match (&option.value, given) {
            (None, None) => None,
            (None, Some(_)) => {
                let message = format!("`--{}` takes no value", option.name);
                return Err(
                    Failure::usage(message).hint(format!("Write only `--{}`.", option.name))
                );
            }
            (Some(Value::Maybe(only)), Some(given)) if given != *only => {
                return Err(not_among(
                    &format!("`--{}`", option.name),
                    given.as_ref(),
                    &[only],
                ));
            }
            (Some(_), Some(given)) => Some(OsString::from(given)),
            (Some(Value::Maybe(only)), None) => words.next_if(|word| word == only),
            (Some(kind), None) => match words.next() {
                Some(next) => Some(next),
                None => {
                    let message = format!("`--{}` needs a value", option.name);
                    let form = format!("`--{} <{}>`", option.name, kind.describe());
                    return Err(Failure::usage(message).hint(format!("Write {form}.")));
                }
            },
        };
        if let (Some(Value::Choice(choices)), Some(value)) = (&option.value, &value)
            && !choices.iter().any(|choice| value == choice)
        {
            let what = format!("`--{}`", option.name);
            return Err(not_among(&what, value, choices));
        }
        match option.name {
            "json" => self.json = true,
            "quiet" => self.quiet = true,
            "help" => self.help = true,
            "version" => self.version = true,
            "color" => {
                self.color = match value.as_deref().and_then(OsStr::to_str) {
                    Some("always") => Color::Always,
                    Some("never") => Color::Never,
                    _ => Color::Auto,
                };
            }
            name => {
                let mut value = value;
                if let Some(Value::Several(..)) = option.value
                    && let Some((_, Some(before))) =
                        self.options.iter().find(|(known, _)| *known == name)
                    && let Some(more) = &mut value
                {
                    let mut all = before.clone();
                    all.push(",");
                    all.push(&more);
                    *more = all;
                }
                if !matches!(option.value, Some(Value::Each(_))) {
                    self.options.retain(|(known, _)| *known != name);
                }
                self.options.push((name, value));
            }
        }
        Ok(())
    }

    fn unknown_option(&self, commands: &'static [Command], given: &str) -> Failure {
        let bare = given.trim_start_matches('-');
        let own = self.command.map_or(&[][..], |command| command.options);
        let names: Vec<&str> = own.iter().chain(COMMON).map(|option| option.name).collect();
        let failure = Failure::usage(match self.command {
            Some(command) => format!("`mosaic {}` has no option `{given}`", command.name),
            None => format!("there is no option `{given}`"),
        });
        // `-watch` is right but for a line, and `-v` but for its size.
        let mut all = own.iter().chain(COMMON);
        let alike = all.find(|option| {
            let letter = option.letter.map(|letter| letter.to_string());
            option.name == bare || letter.is_some_and(|letter| letter.eq_ignore_ascii_case(bare))
        });
        let close = alike.map(|option| option.name);
        if let Some(close) = close.or_else(|| closest(bare, names.iter().copied())) {
            return failure.hint(format!("Is it `--{close}`?"));
        }
        let mut others = commands
            .iter()
            .filter(|command| command.options.iter().any(|option| option.name == bare));
        match (self.command, others.next()) {
            (None, Some(other)) => failure.hint(format!(
                "Options stand after the command: `mosaic {} --{bare}`.",
                other.name
            )),
            (Some(command), _)
                if bare == "component"
                    && command
                        .arguments
                        .iter()
                        .any(|argument| argument.about.contains(".mos:Component")) =>
            {
                failure.hint("A component stands after its file: `app.mos:Hero`.")
            }
            (Some(command), _) => {
                failure.hint(format!("`mosaic help {}` shows its options.", command.name))
            }
            (None, None) => failure.hint("`mosaic help` shows what there is."),
        }
    }

    fn count_arguments(&self) -> Result<(), Failure> {
        let Some(command) = self.command else {
            return Ok(());
        };
        let mut needed = command.arguments.iter().filter(|argument| argument.needed);
        if let Some(missing) = needed.nth(self.arguments.len()) {
            return Err(Failure::usage(format!(
                "`mosaic {}` needs {} <{}>",
                command.name,
                article(missing.name),
                missing.name
            ))
            .hint(format!("For example: `{}`.", command.example)));
        }
        let takes_many = command.arguments.iter().any(|argument| argument.many);
        if self.arguments.len() > command.arguments.len() && !takes_many {
            let extra = self.arguments[command.arguments.len()].to_string_lossy();
            let failure = Failure::usage(match command.arguments.len() {
                0 => format!(
                    "`mosaic {}` takes nothing after it, but there is `{extra}`",
                    command.name
                ),
                _ => format!(
                    "there is one thing too many for `mosaic {}`: `{extra}`",
                    command.name
                ),
            });
            let has_space = self.arguments.iter().any(|argument| {
                let path = argument.to_string_lossy();
                !path.contains('/')
                    && command
                        .arguments
                        .iter()
                        .any(|a| matches!(a.value, Value::Path | Value::Folder))
            });
            return Err(if has_space && command.arguments.len() == 1 {
                failure.hint("A path with a space needs quotes: `\"my folder\"`.")
            } else {
                failure.hint(format!("For example: `{}`.", command.example))
            });
        }
        for (argument, given) in command.arguments.iter().zip(&self.arguments) {
            if let Value::Choice(choices) = argument.value
                && !choices.iter().any(|choice| given == choice)
            {
                return Err(not_among(&format!("<{}>", argument.name), given, choices));
            }
        }
        Ok(())
    }

    /// Whether an option was given.
    pub fn has(&self, option: &str) -> bool {
        self.options.iter().any(|(name, _)| *name == option)
    }

    /// The value of an option as text.
    pub fn value(&self, option: &str) -> Option<String> {
        let (_, value) = self.options.iter().find(|(name, _)| *name == option)?;
        value
            .as_ref()
            .map(|value| value.to_string_lossy().into_owned())
    }

    /// All options that were given, with their values as text, which are empty for those that have none.
    pub fn options(&self) -> impl Iterator<Item = (&'static str, String)> {
        let text = |value: &Option<OsString>| {
            value
                .as_ref()
                .map_or(String::new(), |v| v.to_string_lossy().into_owned())
        };
        self.options
            .iter()
            .map(move |(name, value)| (*name, text(value)))
    }

    /// The first argument as a path, or the current folder.
    pub fn path(&self) -> PathBuf {
        self.arguments.first().map_or(".".into(), PathBuf::from)
    }

    /// All arguments as paths.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.arguments.iter().map(PathBuf::from).collect()
    }

    /// All arguments as text.
    pub fn names(&self) -> Vec<String> {
        let words = self.arguments.iter().map(|word| word.to_string_lossy());
        words.map(std::borrow::Cow::into_owned).collect()
    }

    /// What stands after `--` for the program that is run.
    pub fn for_program(&self) -> Vec<String> {
        let words = self.for_program.iter().map(|word| word.to_string_lossy());
        words.map(std::borrow::Cow::into_owned).collect()
    }

    /// All arguments as one text with spaces between them.
    pub fn words(&self) -> String {
        self.names().join(" ")
    }
}

/// Finds a command by its name.
pub fn command(commands: &'static [Command], name: &OsStr) -> Result<&'static Command, Failure> {
    let text = name.to_string_lossy();
    if let Some(found) = commands.iter().find(|command| command.name == text) {
        return Ok(found);
    }
    let failure = Failure::usage(format!("there is no command `{text}`"));
    if let Some((_, instead)) = MISSING.iter().find(|(name, _)| *name == text) {
        return Err(failure.hint(*instead));
    }
    let other = OTHER_NAMES.iter().find(|(name, _)| *name == text);
    let close = closest(&text, commands.iter().map(|command| command.name));
    let known = |name: &&str| commands.iter().any(|command| command.name == *name);
    if let Some(name) = other.map(|(_, name)| *name).filter(known).or(close) {
        return Err(failure.hint(format!("Is it `mosaic {name}`?")));
    }
    if is_code(&text) || PathBuf::from(name).is_dir() {
        return Err(failure.hint(format!(
            "`mosaic run {text}` runs it, and `mosaic check {text}` finds what is wrong with it."
        )));
    }
    Err(failure.hint("`mosaic help` shows what there is."))
}

/// Something that isn't one of the words that are possible.
fn not_among(what: &str, given: &OsStr, choices: &[&str]) -> Failure {
    let given = given.to_string_lossy();
    let failure = Failure::usage(format!("{what} can't be `{given}`"));
    let all: Vec<String> = choices.iter().map(|choice| format!("`{choice}`")).collect();
    match closest(&given, choices.iter().copied()) {
        Some(close) => failure.hint(format!("Is it `{close}`? There are {}.", all.join(", "))),
        None if all.len() == 1 => failure.hint(format!("There is only {}.", all[0])),
        None => failure.hint(format!("There are {}.", all.join(", "))),
    }
}

fn article(word: &str) -> &'static str {
    match word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        _ if word.ends_with('s') => "some",
        true => "an",
        false => "a",
    }
}
