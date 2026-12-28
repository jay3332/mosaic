//! What components and services have: their states, properties and computed values.

use std::collections::HashSet;

use mosaic_interp::data::Data;
use mosaic_interp::tools::{CellRole, CellState, InstanceState, Session};
use mosaic_live::{Cell, CellKind, Instance};

use super::Origin;
use super::journal::{own_names, short};

/// So many instances are told. A list can have thousands.
const MOST: usize = 500;

/// How instances of the program are called.
struct Names<'a> {
    /// Of the components of the program itself.
    own: HashSet<&'a str>,
}

impl Names<'_> {
    fn is_own(&self, instance: &InstanceState) -> bool {
        self.own.contains(instance.component.as_str())
    }

    /// Whether somebody who writes this means the instance: with its whole path, with its name as tools show it, or with only that of its
    /// component.
    fn is_called(&self, instance: &InstanceState, name: &str) -> bool {
        let shown = || short(&instance.path, &self.own);
        instance.path == name || instance.component.as_str() == name || shown() == name
    }
}

/// What the instances with a name have, and how many more there are. For an empty name, it is the instances of the program itself that have
/// a state.
pub(super) fn tell(session: &mut Session, origin: Origin<'_>, name: &str) -> (Vec<Instance>, u32) {
    let instances = session.snapshot().instances;
    let names = Names {
        own: own_names(session.program(), origin),
    };
    let is_state = |cell: &CellState| matches!(cell.kind, CellRole::State | CellRole::Load);
    let is_asked = |instance: &&InstanceState| match name {
        "" => names.is_own(instance) && instance.cells.iter().any(is_state),
        name => names.is_called(instance, name),
    };
    let asked: Vec<_> = instances.iter().filter(is_asked).collect();
    let left_out = asked.len().saturating_sub(MOST);
    let told = asked.into_iter().take(MOST).map(|instance| Instance {
        name: short(&instance.path, &names.own),
        path: instance.path.clone(),
        cells: instance.cells.iter().filter_map(cell).collect(),
    });
    (told.collect(), left_out.try_into().unwrap_or(u32::MAX))
}

fn cell(cell: &CellState) -> Option<Cell> {
    let kind = match cell.kind {
        CellRole::State => CellKind::State,
        CellRole::Property => CellKind::Property,
        CellRole::Computed => CellKind::Computed,
        CellRole::Load => CellKind::Async,
        // It has a name that nobody has written.
        CellRole::Last => return None,
    };
    let count = cell.data.as_ref().and_then(|data| match data {
        Data::List(items) | Data::Set(items) => Some(items.len()),
        Data::Map(entries) => Some(entries.len()),
        _ => None,
    });
    Some(Cell {
        name: cell.name.to_string(),
        kind,
        ty: cell.ty.clone(),
        value: cell.shown.clone(),
        count,
    })
}

/// The whole path of a state for a name like `Board.filter` or `Row[2].draft`. A name without a component is a property, and stays as it is.
pub(super) fn find(
    session: &mut Session,
    origin: Origin<'_>,
    cell: &str,
) -> Result<String, String> {
    let Some((name, cell)) = cell.rsplit_once('.') else {
        return Ok(cell.to_owned());
    };
    let instances = session.snapshot().instances;
    let names = Names {
        own: own_names(session.program(), origin),
    };
    let called = instances.iter().filter(|one| names.is_called(one, name));
    let called: Vec<_> = called.collect();
    // What the program has itself goes before what the library has.
    let own = called.iter().copied().filter(|one| names.is_own(one));
    let own: Vec<_> = own.collect();
    let found = if own.is_empty() { &called } else { &own };
    match found[..] {
        [] => Err(format!("nothing on the screen is called `{name}`")),
        [one] => {
            let states = one.cells.iter().filter(|cell| cell.kind == CellRole::State);
            let states: Vec<&str> = states.map(|cell| cell.name.as_str()).collect();
            if !states.contains(&cell) {
                return Err(match &states[..] {
                    [] => format!("`{name}` has no state"),
                    states => {
                        let states = states.join("`, `");
                        format!("`{name}` has no state `{cell}`. It has `{states}`")
                    }
                });
            }
            Ok(format!("{}.{cell}", one.path))
        }
        [first, .., last] => {
            let shown = |one: &InstanceState| short(&one.path, &names.own);
            Err(format!(
                "{} components are called `{name}`, from `{}` to `{}`. Say which one",
                found.len(),
                shown(first),
                shown(last)
            ))
        }
    }
}
