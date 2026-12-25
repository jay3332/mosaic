//! `mosaic help`, `--help` and `--version`, from the descriptions of the commands.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_tools::style::{prose, table};
use mosaic_tools::{Answer, Style};

use crate::arguments::{Argument, COMMON, Command, Opt, Value};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version of this program.
pub struct Version;

impl Answer for Version {
    fn text(&self, _: Style) -> String {
        format!("mosaic {VERSION}\n")
    }

    fn json(&self) -> Json {
        obj! { "ok" => true, "version" => VERSION }
    }
}

/// All commands, each with an example.
pub struct Overview(pub &'static [Command]);

impl Answer for Overview {
    fn text(&self, style: Style) -> String {
        let mut out = format!(
            "{} {VERSION}, everything for the Mosaic language\n\n",
            style.bold("mosaic")
        );
        let column = self
            .0
            .iter()
            .map(|command| command.name.len())
            .max()
            .unwrap_or(0);
        for command in self.0 {
            let name = style.name(&format!("{:column$}", command.name));
            out.push_str(&format!("  {name}  {}\n", command.about));
            out.push_str(&format!(
                "  {:column$}  {}\n",
                "",
                style.dim(command.example)
            ));
        }
        out.push_str(&format!(
            "\n{} shows the options of a command\n",
            style.name("mosaic help check")
        ));
        out
    }

    fn json(&self) -> Json {
        let commands = self.0.iter().map(json);
        obj! { "ok" => true, "version" => VERSION, "commands" => Json::Arr(commands.collect()) }
    }
}

/// How one command is used.
pub struct Usage(pub &'static Command);

impl Answer for Usage {
    fn text(&self, style: Style) -> String {
        let command = self.0;
        let mut out = format!("{}\n\n", prose(command.about, style));
        let has_options = if command.options.is_empty() {
            ""
        } else {
            " [options]"
        };
        out.push_str(&format!(
            "  {}{has_options}",
            style.name(&format!("mosaic {}", command.name))
        ));
        for argument in command.arguments {
            out.push_str(&format!(" {}", form(argument)));
        }
        out.push('\n');
        for paragraph in command
            .details
            .split("\n\n")
            .filter(|text| !text.is_empty())
        {
            out.push_str(&format!(
                "\n{}\n",
                style.wrap(&prose(paragraph, style), 0, 0)
            ));
        }
        if !command.arguments.is_empty() {
            let rows = command.arguments.iter();
            let rows = rows.map(|a| (form(a), prose(a.about, style)));
            out.push_str(&format!("\n{}", table(&rows.collect::<Vec<_>>(), style, 2)));
        }
        let rows = command.options.iter().chain(COMMON);
        let rows = rows.map(|option| (option_form(option), prose(option.about, style)));
        out.push_str(&format!("\n{}", table(&rows.collect::<Vec<_>>(), style, 2)));
        out.push_str(&format!("\nFor example:\n  {}\n", command.example));
        out
    }

    fn json(&self) -> Json {
        let mut answer = json(self.0);
        if let Json::Obj(fields) = &mut answer {
            fields.insert(0, ("ok".into(), true.into()));
            let details = self.0.details.split_whitespace().collect::<Vec<_>>();
            if !details.is_empty() {
                fields.push(("details".into(), details.join(" ").into()));
            }
        }
        answer
    }
}

/// `[path]`, `<words>…`
fn form(argument: &Argument) -> String {
    let name = argument.name;
    let many = if argument.many { "…" } else { "" };
    if argument.needed {
        format!("<{name}>{many}")
    } else {
        format!("[{name}]{many}")
    }
}

fn option_form(option: &Opt) -> String {
    let mut out = String::new();
    if let Some(letter) = option.letter {
        out.push_str(&format!("-{letter}, "));
    }
    out.push_str(&format!("--{}", option.name));
    match &option.value {
        Some(Value::Maybe(word)) => out.push_str(&format!(" [{word}]")),
        Some(value) => out.push_str(&format!(" <{}>", value.describe())),
        None => {}
    }
    out
}

fn json(command: &Command) -> Json {
    let arguments = command.arguments.iter().map(|argument| {
        obj! {
            "name" => argument.name,
            "about" => argument.about,
            "needed" => argument.needed,
            "many" => argument.many,
        }
    });
    let options = command.options.iter().map(|option| {
        obj! {
            "name" => format!("--{}", option.name),
            "about" => option.about,
            "value" => option.value.as_ref().map(|value| value.describe()),
        }
    });
    obj! {
        "name" => command.name,
        "about" => command.about,
        "example" => command.example,
        "arguments" => Json::Arr(arguments.collect()),
        "options" => Json::Arr(options.collect()),
    }
}
