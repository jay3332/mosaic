//! Everything that is tried with both versions of one component or app: sizes, light and dark, values of properties, and what people
//! can do.

use std::collections::{HashSet, VecDeque};

use mosaic_base::json::Json;
use mosaic_interp::tools::{Action, Limits, moves, sample, state_key};
use mosaic_ir::{Ty, TyId};
use mosaic_scene::NodeId;

use super::look::{Both, Found, What, With, compare, is_computed};
use super::{HEIGHTS, WIDTHS, When};
use crate::answer::Failure;
use crate::stage::{Extent, Play, Refusal, Stage, Subject, Surroundings};
use crate::workspace::Workspace;

/// How far to go with what people can do. Two components with the same source take the same way each time.
const STATES: usize = 16;
const DEPTH: usize = 3;
const MOVES: usize = 60;
/// As many other values of properties are tried.
const VALUES: usize = 12;

/// One component in both versions.
pub(super) struct Pair<'a> {
    pub old: (&'a Workspace, Subject),
    pub new: (&'a Workspace, Subject),
}

/// What was found out about one of them.
#[derive(Default)]
pub(super) struct Walked {
    /// Differences, each with all moments at which it is seen.
    pub found: Vec<(Found, Vec<When>)>,
    /// What only shows inside of another component, with the name of that.
    pub inside: Vec<(Found, Vec<When>, String)>,
    /// States that were compared.
    pub states: usize,
    /// There is more to reach than what was tried.
    pub is_cut: bool,
    /// A function computes each pixel of it. So its problems were only looked for in the first window, and its picture not after actions.
    pub is_slow: bool,
    /// Why the program doesn't show it in either version.
    pub stops: Option<String>,
}

/// Why two versions can't be compared.
pub(super) enum Wrong {
    Old(Refusal),
    New(Refusal),
}

/// Both versions with the same around them.
struct Plays {
    old: Play,
    new: Play,
}

impl Plays {
    fn new(pair: &Pair<'_>, around: &Surroundings) -> Result<Self, Wrong> {
        let new = Play::new(pair.new.0, &pair.new.1, around).map_err(Wrong::New)?;
        let old = Play::new(pair.old.0, &pair.old.1, around).map_err(Wrong::Old)?;
        Ok(Self { old, new })
    }

    fn with(&self, pair: &Pair<'_>, around: &Surroundings) -> Result<Self, Wrong> {
        Ok(Self {
            old: self.old.with(pair.old.0, around).map_err(Wrong::Old)?,
            new: self.new.with(pair.new.0, around).map_err(Wrong::New)?,
        })
    }

    fn stages(&self) -> Result<(Stage, Stage), Failure> {
        Ok((Stage::of(self.old.clone())?, Stage::of(self.new.clone())?))
    }

    /// Whether nothing that they run is different: the program without places, and the files that it names.
    fn are_same(&self, pair: &Pair<'_>) -> bool {
        let files = |workspace: &Workspace, play: &Play| -> Vec<(String, Option<Vec<u8>>)> {
            let files = play.assets.iter().map(|asset| {
                let place = workspace.project().place_of_asset(asset);
                (
                    asset.name.clone(),
                    place.and_then(|place| std::fs::read(place).ok()),
                )
            });
            let mut files: Vec<_> = files.collect();
            files.sort();
            files
        };
        let text = |play: &Play| mosaic_ir::print::program(&play.program);
        text(&self.old) == text(&self.new)
            && files(pair.old.0, &self.old) == files(pair.new.0, &self.new)
    }
}

impl Walked {
    fn add(&mut self, found: Found, when: &When) {
        match self
            .found
            .iter_mut()
            .find(|(known, _)| known.is_like(&found))
        {
            Some((known, all)) => {
                known.views = known.views.max(found.views);
                if !all.contains(when) {
                    all.push(when.clone());
                }
            }
            None => self.found.push((found, vec![when.clone()])),
        }
    }

    /// Adds only what wasn't seen before without this.
    fn add_new(&mut self, all: Vec<Found>, when: &When) {
        for found in all {
            if !self.found.iter().any(|(known, _)| known.is_like(&found)) {
                self.found.push((found, vec![when.clone()]));
            }
        }
    }
}

/// Compares two versions in every way, `with_actions` also after what people can do. `None` if nothing that they run is different.
pub(super) fn walk(pair: &Pair<'_>, with_actions: bool) -> Result<Option<Walked>, Wrong> {
    let around = |width: usize, dark: bool| {
        // An app fills its window, and a component is as high as what is in it.
        let height = matches!(pair.new.1, Subject::App(_)).then_some(HEIGHTS[width]);
        let size = Extent {
            width: WIDTHS[width],
            height,
        };
        Surroundings {
            size: Some(size),
            dark,
            ..Surroundings::default()
        }
    };
    let mut first = Plays::new(pair, &around(0, false))?;
    if first.are_same(pair) {
        return Ok(None);
    }
    let failed = |failure: Failure| Wrong::New(failure.into());
    // A service that nothing provides gets the first of those that implement it.
    let mut services = Vec::new();
    for (service, by) in first
        .new
        .open_services()
        .iter()
        .chain(first.old.open_services())
    {
        let is_known = services.iter().any(|(known, _)| known == service);
        if let (false, [by, ..]) = (is_known, &by[..]) {
            services.push((service.clone(), by.clone()));
        }
    }
    let around = |width: usize, dark: bool| Surroundings {
        services: services.clone(),
        ..around(width, dark)
    };
    if !services.is_empty()
        && let Ok(with) = Plays::new(pair, &around(0, false))
    {
        first = with;
    }
    let mut walked = Walked::default();
    let (mut old, mut new) = first.stages().map_err(failed)?;
    if let (Some(_), Some(stop)) = (old.stop(), new.stop()) {
        walked.stops = Some(stop.message);
        return Ok(Some(walked));
    }
    // Each picture takes seconds then.
    let is_slow = is_computed(&mut old) || is_computed(&mut new);
    walked.is_slow = is_slow;
    let start = compare(&mut old, &mut new, With::ALL);
    let others = With {
        problems: !is_slow,
        ..With::ALL
    };
    for (width, dark) in (0..WIDTHS.len()).flat_map(|width| [(width, false), (width, true)]) {
        let when = When::Window {
            width: WIDTHS[width] as u32,
            dark,
        };
        let found = match (width, dark) {
            (0, false) => start.found.clone(),
            _ => {
                let plays = first.with(pair, &around(width, dark))?;
                let (mut old, mut new) = plays.stages().map_err(failed)?;
                compare(&mut old, &mut new, others).found
            }
        };
        for found in found {
            walked.add(found, &when);
        }
    }
    if old.stop().is_some() || new.stop().is_some() {
        return Ok(Some(walked));
    }
    for (name, value) in values(&mut old, &mut new) {
        let props = vec![(name.clone(), value.clone())];
        let plays = first.with(
            pair,
            &Surroundings {
                props,
                ..around(0, false)
            },
        )?;
        // A value that doesn't fit one of them isn't one that both have.
        if let Ok((mut old, mut new)) = plays.stages() {
            let when = When::With {
                name,
                value: value.to_string(),
            };
            walked.add_new(compare(&mut old, &mut new, others).found, &when);
        }
    }
    if with_actions {
        states(&first, start, &mut walked).map_err(failed)?;
    }
    Ok(Some(walked))
}

/// Values for properties that both versions have, other than those that they have by themselves: the other of `true` and `false`, every
/// case of an enum, something in what is empty otherwise.
fn values(old: &mut Stage, new: &mut Stage) -> Vec<(String, Json)> {
    fn props(stage: &mut Stage) -> Vec<(String, TyId)> {
        let program = stage.session().program().clone();
        let Some(id) = stage.session().component() else {
            return Vec::new();
        };
        let comp = &program.comps[id];
        let cells = comp.props.iter().map(|prop| &comp.cells[prop.cell]);
        cells.map(|cell| (cell.name.to_string(), cell.ty)).collect()
    }
    let before = props(old);
    let mut all = Vec::new();
    for (name, ty) in props(new) {
        if !before.iter().any(|(known, _)| *known == name) {
            continue;
        }
        let program = new.session().program().clone();
        // As `json.decode` reads them, which is how people give them to `mosaic render`, too.
        let values: Vec<Json> = match program.types.get(ty) {
            Ty::Bool => vec![Json::Bool(true), Json::Bool(false)],
            Ty::Optional(inner) => {
                let some = sample(new.session().runtime(), *inner, &name);
                some.map(|some| some.to_json()).into_iter().collect()
            }
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                let plain = cases.filter(|case| case.payload.is_empty());
                plain.map(|case| case.name.as_str().into()).collect()
            }
            _ => Vec::new(),
        };
        all.extend(values.into_iter().map(|value| (name.clone(), value)));
    }
    all.truncate(VALUES);
    all
}

