//! What somebody asks about: a view that is shown, by its name or by a place in the source.

use std::path::Path;

use mosaic_base::source::is_code;
use mosaic_base::{FileId, LineCol, Span, Symbol};
use mosaic_interp::tools::{Action, Target};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{BlockId, CompUse, Node, Program};
use mosaic_scene::NodeId;
use mosaic_syntax::ast::ItemKind;

use super::said;
use crate::answer::Failure;
use crate::position::offset_of;
use crate::stage::{self, Stage, Steps, Subject};
use crate::workspace::Workspace;

/// What somebody wants to know about a program.
#[derive(Clone, Debug)]
pub struct Question {
    /// What is shown.
    pub subject: Subject,
    /// Which view.
    pub which: Which,
    /// Which property. Without it, a place in the source can say so, and otherwise it is about all of them.
    pub property: Option<String>,
}

/// Which view a [`Question`] is about.
#[derive(Clone, Debug)]
pub enum Which {
    /// The outermost one of what is shown.
    Outermost,
    /// The one that an action such as `click #save` would mean.
    Named(Target),
    /// The one that is written around this place.
    At {
        /// In this file.
        file: FileId,
        /// This many bytes from its start.
        offset: u32,
    },
}

/// The view of an answer.
pub(super) struct Found {
    pub node: NodeId,
    /// The call at the place that somebody has named.
    pub place: Option<Span>,
    pub property: Option<Symbol>,
    /// How many more views are made there.
    pub others: usize,
}

impl Question {
    /// Reads what stands after `mosaic why`, and opens the program that it is about.
    ///
    /// | Written | Meant |
    /// | --- | --- |
    /// | `src/app.mos:41:12` | What is written there. Without a column, what begins in this line |
    /// | `App` | The outermost view of the component |
    /// | `App '#save' background` | A property of the view with this `id` |
    /// | `App 'button "Save"'` | Everything that something says about this button |
    /// | `App src/row.mos:12` | What is written there, as `App` shows it |
    /// | `App 41` | The same for a line in the file of `App` |
    /// | `'#save'` | A view of the app |
    pub fn open(words: &[String]) -> Result<(Workspace, Self), Failure> {
        let first = words.first().map(String::as_str);
        let (what, rest) = match first {
            None => return Err(nothing()),
            Some(first) if split_place(first).is_none() && is_view(first) => (None, words),
            Some(first) => match split_place(first) {
                // The place says what to show.
                Some((path, _)) => {
                    let workspace = Workspace::open(Path::new(path))?;
                    let property = words.get(1).map(String::as_str);
                    too_many(words, 2)?;
                    let question = Self::find_at(&workspace, None, first, property)?;
                    return Ok((workspace, question));
                }
                None => (Some(first), &words[1..]),
            },
        };
        let (workspace, subject) = stage::open(what)?;
        too_many(rest, 2)?;
        let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
        let (view, property) = match rest[..] {
            [] => (None, None),
            [one] if is_view(one) => (Some(one), None),
            [one] => (None, Some(one)),
            [view, property, ..] => (Some(view), Some(property)),
        };
        let question = Self::of(&workspace, subject, view, property)?;
        Ok((workspace, question))
    }

    /// A question about a program that is open: `what` as [`Subject::find`] takes it, a view or a place, and a property.
    pub fn find(
        workspace: &Workspace,
        what: &str,
        view: Option<&str>,
        property: Option<&str>,
    ) -> Result<Self, Failure> {
        let subject = Subject::find(workspace, what)?;
        Self::of(workspace, subject, view, property)
    }

    /// The same for something that was found already.
    pub fn of(
        workspace: &Workspace,
        subject: Subject,
        view: Option<&str>,
        property: Option<&str>,
    ) -> Result<Self, Failure> {
        let is_line = |view: &str| view.split(':').all(|number| number.parse::<u32>().is_ok());
        let which = match view {
            None => Which::Outermost,
            Some(line) if is_line(line) => {
                let file = subject.file(workspace);
                let path = file.map(|file| workspace.sources().file(file).path.clone());
                let place = format!("{}:{line}", path.unwrap_or_default());
                return Self::find_at(workspace, Some(subject), &place, property);
            }
            Some(view) if split_place(view).is_some() => {
                return Self::find_at(workspace, Some(subject), view, property);
            }
            Some(view) => Which::Named(target(view)?),
        };
        Ok(Self {
            subject,
            which,
            property: property.map(str::to_owned),
        })
    }

