//! Why a view looks as it does: which of all that is said about a property decides, how the layout comes to a size, and what
//! makes a view update.
//!
//! - [`Question::open`] and [`Question::find`] read what somebody asks about: a place in the source, or a view that is shown.
//! - [`Why::of`] shows the program on a [`Stage`] and answers. It is asked there, so it is about what somebody would see:
//!   with this width, in the dark, after a click.
//! - [`Updates::of`] says which views ran again after actions, and which states caused it.
//!
//! ```
//! use mosaic_tools::stage::Surroundings;
//! use mosaic_tools::why::{Question, Why};
//! use mosaic_tools::{Answer, Workspace};
//!
//! let mut workspace = Workspace::in_memory("app");
//! workspace.set_modules(&[("a.mos", "component A {\n  Text(\"Hi\", id: \"hi\", color: raw #1f6feb)\n}\n")]);
//! let question = Question::find(&workspace, "A", Some("#hi"), Some("color"))?;
//! let why = Why::of(&workspace, &question, &Surroundings::default())?;
//! let text = why.text(Default::default());
//! assert!(text.contains("color of Text #hi \"Hi\" is #1f6feb"), "{text}");
//! assert!(text.contains("decides  raw #1f6feb  root of A, a.mos:2:35"), "{text}");
//! # Ok::<_, mosaic_tools::stage::Refusal>(())
//! ```

mod answer;
mod chain;
pub(crate) mod names;
mod place;
mod reasons;
mod said;
mod sizes;
#[cfg(test)]
mod tests;
mod updates;
pub(crate) mod value;

use std::rc::Rc;

use mosaic_base::{SourceMap, Span};
use mosaic_interp::tools::Secrets;

pub(crate) use answer::{columns, notes_json, notes_text, place_of};
pub use place::{Question, Which};
pub use updates::{Cause, Ran, Update, Updates};

use crate::stage::{Notes, Refusal, Stage, Surroundings};
use crate::workspace::Workspace;
use chain::Looker;

/// Why a view is as it is.
#[derive(Clone, Debug)]
pub struct Why {
    /// What is shown: `App`.
    pub name: String,
    /// The size of the window and what else is around it: `390x844, dark`.
    pub around: String,
    /// The view: `button #save "Save"`.
    pub view: String,
    /// Where the program makes it.
    pub place: Span,
    /// How many other views are made at the same place, such as the rows of a list. This is about the first one.
    pub others: usize,
    /// One answer for each property.
    pub reasons: Vec<Reason>,
    /// Nobody has named a property, so these are all that something says something about.
    pub is_overview: bool,
    /// What isn't as it would be outside.
    pub notes: Notes,
    sources: Rc<SourceMap>,
}

/// Why a view has the value that it has for a property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reason {
    /// `background`
    pub property: String,
    /// The component whose own property it is. The others are those that every view has.
    pub component: Option<String>,
    /// What it is now.
    pub value: String,
    /// The view around it that says so, for a property that views have from those around them.
    pub around: Option<String>,
    /// Everything that is said about it, the strongest first.
    pub chain: Vec<Said>,
    /// What the value that decides is made from.
    pub uses: Vec<Used>,
    /// How the layout comes to it, for `width` and `height`.
    pub steps: Vec<Step>,
}

/// Something that is said about a property.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// Whether it counts.
    pub now: Now,
    /// How it is written: `raw #1f6feb`, `color.accent`.
    pub text: String,
    /// What that is now, if it could count.
    pub value: Option<String>,
    /// Who says it.
    pub origin: Origin,
    /// The condition under which it counts.
    pub when: Option<String>,
    /// Where the value is written.
    pub place: Span,
}

/// Whether something that is said about a property counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    /// It is the value.
    Decides,
    /// Its condition doesn't hold, or it says `none`.
    No,
    /// Something stronger decides.
    Weaker,
    /// It decides if its condition holds, which can't be seen from outside.
    Perhaps,
}

impl Now {
    /// The word for it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Decides => "decides",
            Self::No => "not now",
            Self::Weaker => "weaker",
            Self::Perhaps => "perhaps",
        }
    }
}