/// Two states that both versions were brought to in the same way.
struct State {
    /// The actions for the old version and for the new one. A button that has other words is another one to name.
    way: Vec<(Action, Action)>,
    moves: usize,
    old: Stage,
    new: Stage,
    both: Both,
}

/// Does in both versions what people can do, and compares what comes of it.
fn states(plays: &Plays, start: Both, walked: &mut Walked) -> Result<(), Failure> {
    let limits = Limits::default();
    let (mut old, mut new) = plays.stages()?;
    let with = With {
        problems: !walked.is_slow,
        picture: !walked.is_slow,
    };
    let mut known = HashSet::from([(state_key(old.session()), state_key(new.session()))]);
    let mut left = VecDeque::from([State {
        way: Vec::new(),
        moves: 0,
        old,
        new,
        both: start,
    }]);
    let mut moves_left = MOVES;
    while let Some(State {
        way,
        moves,
        mut old,
        mut new,
        both,
    }) = left.pop_front()
    {
        walked.states += 1;
        let when = When::after(way.iter().map(|(_, is)| is));
        let pairs = matching((&mut old, &mut new), &both, &limits, &when, walked);
        if moves == DEPTH {
            walked.is_cut |= !pairs.is_empty();
            continue;
        }
        let mut fresh = Some((old, new));
        for (was_done, is_done) in pairs {
            if moves_left == 0 {
                walked.is_cut = true;
                return Ok(());
            }
            moves_left -= 1;
            let (mut old, mut new) = match fresh.take() {
                Some(fresh) => fresh,
                None => {
                    let (mut old, mut new) = plays.stages()?;
                    for (was, is) in &way {
                        // The way worked before, and everything is the same.
                        let _ = (old.session().act(was), new.session().act(is));
                    }
                    (old, new)
                }
            };
            let mut way = way.clone();
            way.extend(was_done.iter().cloned().zip(is_done.iter().cloned()));
            let when = When::after(way.iter().map(|(_, is)| is));
            let done = (act(&mut old, &was_done), act(&mut new, &is_done));
            let mut both = compare(&mut old, &mut new, with);
            let has_stopped = old.stop().is_some() || new.stop().is_some();
            match &done {
                (Some(was), Some(is)) => both.found.extend(told(was, is)),
                (None, None) => continue,
                // Something is in front of the view in one of them.
                (was, is) if !has_stopped => {
                    let text = |done: &Option<Told>, actions: &[Action]| {
                        done.as_ref().map(|_| When::text(actions))
                    };
                    let (from, to) = (text(was, &was_done), text(is, &is_done));
                    both.found.push(Found::whole(What::Action, "", from, to));
                }
                _ => {}
            }
            walked.add_new(std::mem::take(&mut both.found), &when);
            if has_stopped || done.0.is_none() || done.1.is_none() {
                continue;
            }
            if !known.insert((state_key(old.session()), state_key(new.session()))) {
                continue;
            }
            if left.len() + walked.states >= STATES {
                walked.is_cut = true;
                continue;
            }
            left.push_back(State {
                way,
                moves: moves + 1,
                old,
                new,
                both,
            });
        }
    }
    Ok(())
}

