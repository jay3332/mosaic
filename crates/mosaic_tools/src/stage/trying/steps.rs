//! Reading what is to be done.

use mosaic_interp::tools::Action;

use crate::answer::Failure;

/// The words that actions begin with.
const VERBS: [&str; 12] = [
    "click",
    "double_click",
    "hover",
    "focus",
    "type",
    "press",
    "shortcut",
    "drag",
    "scroll",
    "wait",
    "resize",
    "set",
];

/// Actions, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steps {
    /// All of them.
    pub all: Vec<Told>,
}

/// An action, and how it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    /// What to do.
    pub action: Action,
    /// `click button "Save"`
    pub text: String,
}

impl std::fmt::Display for Steps {
    /// All in one line: `hover button "Save"; wait 1s`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, told) in self.all.iter().enumerate() {
            let between = if at > 0 { "; " } else { "" };
            write!(f, "{between}{}", told.text)?;
        }
        Ok(())
    }
}

impl Steps {
    /// Whether a text begins with the name of an action.
    pub fn is_action(text: &str) -> bool {
        let first = text.trim_start().split([' ', '\t', '\n', ';']).next();
        first.is_some_and(|first| VERBS.contains(&first))
    }

    /// Reads actions with `;` or line ends between them. A line that begins with `//` says something to people.
    pub fn read(text: &str) -> Result<Self, Failure> {
        let mut all = Vec::new();
        let count = text.lines().count();
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let actions = Action::parse_all(line).map_err(|wrong| {
                Failure::usage(match count {
                    1 => wrong.0,
                    _ => format!("in line {}: {wrong}", at + 1),
                })
            })?;
            all.extend(actions.into_iter().map(|action| Told {
                text: action.to_string(),
                action,
            }));
        }
        Ok(Self { all })
    }
}
