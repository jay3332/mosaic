//! The way through a window with Tab: whether the focus gets out of everything, can be seen and opens nothing, and how long the way is.

use mosaic_abi::{PropId, Role};
use mosaic_interp::tools::{Action, Keys, Session};
use mosaic_scene::{Modifiers, NamedKey, NodeId, Scene};

use super::running::{Seen, place};
use super::views::{around, role, words};
use crate::stage::Stage;
use crate::workspace::Workspace;

/// Nobody presses Tab more often than this.
const MOST: usize = 500;

/// More presses than this on the way to somewhere are worth a word. No criterion has a number for that. A press takes most people 0.28 s, and
/// somebody who doesn't know the keyboard 1.2 s (the keystroke-level model of Card, Moran and Newell), so 50 are a minute for the slowest.
const MANY: usize = 50;

/// Something that Tab went to, as it was then: a list may have let go of it since.
struct Stop {
    node: NodeId,
    /// What it is in that people pass as a whole, from the inside to the outside.
    groups: Vec<NodeId>,
    main: Option<NodeId>,
    /// A link to another place of the same page, which leads past what follows.
    is_shortcut: bool,
}

impl Stop {
    fn new(scene: &Scene, node: NodeId) -> Self {
        let outer = around(scene, node).skip(1);
        let groups = outer.filter(|outer| is_group(role(scene, *outer)));
        Self {
            node,
            groups: groups.collect(),
            main: around(scene, node).find(|outer| role(scene, *outer) == Role::Main),
            is_shortcut: words(scene, node, PropId::Href).starts_with('#'),
        }
    }
}

/// Whether people who want what comes after it have to go through all of it. The main part, dialogs and forms are what they came for.
fn is_group(role: Role) -> bool {
    matches!(
        role,
        Role::Table
            | Role::List
            | Role::ListBox
            | Role::Tree
            | Role::RadioGroup
            | Role::TabList
            | Role::Menu
            | Role::MenuBar
            | Role::Toolbar
            | Role::Group
            | Role::Navigation
            | Role::Search
            | Role::Region
            | Role::Aside
            | Role::Banner
            | Role::Footer
    )
}

/// What tells whether something else is shown.
pub(super) fn whereabouts(session: &mut Session) -> (usize, Option<String>) {
    (session.windows().len(), session.place())
}

/// Goes through the window. Gives what had the focus, in this order, or nothing if the window isn't the same any more. With `is_measured`,
/// a long way is worth a word.
pub(super) fn walk(
    workspace: &Workspace,
    stage: &mut Stage,
    is_measured: bool,
    found: &mut Vec<Seen>,
) -> Option<Vec<NodeId>> {
    let mut met: Vec<Stop> = Vec::new();
    let start = whereabouts(stage.session());
    let has_begun = stage.session().scene().focused().is_some();
    for _ in 0..MOST {
        let before = stage.session().scene().focused();
        let stops = stage.session().scene().tab_stops();
        stage.session().act(&tab(false)).ok()?;
        let now = stage.session().scene().focused();
        if whereabouts(stage.session()) != start {
            let at = place(stage, now.or(before));
            let message = "the focus alone opens a window or goes to another address";
            let change = "Do that when it is pressed, with `click`.";
            found.push(Seen::of("3.2.1", message, change, at));
            return None;
        }
        let Some(node) = now else { break };
        if now == before && stops.len() > 1 {
            // A field for text may take Tab for itself, if there is a way back.
            stage.session().act(&tab(true)).ok()?;
            if stage.session().scene().focused() == now {
                let at = place(stage, now);
                let message = "neither Tab nor Shift+Tab leave this";
                let change = "Leave Tab to the window: a handler for `key` gives `false` for it.";
                found.push(Seen::of("2.1.2", message, change, at));
            }
            break;
        }
        if met.iter().any(|stop| stop.node == node) {
            break;
        }
        met.push(Stop::new(stage.session().scene(), node));
        // What is in front may still be coming, so that something is seen through it.
        if stage.session().scene().is_hit(node) || !comes_to_rest(stage, node) {
            continue;
        }
        if stage.session().scene().is_covered(node) {
            let message = "nothing can be seen of this while it has the focus";
            let change =
                "Scroll it into sight when it gets the focus, or let nothing lie in front of it.";
            found.push(Seen::of("2.4.11", message, change, place(stage, now)));
        } else if let Some(front) = stage.session().scene().unseen_in_front(node) {
            let what = place(stage, Some(front)).map(|span| {
                let file = workspace.sources().file(span.file);
                let name = file.path.rsplit(['/', '\\']).next().unwrap_or_default();
                let line = file.line_col(span.start).line;
                format!("what line {line} of `{name}` makes")
            });
            let what = what.unwrap_or_else(|| "something".to_owned());
            let message = format!(
                "no pointer can press this: {what} lies in front of all of it, though nothing can be seen of that there"
            );
            let change =
                "Make what lies in front no larger than what can be seen of it, or put it behind.";
            found.push(Seen::of("2.5.8", message, change, place(stage, now)));
        }
    }
    if is_measured {
        measure(stage, &met, has_begun, found);
    }
    Some(met.into_iter().map(|stop| stop.node).collect())
}

