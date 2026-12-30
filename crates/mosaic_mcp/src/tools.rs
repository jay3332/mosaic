//! What an agent can do. Every tool but `render` is a command of `mosaic` with the same name.
//!
//! The descriptions are in the context of a model from its first word to its last, so each one says only what the model can't
//! guess. What a tool answers says the rest, when it is needed. `tests/client` measures how long they are.

use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_tools::audit::{Outcome, audit as look_at};
use mosaic_tools::docs::Library;
use mosaic_tools::fix::fix as fix_all;
use mosaic_tools::{Answer, Failure, Style, View, Workspace};

use crate::problems;
use crate::project::Project;
use crate::seeing::{self, COMPONENT, DARK, LOCALE, PROPS, SCALE, SIZE, TEST, TEXT_SCALE, WITH};
use crate::skills;

/// How many problems `check` shows, and how many fixes `fix`. Those that come later often go away with the first ones.
pub const LIMIT: usize = 20;

/// How many places `audit` names for a question.
const PLACES: usize = 4;

/// The longest answer in bytes, some 10,000 tokens. Clients put longer ones into a file or refuse them.
pub const ROOM: usize = 32_000;

/// The longest text that a tool takes, in bytes. Looking for something takes longer the more words there are.
const LONGEST: usize = 1000;

/// What a model reads before anything else, if its client shows it.
pub const INSTRUCTIONS: &str = "Mosaic (.mos files) is a language for user interfaces that is newer than what you \
know. Before you write it, read skill://mosaic/SKILL.md, as a skill, as a resource or with `docs`. Look things up with \
`docs` instead of guessing, and call `check` after each edit.";

/// Something that a model can call.
pub struct Tool {
    pub name: &'static str,
    about: &'static str,
    parameters: &'static [Parameter],
    /// Parameters that it takes too, without a word about them in its description, which each conversation pays for.
    silent: &'static [Parameter],
    /// Whether it leaves all files as they are. Clients ask a person less often then.
    only_reads: bool,
    run: fn(&mut Project, &Arguments) -> Result<Blocks, Failure>,
}

/// What a tool answers: blocks in the form of the protocol.
pub type Blocks = Vec<Json>;

pub struct Parameter {
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    pub needed: bool,
}

impl Parameter {
    /// The same without its description, for a tool that points to another one.
    const fn bare(self) -> Self {
        Self { about: "", ..self }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    /// A number that doesn't have to be whole.
    Decimal,
    Flag,
    /// A flag that can also be `both`.
    Dark,
    /// An object, or the text of one, which some models write.
    Object,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Text | Self::Dark => "string",
            Self::Number => "integer",
            Self::Decimal => "number",
            Self::Flag => "boolean",
            Self::Object => "object",
        }
    }

    fn fits(self, value: &Json) -> bool {
        match self {
            Self::Text => value.as_str().is_some(),
            Self::Number => value.as_i64().is_some_and(|number| number > 0),
            Self::Decimal => value.as_f64().is_some(),
            Self::Flag => value.as_bool().is_some(),
            Self::Dark => {
                let words = ["true", "false", "both"];
                Self::Flag.fits(value) || value.as_str().is_some_and(|word| words.contains(&word))
            }
            Self::Object => matches!(value, Json::Obj(_) | Json::Str(_)),
        }
    }
}

const COMPONENT_ONLY: Parameter = Parameter {
    name: "component",
    about: "Only this one, with everything",
    kind: Kind::Text,
    needed: false,
};

const PATH: Parameter = Parameter {
    name: "path",
    about: "File or package. Default: the whole project",
    kind: Kind::Text,
    needed: false,
};

