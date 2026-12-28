//! Walking through the states that a component can reach.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use mosaic_abi::{EventId, InputKind, NodeKind, PropId, Role};
use mosaic_base::Span;
use mosaic_ir::Program;
use mosaic_paint::Pixmap;
use mosaic_scene::{NamedKey, NodeId, Problem, Value};

use super::action::{Action, Keys, Target};
use super::session::{Session, Setup, Wrong};
use super::tree::show_items;
use crate::platform::Platform;
use crate::runtime::{CellRole, Snapshot, Turn};
use crate::testing::{self, Item};
use crate::{Options, Trap};

/// How far to go. The way is the same each time, so the limits don't depend on the machine.
#[derive(Clone, Debug)]
pub struct Limits {
    /// States to find.
    pub states: usize,
    /// Moves from the start to a state.
    pub depth: usize,
    /// Moves to try in all.
    pub moves: usize,
    /// How many views to try of those that come from the same place in the source, like the rows of a list.
    pub alike: usize,
    /// What to type into text fields.
    pub texts: Vec<String>,
    /// Paints each state.
    pub pictures: bool,
    /// Looks for problems in each state, which takes about as long as painting it three times.
    pub problems: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            states: 50,
            depth: 6,
            moves: 2000,
            alike: 2,
            texts: vec!["Sample".to_owned()],
            pictures: true,
            problems: true,
        }
    }
}

/// The states that were found and how they lead to each other.
#[derive(Clone, Debug, Default)]
pub struct Explored {
    /// The first is the start. The others are in the order in which they were found, so those with a shorter way come first.
    pub states: Vec<Reached>,
    /// What leads from one to another, or back to itself.
    pub edges: Vec<Edge>,
    /// There is nothing else that these moves lead to. False if a limit was in the way.
    pub is_complete: bool,
}

/// A state of a component.
#[derive(Clone, Debug)]
pub struct Reached {
    /// A shortest way from the start.
    pub way: Vec<Action>,
    /// How many moves that are. A move can be more than one action, such as focusing a slider and pressing a key.
    pub depth: usize,
    /// What is on the screen: see [`Session::tree`].
    pub tree: String,
    /// What assistive technology sees.
    pub spoken: String,
    /// The picture, if it was wanted.
    pub picture: Option<Pixmap>,
    /// What people will have trouble with, if it was wanted.
    pub problems: Vec<Problem>,
    /// Every property, state and computed value.
    pub state: Snapshot,
    /// Why the program stopped. Nothing leads on from there.
    pub stopped: Option<Trap>,
}

/// A move from one state to another.
#[derive(Clone, Debug)]
pub struct Edge {
    /// The state before, by its number.
    pub from: usize,
    /// What was done.
    pub actions: Vec<Action>,
    /// The state after it.
    pub to: usize,
    /// What happened.
    pub turns: Vec<Turn>,
}

/// Goes to every state that people can reach by clicking, typing, hovering, pressing keys and waiting, starting with those that need the
/// fewest moves. `platform` makes a new world for each run.
///
/// Two states are the same if every property, state and loaded value is, and assistive technology sees the same. Dragging isn't tried.
///
/// # Errors
/// As for [`Session::start`].
pub fn explore(
    program: &Rc<Program>,
    platform: &dyn Fn() -> Box<dyn Platform>,
    setup: &Setup,
    options: &Options,
    limits: &Limits,
) -> Result<Explored, Wrong> {
    let run = |way: &[Action]| -> Result<Session, Wrong> {
        let mut session =
            Session::start(program.clone(), platform(), setup.clone(), options.clone())?;
        for action in way {
            // The way worked before, and everything is the same.
            let _ = session.act(action);
        }
        Ok(session)
    };
    let mut found = Explored {
        is_complete: true,
        ..Explored::default()
    };
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut start = run(&[])?;
    known.insert(state_key(&mut start), 0);
    found
        .states
        .push(reached(&mut start, Vec::new(), 0, limits));
    let mut left = VecDeque::from([0]);
    let mut moves_left = limits.moves;
    while let Some(from) = left.pop_front() {
        let (way, depth) = (found.states[from].way.clone(), found.states[from].depth);
        if found.states[from].stopped.is_some() {
            continue;
        }
        let mut session = run(&way)?;
        let moves = moves(&mut session, limits);
        if depth >= limits.depth {
            found.is_complete &= moves.is_empty();
            continue;
        }
        let mut fresh = Some(session);
        for actions in moves {
            if moves_left == 0 {
                found.is_complete = false;
                return Ok(found);
            }
            moves_left -= 1;
            let mut session = match fresh.take() {
                Some(session) => session,
                None => run(&way)?,
            };
            session.trace();
            let failed = actions.iter().any(|action| session.act(action).is_err());
            if failed && session.stopped().is_none() {
                // Something is in front of the view, or it is gone after the first action.
                continue;
            }
            let turns = session.take_turns();
            let key = state_key(&mut session);
            let to = match known.get(&key) {
                Some(to) => *to,
                None if found.states.len() >= limits.states => {
                    found.is_complete = false;
                    continue;
                }
                None => {
                    let to = found.states.len();
                    known.insert(key, to);
                    let mut way = way.clone();
                    way.extend(actions.iter().cloned());
                    found
                        .states
                        .push(reached(&mut session, way, depth + 1, limits));
                    left.push_back(to);
                    to
                }
            };
            found.edges.push(Edge {
                from,
                actions,
                to,
                turns,
            });
        }
    }
    Ok(found)
}