/// Says where a way is long. That breaks no criterion.
fn measure(stage: &mut Stage, met: &[Stop], has_begun: bool, found: &mut Vec<Seen>) {
    let mut say = |presses: usize, what: &str, change: &str, span| {
        let presses = match presses < MOST {
            true => presses.to_string(),
            false => format!("{MOST} or more"),
        };
        found.push(Seen {
            of: None,
            message: format!("it takes {presses} presses of Tab to get {what}"),
            change: change.to_owned(),
            measured: Some((format!("{presses} presses"), format!("{MANY} presses"))),
            span,
        });
    };
    // Whoever begins somewhere else, such as in a field with `autofocus`, doesn't come this way.
    if !has_begun
        && let Some(at) = met.iter().position(|stop| stop.main.is_some())
        && at >= MANY
        && !met[..MANY].iter().any(|stop| stop.is_shortcut)
    {
        say(
            at + 1,
            "from the start to this, the main part",
            "Put a button in front of all that gives it the focus, or make one stop of a long group before it with `focus_group`.",
            place(stage, met[at].main),
        );
    }
    for (group, presses) in long_groups(met) {
        say(
            presses,
            "through this",
            "With `focus_group` it is one stop, and arrow keys go from one to the next in it.",
            place(stage, Some(group)),
        );
    }
}

/// The groups that take very many presses, with their number. One that has another one like that in it takes them because of that.
fn long_groups(met: &[Stop]) -> Vec<(NodeId, usize)> {
    let mut all: Vec<(NodeId, usize)> = Vec::new();
    for group in met.iter().flat_map(|stop| &stop.groups) {
        match all.iter_mut().find(|(other, _)| other == group) {
            Some((_, presses)) => *presses += 1,
            None => all.push((*group, 1)),
        }
    }
    all.retain(|(_, presses)| *presses > MANY);
    let is_long = |group: &&NodeId| all.iter().any(|(other, _)| other == *group);
    let outer: Vec<NodeId> = met
        .iter()
        .flat_map(|stop| stop.groups.iter().filter(is_long).skip(1).copied())
        .collect();
    all.retain(|(group, _)| !outer.contains(group));
    all
}

/// Gives everything the time to come to rest, such as what scrolls to the focus. False if the focus doesn't stay.
fn comes_to_rest(stage: &mut Stage, node: NodeId) -> bool {
    let session = stage.session();
    session.act(&Action::Wait(1000.0)).is_ok() && session.scene().focused() == Some(node)
}

fn tab(is_back: bool) -> Action {
    Action::Press(Keys {
        named: NamedKey::Tab,
        text: String::new(),
        modifiers: Modifiers {
            shift: is_back,
            ..Modifiers::default()
        },
    })
}