/// What an action has led to, besides what is on the screen.
struct Told {
    /// Events of the component, as they are written: `change(2)`.
    sent: Vec<String>,
    /// Its states that have another value now, and which one.
    states: Vec<(String, String, String)>,
}

/// Does something. `None` if that isn't possible.
fn act(stage: &mut Stage, actions: &[Action]) -> Option<Told> {
    let session = stage.session();
    session.trace();
    let is_done = actions.iter().all(|action| session.act(action).is_ok());
    if !is_done && session.stopped().is_none() {
        return None;
    }
    let shown = session.component();
    let turns = session.take_turns();
    let sent = turns.iter().flat_map(|turn| &turn.sent);
    let sent = sent.filter(|sent| Some(sent.comp) == shown && !sent.is_heard);
    let changes = turns.iter().flat_map(|turn| &turn.changes);
    let changes = changes.filter(|change| Some(change.comp) == shown);
    Some(Told {
        sent: sent.map(|sent| sent.event.clone()).collect(),
        states: changes
            .map(|change| {
                (
                    change.cell.to_string(),
                    change.from.clone(),
                    change.to.clone(),
                )
            })
            .collect(),
    })
}

/// What is different about that.
fn told(was: &Told, is: &Told) -> Vec<Found> {
    let mut found = Vec::new();
    if was.sent != is.sent {
        let text = |told: &Told| (!told.sent.is_empty()).then(|| told.sent.join(", "));
        found.push(Found::whole(What::Sends, "sends", text(was), text(is)));
    }
    for (name, from, to) in &is.states {
        // A state that was at the same value before, but goes to another one now.
        let before = was.states.iter().find(|(known, ..)| known == name);
        if let Some((_, was_from, was_to)) = before
            && was_from == from
            && was_to != to
        {
            found.push(Found::whole(
                What::State,
                name,
                Some(was_to.clone()),
                Some(to.clone()),
            ));
        }
    }
    found
}