/// All tools, in the order of the work.
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "docs",
        about: "Shows how something in the language, the library or the project is used. Takes a name (`Button`, \
                `List.sorted`, `match`, `color.accent`), several with commas, or words for what it should do \
                (`pick a date`). `tokens` lists colors, spaces and fonts.",
        parameters: &[Parameter {
            name: "words",
            about: "Default: an overview of all names",
            kind: Kind::Text,
            needed: false,
        }],
        silent: &[],
        only_reads: true,
        run: docs,
    },
    Tool {
        name: "outline",
        about: "Lists what the project declares: components with properties and events, services, types, functions.",
        parameters: &[PATH],
        silent: &[],
        only_reads: true,
        run: outline,
    },
    Tool {
        name: "check",
        about: "Finds mistakes, and says how to fix them.",
        parameters: &[
            PATH,
            Parameter {
                name: "limit",
                about: "How many to show. Default: 20",
                kind: Kind::Number,
                needed: false,
            },
        ],
        silent: &[],
        only_reads: true,
        run: check,
    },
    Tool {
        name: "fix",
        about: "Writes missing imports and makes every other fix that `check` marks `fix`, then checks again.",
        parameters: &[
            PATH,
            Parameter {
                name: "all",
                about: "Also those marked `maybe`. They are guesses, so look at them afterwards",
                kind: Kind::Flag,
                needed: false,
            },
        ],
        silent: &[],
        only_reads: false,
        run: fix,
    },
    Tool {
        name: "tree",
        about: "Runs the app or a component without a window, and shows as text what is on the screen: each view with its place, \
                size and words, and problems such as low contrast. Answers most questions about layout.",
        parameters: &[PATH, COMPONENT, TEST, SIZE, DARK, PROPS],
        silent: &[WITH, LOCALE, TEXT_SCALE],
        only_reads: true,
        run: seeing::tree,
    },
    Tool {
        name: "render",
        about: "Shows the same as a picture, to see whether it looks good. Takes what `tree` takes.",
        parameters: &[
            PATH.bare(),
            COMPONENT.bare(),
            TEST.bare(),
            SIZE.bare(),
            DARK.bare(),
            SCALE,
            PROPS.bare(),
            WITH,
            LOCALE,
            TEXT_SCALE,
        ],
        silent: &[],
        only_reads: true,
        run: seeing::render,
    },
    Tool {
        name: "why",
        about: "Says why a view looks as it does: everything that is said about a property, the strongest first, with places, and for \
                `width` and `height` the steps of the layout.",
        parameters: &[
            PATH.bare(),
            COMPONENT.bare(),
            seeing::VIEW,
            seeing::PROPERTY,
            seeing::AFTER,
            seeing::UPDATES,
            SIZE.bare(),
            PROPS.bare(),
        ],
        silent: &[DARK, WITH, LOCALE, TEXT_SCALE],
        only_reads: true,
        run: seeing::why,
    },
    Tool {
        name: "diff",
        about: "Says what behaves differently since a commit, by running both versions: looks, what people can do, properties and events, \
                specs. First what changed by accident.",
        parameters: &[PATH.bare(), COMPONENT_ONLY, seeing::SINCE],
        silent: &[],
        only_reads: true,
        run: seeing::diff,
    },
    Tool {
        name: "audit",
        about: "Tries the whole program against WCAG: what breaks a criterion, with places, and the questions that only a person can \
                answer.",
        parameters: &[PATH.bare()],
        silent: &[],
        only_reads: true,
        run: audit,
    },
    Tool {
        name: "explain",
        about: "Explains a code from `check`, with a wrong and a right example.",
        parameters: &[Parameter {
            name: "code",
            about: "Such as `type.mismatch`",
            kind: Kind::Text,
            needed: true,
        }],
        silent: &[],
        only_reads: true,
        run: explain,
    },
    Tool {
        name: "icons",
        about: "Finds icons by what they show or mean.",
        parameters: &[Parameter {
            name: "words",
            about: "",
            kind: Kind::Text,
            needed: true,
        }],
        silent: &[],
        only_reads: true,
        run: icons,
    },
];

impl Tool {
    /// The description for clients.
    pub fn json(&self) -> Json {
        let properties = self.parameters.iter().map(|parameter| {
            let mut fields = vec![("type".to_owned(), Json::from(parameter.kind.name()))];
            if !parameter.about.is_empty() {
                fields.push(("description".into(), parameter.about.into()));
            }
            (parameter.name.to_owned(), Json::Obj(fields))
        });
        let mut schema =
            obj! { "type" => "object", "properties" => Json::Obj(properties.collect()) };
        let needed = self.parameters.iter().filter(|parameter| parameter.needed);
        let needed: Vec<&str> = needed.map(|parameter| parameter.name).collect();
        if let Json::Obj(fields) = &mut schema
            && !needed.is_empty()
        {
            fields.push(("required".into(), needed.into()));
        }
        let hints = if self.only_reads {
            obj! { "readOnlyHint" => true, "openWorldHint" => false }
        } else {
            obj! { "destructiveHint" => false, "idempotentHint" => true, "openWorldHint" => false }
        };
        obj! {
            "name" => self.name,
            "description" => self.about,
            "inputSchema" => schema,
            "annotations" => hints,
        }
    }

