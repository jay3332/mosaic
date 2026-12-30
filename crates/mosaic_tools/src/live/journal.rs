//! What has happened in a program, for tools that ask what is different since they looked.

use std::collections::{HashSet, VecDeque};

use mosaic_interp::tools::Turn;
use mosaic_interp::value::{self, Value, differs};
use mosaic_ir::{CompId, Program, TyId};
use mosaic_live::{Changed, Difference, Differs, Happened, Moment, Sent};

use super::Origin;

/// So many entries are kept. A game has one for each frame, so this is about a minute of it.
const MOST: usize = 4096;

/// Turns of a program and what went out of it, in order. It is empty as long as nobody [adds](Self::add) anything.
#[derive(Default)]
pub struct Journal {
    /// The number of the last entry.
    last: u64,
    entries: VecDeque<Entry>,
}

struct Entry {
    number: u64,
    turns: Vec<Turn>,
    happened: Vec<Happened>,
}

impl Journal {
    /// The number of the last entry.
    pub fn last(&self) -> u64 {
        self.last
    }

    /// Adds what is new, if anything is.
    pub fn add(&mut self, turns: Vec<Turn>, happened: Vec<Happened>) {
        if turns.is_empty() && happened.is_empty() {
            return;
        }
        self.last += 1;
        if self.entries.len() == MOST {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            number: self.last,
            turns,
            happened,
        });
    }

    /// Forgets everything up to an entry, because nobody asks for it any more.
    pub fn forget(&mut self, until: u64) {
        while self
            .entries
            .front()
            .is_some_and(|entry| entry.number <= until)
        {
            self.entries.pop_front();
        }
    }

    /// Forgets all entries, but not how many there were. The turns of a program mean nothing to another one, also if it is only a new
    /// version.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Tells what has happened after an entry.
    pub(super) fn tell(
        &self,
        since: u64,
        program: &Program,
        origin: Origin<'_>,
        moment: &mut Moment,
    ) {
        let new = self.entries.iter().filter(|entry| entry.number > since);
        let turns: Vec<&Turn> = new.clone().flat_map(|entry| &entry.turns).collect();
        (moment.changed, moment.sent) = told(&turns, program, origin);
        let happened = new.flat_map(|entry| entry.happened.iter().cloned());
        let went = place_of(&turns).map(|what| Happened {
            kind: "went to".to_owned(),
            what,
        });
        moment.happened = happened.chain(went).collect();
    }
}

/// Whether a component isn't the library's.
fn is_own(program: &Program, origin: Origin<'_>, comp: CompId) -> bool {
    let path = &origin.sources.file(program.comps[comp].span.file).path;
    !path.starts_with("std/")
}

/// The names of the components that aren't the library's.
pub(super) fn own_names<'a>(program: &'a Program, origin: Origin<'_>) -> HashSet<&'a str> {
    let all = program.comps.iter_enumerated();
    let own = all.filter(|(comp, _)| is_own(program, origin, *comp));
    own.map(|(_, comp)| comp.name.as_str()).collect()
}

/// States and events of the program itself, out of all that happened.
pub(super) fn told(
    turns: &[&Turn],
    program: &Program,
    origin: Origin<'_>,
) -> (Vec<Changed>, Vec<Sent>) {
    struct State<'a> {
        path: &'a str,
        cell: &'a str,
        ty: TyId,
        from: &'a Value,
        to: &'a Value,
    }
    let is_own = |comp| is_own(program, origin, comp);
    let own = own_names(program, origin);
    let mut changed: Vec<State<'_>> = Vec::new();
    for change in turns.iter().flat_map(|turn| &turn.changes) {
        if !is_own(change.comp) {
            continue;
        }
        let (path, cell) = (change.path.as_str(), change.cell.as_str());
        match changed
            .iter_mut()
            .find(|c| c.path == path && c.cell == cell)
        {
            Some(state) => state.to = &change.values.1,
            None => changed.push(State {
                path,
                cell,
                ty: change.ty,
                from: &change.values.0,
                to: &change.values.1,
            }),
        }
    }
    let states = changed.into_iter().map(|state| {
        let parts = differs(program, state.ty, state.from, state.to);
        Changed {
            name: format!("{}.{}", short(state.path, &own), state.cell),
            path: state.path.to_owned(),
            parts: parts.into_iter().map(part).collect(),
        }
    });
    let states = states.filter(|state| !state.parts.is_empty()).collect();
    let mut sent: Vec<Sent> = Vec::new();
    for event in turns.iter().flat_map(|turn| &turn.sent) {
        if !is_own(event.comp) {
            continue;
        }
        let name = |event: &str| event.split('(').next().unwrap_or_default().to_owned();
        match sent.last_mut() {
            Some(last) if last.path == event.path && name(&last.event) == name(&event.event) => {
                last.event.clone_from(&event.event);
                last.before += 1;
            }
            _ => sent.push(Sent {
                name: short(&event.path, &own),
                path: event.path.clone(),
                event: event.event.clone(),
                before: 0,
            }),
        }
    }
    (states, sent)
}

fn part(value::Differs { at, kind }: value::Differs) -> Differs {
    let kind = match kind {
        value::Difference::Other { from, to } => Difference::Other { from, to },
        value::Difference::New { items, count } => Difference::New { items, count },
        value::Difference::Gone { items, count } => Difference::Gone { items, count },
    };
    Differs { at, kind }
}

/// Where the `router` of the library went, as it would be in the address of a browser.
fn place_of(turns: &[&Turn]) -> Option<String> {
    let changes = turns
        .iter()
        .rev()
        .flat_map(|turn| turn.changes.iter().rev());
    let mut places = changes
        .filter(|change| change.path == "service router" && change.cell.as_str() == "history");
    let last = |value: &Value| match value {
        Value::List(places) => places.iter().next_back(),
        _ => None,
    };
    let change = places.next()?;
    let (from, to) = (last(&change.values.0), last(&change.values.1)?);
    match to {
        Value::Str(place) if !from.is_some_and(|from| from == to) => Some(place.to_string()),
        _ => None,
    }
}

/// The path of an instance without what the library puts around it: `Row[2]` for `App/Page/Column/[2]/Row`, and only the name for a
/// service.
pub(super) fn short(path: &str, own: &HashSet<&str>) -> String {
    if let Some(service) = path.strip_prefix("service ") {
        return service.to_owned();
    }
    let mut keys = String::new();
    let mut name = "";
    for step in steps_of(path) {
        if step.starts_with('[') {
            keys.push_str(step);
        } else if own.contains(step.split('#').next().unwrap_or_default()) {
            name = step;
        }
    }
    // What the checker calls `App.Main` is the window of the app.
    let name = if name.is_empty() { path } else { name };
    format!("{name}{keys}")
}

/// The steps of a path. Keys can have anything in them.
fn steps_of(path: &str) -> Vec<&str> {
    let mut steps = Vec::new();
    let (mut start, mut depth, mut is_text, mut is_escaped) = (0, 0usize, false, false);
    for (at, c) in path.char_indices() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' if is_text => is_escaped = true,
            '"' => is_text = !is_text,
            _ if is_text => {}
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '/' if depth == 0 => {
                steps.push(&path[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    steps.push(&path[start..]);
    steps
}