/// Who says something about a property.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// An argument of a call of this component, or a rule there.
    Argument(String),
    /// A template that a call uses, or that a theme uses for all calls.
    Template {
        /// Its name.
        name: String,
        /// The theme.
        theme: Option<String>,
        /// What is called.
        of: String,
    },
    /// The outermost view of this component.
    Root(String),
    /// The component itself, which has a default for a property of its own.
    Default(String),
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Argument(of) => write!(f, "argument of {of}"),
            Self::Template {
                name, theme: None, ..
            } => write!(f, "template {name}"),
            Self::Template {
                name,
                theme: Some(theme),
                of,
            } => {
                write!(f, "template {name}, which the theme {theme} uses for {of}")
            }
            Self::Root(of) => write!(f, "root of {of}"),
            Self::Default(of) => write!(f, "default of {of}"),
        }
    }
}

/// Something that a value is made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    /// `token`, `state`, `property`, `computed`.
    pub kind: &'static str,
    /// `color.accent`, `count`
    pub name: String,
    /// What it is now, if that can be said.
    pub value: Option<String>,
    /// The theme or component that it is from.
    pub of: String,
    /// How its value is written there, if that isn't long.
    pub text: Option<String>,
    /// Where.
    pub place: Option<Span>,
}

/// A step of the layout on its way to a size.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The first is `natural`, and the last `result`. In between is the rule that counts, such as `share` or `stretched`, and `limit`s.
    pub name: &'static str,
    /// In px.
    pub size: Option<f32>,
    /// What this is, or how it comes about.
    pub text: String,
}

impl Reason {
    /// What decides, if something is said at all.
    pub fn decides(&self) -> Option<&Said> {
        self.chain.iter().find(|said| said.now == Now::Decides)
    }

    /// Takes passwords out of the values. What is written in the source stays.
    fn hide(&mut self, secrets: &Secrets) {
        secrets.hide_in(&mut self.value);
        let said = self.chain.iter_mut().filter_map(|said| said.value.as_mut());
        let used = self.uses.iter_mut().filter_map(|used| used.value.as_mut());
        said.chain(used).for_each(|value| secrets.hide_in(value));
    }

    /// Whether two properties have the same reason, so that one line is enough for both.
    fn is_like(&self, other: &Self) -> bool {
        self.value == other.value && self.around == other.around && self.steps == other.steps && {
            let of = |reason: &Self| {
                let said = reason.chain.iter();
                said.map(|said| (said.now, said.place, said.when.clone()))
                    .collect::<Vec<_>>()
            };
            of(self) == of(other)
        }
    }
}

impl Why {
    /// Shows a program and answers a question about it.
    pub fn of(
        workspace: &Workspace,
        question: &Question,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        let mut stage = Stage::open(workspace, &question.subject, around)?;
        let found = place::find(workspace, &mut stage, question)?;
        let name = stage.name();
        let size = stage.session().scene().window_size();
        let mut described = format!("{}x{}", size.width, size.height);
        let rest = Surroundings {
            size: None,
            // As the stage writes it, without passwords.
            ..stage.play().around.clone()
        }
        .describe();
        if !rest.is_empty() {
            described.push_str(&format!(", {rest}"));
        }
        let notes = stage.notes();
        let sources = stage.play().sources.clone();
        let mut looker = Looker::new(workspace, &mut stage);
        let all = looker.layers(found.node);
        // What stands at the place of the question. Layers further out are about the same view.
        let view = looker.view(found.node, &all);
        let place = found
            .place
            .or(all.first().map(|layer| layer.span))
            .unwrap_or_default();
        let is_overview = found.property.is_none();
        let mut reasons = match found.property {
            Some(name) => looker.about(found.node, &all, name.as_str())?,
            None => looker.overview(found.node, &all),
        };
        let mut view = view;
        let secrets = stage.session().secrets();
        if !secrets.is_empty() {
            secrets.hide(&mut view);
            reasons.iter_mut().for_each(|reason| reason.hide(&secrets));
        }
        Ok(Self {
            name,
            around: described,
            view,
            place,
            others: found.others,
            reasons,
            is_overview,
            notes,
            sources,
        })
    }
}