/// Something that people can do, and for each of its actions what it does without the view that it is about, and that view.
type Move = (Vec<Action>, Vec<(String, Option<NodeId>)>);

fn all_moves(stage: &mut Stage, limits: &Limits) -> Vec<Move> {
    let moves = moves(stage.session(), limits);
    let mut all = Vec::new();
    for actions in moves {
        let mut parts = Vec::new();
        for action in &actions {
            let target = match action {
                Action::Click(target)
                | Action::ContextMenu(target)
                | Action::Hover(target)
                | Action::Focus(target) => target,
                Action::Type(Some(target), _) => target,
                _ => {
                    parts.push((action.to_string(), None));
                    continue;
                }
            };
            let text = action.to_string().replacen(&target.to_string(), "", 1);
            parts.push((text, stage.session().find(target).first().copied()));
        }
        all.push((actions, parts));
    }
    all
}

/// What people can do in both versions, in the words of each. What only one of them has is told, if nothing about the view explains
/// that.
fn matching(
    (old, new): (&mut Stage, &mut Stage),
    both: &Both,
    limits: &Limits,
    when: &When,
    walked: &mut Walked,
) -> Vec<(Vec<Action>, Vec<Action>)> {
    let mut after = all_moves(new, limits);
    let mut pairs = Vec::new();
    let mut found = Vec::new();
    // A view that is new or gone was told, with all that people can do with it. So was one that is disabled now.
    let is_open = |parts: &[(String, Option<NodeId>)]| {
        let mut nodes = parts.iter().filter_map(|(_, node)| *node).peekable();
        nodes.peek().is_some()
            && nodes.all(|node| both.is_shared(node) && !both.told.contains(&node))
    };
    for (was, mut parts) in all_moves(old, limits) {
        for (_, node) in &mut parts {
            // One that is gone stands for itself, and is none of the new ones.
            *node = node.map(|node| both.nodes.get(&node).copied().unwrap_or(node));
        }
        if let Some(at) = after.iter().position(|(_, other)| *other == parts) {
            pairs.push((was, after.remove(at).0));
        } else if let [Action::Wait(_)] = was[..]
            && let Some(at) = after
                .iter()
                .position(|(is, _)| matches!(is[..], [Action::Wait(_)]))
        {
            // The program goes on by itself, but at another time.
            let is = after.remove(at).0;
            found.push(Found::whole(
                What::Action,
                "",
                Some(When::text(&was)),
                Some(When::text(&is)),
            ));
            pairs.push((was, is));
        } else if is_open(&parts) {
            found.push(Found::whole(What::Action, "", Some(When::text(&was)), None));
        }
    }
    for (is, parts) in after {
        if is_open(&parts) {
            found.push(Found::whole(What::Action, "", None, Some(When::text(&is))));
        }
    }
    walked.add_new(found, when);
    pairs
}