    /// A question about what is written at a place: `src/app.mos:41:12`. Without a subject, the component there is shown.
    pub fn find_at(
        workspace: &Workspace,
        subject: Option<Subject>,
        place: &str,
        property: Option<&str>,
    ) -> Result<Self, Failure> {
        let wrong = || {
            Failure::usage(format!("`{place}` is no place in a file"))
                .hint("Write it as `src/app.mos:41:12`.")
        };
        let (path, at) = split_place(place).ok_or_else(wrong)?;
        let file = workspace
            .project()
            .find(path)
            .or_else(|| workspace.file_at(Path::new(path)));
        let file = file
            .ok_or_else(|| Failure::usage(format!("{} has no file `{path}`", workspace.name())))?;
        let source = workspace.sources().file(file);
        let too_short = || {
            let count = crate::report::count(source.text.lines().count(), "line");
            Failure::usage(format!("`{path}` has only {count}"))
        };
        let line = source.text.lines().nth(at.line as usize - 1);
        let line = line.ok_or_else(too_short)?;
        // What is in front of a line doesn't belong to anything in it.
        let first = line.len() - line.trim_start().len();
        let first = LineCol {
            line: at.line,
            col: line[..first].chars().count() as u32 + 1,
        };
        let at = if at.col == 0 || at.col < first.col {
            first
        } else {
            at
        };
        let offset = offset_of(source, at).ok_or_else(too_short)?;
        let subject = match subject {
            Some(subject) => subject,
            None => shown_at(workspace, file, offset)?,
        };
        let which = Which::At { file, offset };
        Ok(Self {
            subject,
            which,
            property: property.map(str::to_owned),
        })
    }
}

fn nothing() -> Failure {
    Failure::usage("nothing says what this is about")
        .hint("Name a place, as in `mosaic why src/app.mos:41:12`, or a component with a view and a property, as in `mosaic why App '#save' background`.")
}

fn too_many(words: &[String], most: usize) -> Result<(), Failure> {
    match words.get(most) {
        Some(word) => Err(
            Failure::usage(format!("`{word}` is one word too many")).hint(
                "A view is one word for the shell: `mosaic why App 'button \"Save\"' background`.",
            ),
        ),
        None => Ok(()),
    }
}

/// The file, the line and the column of `src/app.mos:41:12`. The column is 0 if there is none.
fn split_place(text: &str) -> Option<(&str, LineCol)> {
    let (rest, last) = text.rsplit_once(':')?;
    let last: u32 = last.parse().ok().filter(|number| *number > 0)?;
    let place = match rest.rsplit_once(':') {
        Some((path, line)) if line.parse::<u32>().is_ok_and(|line| line > 0) => (
            path,
            LineCol {
                line: line.parse().ok()?,
                col: last,
            },
        ),
        _ => (rest, LineCol { line: last, col: 0 }),
    };
    is_code(place.0).then_some(place)
}

/// Whether a word names a view, as actions do, or a place: `#save`, `"Save"`, `button "Save"`, `src/app.mos:41`, `41`.
fn is_view(word: &str) -> bool {
    if split_place(word).is_some() || word.starts_with(|c: char| c.is_ascii_digit()) {
        return true;
    }
    word.starts_with(['#', '"', '\''])
        || word.contains(' ')
        || mosaic_abi::Role::from_name(word).is_some()
}

fn target(view: &str) -> Result<Target, Failure> {
    let wrong = || {
        Failure::usage(format!("`{view}` doesn't name a view"))
            .hint("Views are named as in actions: `button \"Save\"`, `\"Save\"` or `#save`.")
    };
    let steps = Steps::read(&format!("click {view}")).map_err(|_| wrong())?;
    match <[_; 1]>::try_from(steps.all) {
        Ok([told]) => match told.action {
            Action::Click(target) => Ok(target),
            _ => Err(wrong()),
        },
        Err(_) => Err(wrong()),
    }
}

/// What to show for a place in the source: the component that is written there, or the app.
fn shown_at(workspace: &Workspace, file: FileId, offset: u32) -> Result<Subject, Failure> {
    let source = workspace.sources().file(file);
    let items = &workspace.project().parsed(file).module.items;
    let item = items.iter().find(|item| item.span.touches(offset));
    let named = |name: Symbol| Subject::find(workspace, &format!("{}:{name}", source.path));
    let of_others = |what: &str, name: Symbol| {
        Failure::usage(format!(
            "`{name}` is {what}, which only shows on views that use it"
        ))
        .hint("Name a view that does: `mosaic why App '#save'`.")
    };
    match item.map(|item| &item.kind) {
        Some(ItemKind::App(_)) => Ok(Subject::App(None)),
        Some(ItemKind::Component(comp)) => named(comp.name.name),
        Some(ItemKind::Template(template)) => Err(of_others("a template", template.name.name)),
        Some(ItemKind::Theme(theme)) => Err(of_others("a theme", theme.name.name)),
        _ => Err(Failure::usage(format!(
            "there is no component at {}",
            workspace.sources().locate(Span::new(file, offset, offset))
        ))),
    }
}