    /// Does it. What goes wrong is a result, too, because the model that reads it can do something about it.
    pub fn call(&self, project: &mut Project, arguments: &Json) -> Json {
        let answer = self.read(arguments);
        let answer = answer.and_then(|arguments| (self.run)(project, &arguments));
        match answer {
            Ok(blocks) => obj! { "content" => Json::Arr(blocks) },
            Err(failure) => {
                let mut message = failure.message;
                for hint in &failure.hints {
                    message.push('\n');
                    message.push_str(hint);
                }
                obj! { "content" => Json::Arr(text(&message)), "isError" => true }
            }
        }
    }

    /// Checks arguments. A wrong one is named instead of being left out: whoever asks for `limits` wants something else than
    /// what comes without it.
    fn read(&self, given: &Json) -> Result<Arguments, Failure> {
        let given = match given {
            Json::Obj(given) => &given[..],
            Json::Null => &[],
            _ => return Err(Failure::usage("`arguments` has to be an object")),
        };
        let mut known = Vec::new();
        for (name, value) in given {
            let mut all = self.parameters.iter().chain(self.silent);
            let names = all.clone().map(|parameter| parameter.name);
            let Some(parameter) = all.find(|p| p.name == name) else {
                let failure = Failure::usage(format!("`{}` has no parameter `{name}`", self.name));
                let all: Vec<String> = names.clone().map(|name| format!("`{name}`")).collect();
                return Err(match closest(name, names) {
                    Some(close) => failure.hint(format!("Is it `{close}`?")),
                    None => failure.hint(format!("It takes {}.", all.join(" and "))),
                });
            };
            // Many clients write down what they leave out.
            if *value == Json::Null {
                continue;
            }
            if !parameter.kind.fits(value) {
                let kind = match parameter.kind {
                    Kind::Text => "a text",
                    Kind::Number => "a whole number above 0",
                    Kind::Decimal => "a number",
                    Kind::Flag => "`true` or `false`",
                    Kind::Dark => "`true`, `false` or `both`",
                    Kind::Object => "an object",
                };
                return Err(Failure::usage(format!("`{name}` has to be {kind}")));
            }
            let is_long = value.as_str().is_some_and(|text| text.len() > LONGEST);
            if is_long && parameter.kind != Kind::Object {
                let message = format!("`{name}` can have {LONGEST} letters at most");
                return Err(Failure::usage(message));
            }
            known.push((parameter.name, value.clone()));
        }
        let arguments = Arguments(known);
        let mut needed = self.parameters.iter().filter(|parameter| parameter.needed);
        match needed.find(|parameter| arguments.text(parameter.name).is_none()) {
            Some(missing) => Err(Failure::usage(format!(
                "`{}` needs `{}`",
                self.name, missing.name
            ))),
            None => Ok(arguments),
        }
    }
}