fn reached(session: &mut Session, way: Vec<Action>, depth: usize, limits: &Limits) -> Reached {
    let stopped = session.stopped().cloned();
    let look = stopped.is_none();
    Reached {
        way,
        depth,
        tree: session.tree(),
        spoken: show_items(&session.items()),
        picture: limits.pictures.then(|| session.picture()),
        problems: match limits.problems && look {
            true => session.problems(false),
            false => Vec::new(),
        },
        state: session.snapshot(),
        stopped,
    }
}

/// Text that is the same for states that count as one: see [`explore`].
pub fn state_key(session: &mut Session) -> String {
    if let Some(trap) = session.stopped() {
        return format!("stopped {trap:?}");
    }
    let mut key = show_items(&session.items());
    for instance in &session.snapshot().instances {
        for cell in &instance.cells {
            // Computed values follow from the others.
            if matches!(cell.kind, CellRole::Computed) {
                continue;
            }
            key += &format!("{} {} ", instance.path, cell.name);
            key += &match &cell.data {
                Some(data) => data.to_json().to_string(),
                None => cell.shown.clone(),
            };
            key.push('\n');
        }
    }
    // Something that will go on by itself isn't the same as something at rest. When it does would make every moment another state.
    key += if session.next_code().is_some() {
        "goes on"
    } else {
        ""
    };
    key
}

/// Everything that a person could do now, in the order of the screen. Each move is one action or a few that belong together. Of the
/// limits, only those for one state count.
pub fn moves(session: &mut Session, limits: &Limits) -> Vec<Vec<Action>> {
    let items = session.items();
    let mut moves = Vec::new();
    let mut alike: HashMap<Option<Span>, usize> = HashMap::new();
    for (at, item) in items.iter().enumerate() {
        let place = session.source_of(item.node);
        let scene = session.scene();
        let clicks = scene.listens(item.node, EventId::Click);
        let hovers = scene.listens(item.node, EventId::Hover);
        let is_field = scene.kind(item.node) == Some(NodeKind::TextInput);
        let can_focus = testing::can_focus(scene, item.node);
        if item.disabled || !(clicks || hovers || is_field || can_focus) {
            continue;
        }
        let count = alike.entry(place).or_default();
        *count += 1;
        if place.is_some() && *count > limits.alike {
            continue;
        }
        let target = name(&items, at);
        if clicks {
            moves.push(vec![Action::Click(target.clone())]);
        } else if hovers {
            moves.push(vec![Action::Hover(target.clone())]);
        }
        if is_field && can_focus {
            for text in texts(scene, item.node, limits) {
                moves.push(vec![Action::Type(Some(target.clone()), text)]);
            }
            if scene.listens(item.node, EventId::Submit) {
                moves.push(vec![Action::Focus(target.clone()), press(NamedKey::Enter)]);
            }
        } else if can_focus && !clicks {
            let keys: &[NamedKey] = match item.role {
                Role::Slider => &[NamedKey::Right, NamedKey::Left],
                _ if scene.listens(item.node, EventId::Key) => {
                    &[NamedKey::Down, NamedKey::Up, NamedKey::Enter]
                }
                _ => &[],
            };
            for key in keys {
                moves.push(vec![Action::Focus(target.clone()), press(*key)]);
            }
        }
    }
    let scene = session.scene();
    if scene.open_layers().next().is_some() {
        moves.push(vec![press(NamedKey::Escape)]);
    }
    if let Some(next) = session.next_code() {
        moves.push(vec![Action::Wait((next - session.now()).max(0.0))]);
    }
    let mut seen = HashSet::new();
    moves.retain(|actions| {
        let text: Vec<_> = actions.iter().map(Action::to_string).collect();
        seen.insert(text.join("; "))
    });
    moves
}

fn press(named: NamedKey) -> Action {
    Action::Press(Keys {
        named,
        text: String::new(),
        modifiers: Default::default(),
    })
}

/// How to say which item is meant, so that it is the only one.
fn name(items: &[Item], at: usize) -> Target {
    let item = &items[at];
    let is_like = |other: &&Item| {
        other.role == item.role && (item.label.is_empty() || other.label == item.label)
    };
    let target = Target::Role(item.role, item.label.clone());
    match items.iter().filter(is_like).count() {
        1 => target,
        _ => {
            let before = items[..at].iter().filter(is_like).count();
            Target::Nth(Box::new(target), before + 1)
        }
    }
}

fn texts(scene: &mosaic_scene::Scene, field: NodeId, limits: &Limits) -> Vec<String> {
    let kind = match scene.prop(field, PropId::Input) {
        Value::Enum(kind) => InputKind::from_u8(kind),
        _ => None,
    };
    let fits = match kind {
        Some(InputKind::Email) => "ana@example.com",
        Some(InputKind::CardNumber) => "4111111111111111",
        Some(InputKind::CardExpiry) => "04/29",
        Some(InputKind::CardCode) => "123",
        Some(InputKind::Number | InputKind::Decimal) => "7",
        Some(InputKind::Phone) => "+31205550100",
        Some(InputKind::Url) => "https://example.com",
        _ => return limits.texts.clone(),
    };
    vec![fits.to_owned()]
}