/// The view that a question is about.
pub(super) fn find(
    workspace: &Workspace,
    stage: &mut Stage,
    question: &Question,
) -> Result<Found, Failure> {
    let property = question.property.as_deref().map(Symbol::new);
    let session = stage.session();
    let first = |node| Found {
        node,
        place: None,
        property,
        others: 0,
    };
    match &question.which {
        Which::Outermost => {
            let root = session.scene().root();
            let node = session.scene().children(root).next();
            node.map(first).ok_or_else(|| {
                is_hidden(Failure::usage(format!(
                    "{} shows nothing",
                    question.subject
                )))
            })
        }
        Which::Named(target) => {
            let found = session.find(target);
            let tree = stage.tree();
            // Nothing is done to it, so it may be one that is disabled.
            let look = Action::Hover(target.clone());
            if let Some(why) = stage::refusal(&look, stage.session(), &tree) {
                let mut lines = why.lines();
                let failure = Failure::usage(lines.next().unwrap_or_default());
                return Err(lines.fold(failure, Failure::hint));
            }
            let missing = || Failure::usage("there is no such view");
            let mut node = *found.first().ok_or_else(missing)?;
            // A name can lead to something inside of a component of the library, such as the input of a text field. Then that
            // component is meant, as in the tree.
            let is_told = |node| tree.lines.iter().any(|line| line.view.node == node);
            while !is_told(node) && !is_own(stage, node) {
                match stage.session().scene().parent(node) {
                    Some(around) => node = around,
                    None => break,
                }
            }
            Ok(first(node))
        }
        Which::At { file, offset } => {
            let mut around = Around {
                file: *file,
                offset: *offset,
                best: None,
            };
            around.all(session.program());
            let place = around.best.ok_or_else(|| {
                let place = workspace
                    .sources()
                    .locate(Span::new(*file, *offset, *offset));
                Failure::usage(format!("{} makes no view at {place}", question.subject)).hint(
                    "Take the line in which a view is written, in a component that is used there.",
                )
            })?;
            let mut nodes = Vec::new();
            let root = session.scene().root();
            shown_from(stage, root, place, &mut nodes);
            let Some(node) = nodes.first() else {
                let place = workspace.sources().locate(place);
                return Err(is_hidden(Failure::usage(format!(
                    "the view at {place} isn't shown now"
                ))));
            };
            let property =
                property.or_else(|| property_at(workspace, stage, place, *offset, *node));
            Ok(Found {
                node: *node,
                place: Some(place),
                property,
                others: nodes.len() - 1,
            })
        }
    }
}

/// Whether the program itself makes a view, or uses the component whose outermost view it is.
fn is_own(stage: &mut Stage, node: NodeId) -> bool {
    let window = stage.session().window();
    let (calls, own) = stage.session().runtime().calls_of(window, node);
    let mut places = calls.into_iter().map(|(_, span)| span).chain(own);
    places.any(|span| stage.play().is_own(span))
}

fn is_hidden(failure: Failure) -> Failure {
    failure
        .hint("It may need other properties (`--props`), a wider window (`--size`), or something done before (`--after 'click button \"More\"'`).")
}

/// Every view that a place in the source makes, in the order in which they are shown.
fn shown_from(stage: &mut Stage, node: NodeId, place: Span, found: &mut Vec<NodeId>) {
    let window = stage.session().window();
    let (calls, own) = stage.session().runtime().calls_of(window, node);
    if own == Some(place) || calls.iter().any(|(_, span)| *span == place) {
        found.push(node);
    }
    let children: Vec<NodeId> = stage.session().scene().children(node).collect();
    for child in children {
        shown_from(stage, child, place, found);
    }
}

/// The property that the argument at a place is about.
fn property_at(
    workspace: &Workspace,
    stage: &mut Stage,
    call: Span,
    offset: u32,
    node: NodeId,
) -> Option<Symbol> {
    let mut looker = super::chain::Looker::new(workspace, stage);
    let layers = looker.layers(node);
    let layer = layers.iter().find(|layer| layer.span == call)?;
    let parsed = said::call_at(workspace, call)?;
    said::property_at(&parsed, offset - call.start, looker.first(layer))
}

/// Looks for the smallest view that is written around a place.
struct Around {
    file: FileId,
    offset: u32,
    best: Option<Span>,
}

impl Around {
    fn all(&mut self, program: &Program) {
        for comp in program.comps.iter() {
            self.component(comp);
        }
    }

    fn look_at(&mut self, span: Span) {
        let is_around = span.file == self.file && span.touches(self.offset);
        if is_around && self.best.is_none_or(|best| span.len() < best.len()) {
            self.best = Some(span);
        }
    }
}

impl Visitor for Around {
    fn node(&mut self, block: BlockId, node: &Node) {
        self.look_at(node.span);
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.look_at(usage.span);
        read::walk_comp_use(self, usage);
    }
}