/// What a tool was called with, checked.
pub struct Arguments(Vec<(&'static str, Json)>);

impl Arguments {
    pub fn get(&self, name: &str) -> Option<&Json> {
        let found = self.0.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| value)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }
}

/// A text as an answer, which ends where there is no more room.
pub fn text(text: &str) -> Blocks {
    let mut text = text.trim_end().to_owned();
    if text.len() > ROOM {
        // The last line that ends before.
        let end = text.as_bytes()[..ROOM]
            .iter()
            .rposition(|byte| *byte == b'\n');
        let rest = text.split_off(end.unwrap_or_else(|| {
            let mut ends = (0..=ROOM).rev();
            ends.find(|at| text.is_char_boundary(*at)).unwrap_or(0)
        }));
        let count = rest.trim_start().lines().count();
        text.push_str(&format!(
            "\n… {count} more lines. Ask for less, such as one file or component."
        ));
    }
    vec![obj! { "type" => "text", "text" => text }]
}

/// The form that people get, without colors and without a frame of a terminal.
fn answer(answer: &dyn Answer) -> Result<Blocks, Failure> {
    Ok(text(&answer.text(Style::default())))
}

fn docs(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let words = arguments.text("words").unwrap_or_default().trim();
    if let Some(guide) = skills::guide(words)? {
        return answer(&guide);
    }
    // Without a package, or with several, the library is all there is.
    match project.ask(None) {
        Ok(asked) => several(&Library::of(asked.workspace), words),
        Err(_) => several(&Library::new(&mosaic_tools::Project::new()), words),
    }
}

/// Everything about each name in a list, so that a model needs one step for all that a screen is made of.
fn several(library: &Library, words: &str) -> Result<Blocks, Failure> {
    let names: Vec<&str> = words
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if names.len() < 2 {
        return answer(&library.answer(words)?);
    }
    let pages = names.iter().map(|name| match library.answer(name) {
        Ok(docs) => docs.text(Style::default()),
        Err(failure) => failure.text(Style::default()),
    });
    Ok(text(&pages.collect::<Vec<_>>().join("\n")))
}

fn outline(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let asked = project.ask(arguments.text("path"))?;
    answer(&mosaic_tools::outline::outline(asked.workspace, asked.file))
}

fn check(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let asked = project.ask(arguments.text("path"))?;
    let limit = arguments.get("limit").and_then(Json::as_i64);
    let view = View {
        limit: limit.map_or(LIMIT, |limit| limit as usize),
        first: asked.file,
    };
    Ok(text(&problems::text(&asked.workspace.report(view))))
}

fn fix(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let path = arguments.text("path");
    let asked = project.ask(path)?;
    let all = arguments
        .get("all")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    let fixes = fix_all(asked.workspace, all)?;
    let mut out = String::new();
    for fix in fixes.applied.iter().take(LIMIT) {
        out.push_str(&format!(
            "fixed {}:{} {}: {}\n",
            fix.file, fix.line, fix.code, fix.title
        ));
    }
    if fixes.applied.len() > LIMIT {
        out.push_str(&format!("and {} more\n", fixes.applied.len() - LIMIT));
    }
    if fixes.applied.is_empty() {
        out.push_str("nothing has a certain fix\n");
    }
    // Numbers of files can be others now.
    let asked = project.ask(path)?;
    let view = View {
        limit: LIMIT,
        first: asked.file,
    };
    out.push_str(&problems::text(&asked.workspace.report(view)));
    Ok(text(&out))
}

fn audit(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let asked = project.ask(arguments.text("path"))?;
    let workspace: &Workspace = asked.workspace;
    // What people have answered already is left out. Whether the file is ours doesn't matter where nothing is written.
    let page = mosaic_tools::audit::place(workspace);
    let page = page.filter(|page| page.symlink_metadata().is_ok_and(|file| file.is_file()));
    let given = page.and_then(|page| std::fs::read_to_string(page).ok());
    let known = look_at(workspace, &given.unwrap_or_default(), false);
    let known = known.map_err(|refusal| seeing::refused(refusal, workspace))?;
    let mut out = known.overview(Style::default());
    if known.is_cut() {
        out.push_str("\n`mosaic audit --json` has all places of what failed\n");
    }
    if known.count(Outcome::Open) > 0 {
        out.push_str("\nFor a person:");
    }
    for row in &known.rows {
        let Some(asked) = (row.question.as_ref()).filter(|_| row.outcome == Outcome::Open) else {
            continue;
        };
        out.push_str(&format!("\n{} {}", row.criterion.number, asked.ask));
        let places = asked.places.iter().take(PLACES);
        let places: Vec<String> = places.map(|at| workspace.sources().locate(*at)).collect();
        if !places.is_empty() {
            let more = asked.places.len() - places.len();
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            out.push_str(&format!(" At {}{more}", places.join(", ")));
        }
    }
    Ok(text(&out))
}

fn explain(_: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let code = arguments.text("code").unwrap_or_default();
    answer(&mosaic_tools::explain::explain(code)?)
}

fn icons(_: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let words = arguments.text("words").unwrap_or_default();
    answer(&mosaic_tools::icons::icons(
        &mosaic_tools::Project::new(),
        words,
    )?)
}
