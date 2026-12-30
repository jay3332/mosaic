//! The state of a running program by itself, and starting a program with it, which can be another version of the program.
//!
//! A [`Snapshot`] has the cells of every instance under the [path](super::names) of the instance. A new instance looks for its path there
//! before it makes its first values, so it begins with the old state: nothing runs twice, and a `watch` doesn't see a change. Whatever is
//! under way has no form outside of the program that runs it: tasks are gone, and `mount`s run again.

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::{BlockId, CellId, CellKind, CompKind, FuncId};
use mosaic_scene::Point;

use super::Runtime;
use super::windows::Window;
use crate::context::Outside;
use crate::data::Data;
use crate::instance::Scope;
use crate::views::scopes_in;
use crate::{Cx, Trap, Value};

/// The state of a program at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Services and components in the order in which they are found: services of the whole program, then what windows show.
    pub instances: Vec<InstanceState>,
    /// The view that has the focus.
    pub focus: Option<String>,
    /// Views that were scrolled, and how far.
    pub scrolled: Vec<(String, Point)>,
}

/// What one instance has.
#[derive(Clone, Debug, PartialEq)]
pub struct InstanceState {
    /// Its component and everything around it, like `App/List/["a"]/Row`.
    pub path: String,
    /// Its component.
    pub component: Symbol,
    /// Its cells in the order of the source, except for computed ones that nobody has read or whose code would stop the program.
    pub cells: Vec<CellState>,
}

/// A cell with its value.
#[derive(Clone, Debug, PartialEq)]
pub struct CellState {
    /// Its name.
    pub name: Symbol,
    /// What it is.
    pub kind: CellRole,
    /// Its type, as in the source.
    pub ty: String,
    /// Its value for people, as it would be written in the program.
    pub shown: String,
    /// Its value, if that means something outside of the program that runs.
    pub data: Option<Data>,
    /// For [`CellRole::Load`]: what it was loaded for.
    pub inputs: Option<Vec<Data>>,
}

/// What a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellRole {
    /// `property`
    Property,
    /// `state`
    State,
    /// `computed`
    Computed,
    /// `async computed`
    Load,
    /// The last value of an `async computed`.
    Last,
}

/// What became of a [`Snapshot`] in a new program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Restored {
    /// How many cells have their old value.
    pub kept: usize,
    /// Those that start again.
    pub lost: Vec<Lost>,
    /// Why code of the old program has stopped when it was ended. The new one goes on all the same.
    pub stops: Vec<Trap>,
}

/// Something of a [`Snapshot`] that has no place any more.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    /// The instance.
    pub path: String,
    /// The cell, or nothing for all of them.
    pub cell: Option<Symbol>,
    /// Why, for people.
    pub why: String,
}

/// A snapshot that new instances get their state from.
#[derive(Debug, Default)]
pub(crate) struct Keeping {
    /// Those with the same path, in the order of the tree.
    instances: BTreeMap<String, VecDeque<InstanceState>>,
    /// Finished loads stay finished, because the code is the same.
    with_loads: bool,
    restored: Restored,
}

impl Snapshot {
    /// The value of a cell of the first instance with this path.
    pub fn cell(&self, path: &str, name: &str) -> Option<&CellState> {
        let instance = self.instances.iter().find(|i| i.path == path)?;
        instance.cells.iter().find(|c| c.name.as_str() == name)
    }
}

impl Runtime {
    /// Everything that the program has in its cells now.
    pub fn snapshot(&mut self) -> Snapshot {
        self.want_names();
        let mut instances = Vec::new();
        for top in self.tops() {
            self.state_in(&top, &mut instances);
        }
        let (mut focus, mut scrolled) = (None, Vec::new());
        for window in self.windows().collect::<Vec<_>>() {
            let state = &self.windows[window as usize];
            focus = self.focus_in(state).or(focus);
            for view in state.nodes.iter().flatten() {
                if let Some((at, ..)) = state.scene.scroll_state(view.id)
                    && at != Point::default()
                    && let Some(path) = self.node_path(view)
                {
                    scrolled.push((path, at));
                }
            }
        }
        Snapshot {
            instances,
            focus,
            scrolled,
        }
    }

    fn state_in(&self, scope: &Rc<Scope>, found: &mut Vec<InstanceState>) {
        if scope.gone.get() {
            return;
        }
        if scope.inst.is_some() {
            let comp = &self.program.comps[scope.plan.comp];
            let is_gesture = matches!(comp.kind, CompKind::Gesture { .. });
            let cells = comp.cells.iter_enumerated();
            let cells = cells.filter_map(|(id, _)| self.cell_state(scope, id));
            let cells: Vec<_> = cells.collect();
            if !cells.is_empty() && !is_gesture {
                found.push(InstanceState {
                    path: self.path_of(scope),
                    component: comp.name,
                    cells,
                });
            }
        }
        for inner in scopes_in(scope) {
            self.state_in(&inner, found);
        }
    }

    fn cell_state(&self, scope: &Rc<Scope>, id: CellId) -> Option<CellState> {
        let place = self.facts.places[scope.plan.comp][id];
        if place.block.is_some_and(|block| block != BlockId(0)) {
            return None;
        }
        let cell = &self.program.comps[scope.plan.comp].cells[id];
        let slot = scope.cells.get(place.index as usize)?;
        if slot.has_no_value() {
            return None;
        }
        let kind = match &cell.kind {
            CellKind::Prop => CellRole::Property,
            CellKind::State(_) => CellRole::State,
            CellKind::Computed(_) if slot.seen.get() != 0 => CellRole::Computed,
            CellKind::Async { .. } => CellRole::Load,
            CellKind::LastValue(_) => CellRole::Last,
            _ => return None,
        };
        let value = slot.value.borrow();
        if matches!(*value, Value::Void) && kind == CellRole::Property {
            // Its default was never needed.
            return None;
        }
        Some(CellState {
            name: cell.name,
            kind,
            ty: mosaic_ir::print::ty(&self.program, cell.ty),
            shown: crate::value::show(&self.program, cell.ty, &self.told(scope, id, &value)),
            data: Data::of(&self.program, cell.ty, &value),
            inputs: (kind == CellRole::Load)
                .then(|| self.load_inputs(scope, id))
                .flatten(),
        })
    }

    /// What the last run of an `async computed` was started for.
    fn load_inputs(&self, scope: &Rc<Scope>, id: CellId) -> Option<Vec<Data>> {
        let at = scope.plan.loads.iter().position(|load| load.id == id)?;
        let loads = scope.inst().loads.borrow();
        let inputs = loads.get(at)?.inputs.as_ref()?;
        let cells = &self.program.comps[scope.plan.comp].cells;
        let of = |(cell, value): (&CellId, &Option<Value>)| {
            Data::of(&self.program, cells[*cell].ty, value.as_ref()?)
        };
        scope.plan.loads[at]
            .inputs
            .iter()
            .zip(inputs)
            .map(of)
            .collect()
    }

    /// New instances begin with the state that they had in a snapshot. If the program is the same, so do finished loads.
    pub(crate) fn keep(&mut self, snapshot: &Snapshot, with_loads: bool) {
        self.want_names();
        let mut keeping = Keeping {
            with_loads,
            ..Keeping::default()
        };
        for instance in &snapshot.instances {
            keeping
                .instances
                .entry(instance.path.clone())
                .or_default()
                .push_back(instance.clone());
        }
        self.keeping = Some(Box::new(keeping));
    }

    /// From now on, new instances are new. Says what has found its place.
    pub(crate) fn stop_keeping(&mut self) -> Restored {
        let Some(keeping) = self.keeping.take() else {
            return Restored::default();
        };
        let mut restored = keeping.restored;
        for (path, instances) in keeping.instances {
            let mut had_state = instances.iter().flat_map(|instance| &instance.cells);
            if had_state.any(|cell| cell.kind == CellRole::State) {
                restored.lost.push(Lost {
                    path,
                    cell: None,
                    why: "there is no such component any more".to_owned(),
                });
            }
        }
        restored
    }

    /// The old state of a new instance.
    pub(super) fn kept_for(&mut self, scope: &Rc<Scope>) -> Option<InstanceState> {
        self.keeping.as_ref()?;
        let path = self.path_of(scope);
        let keeping = self.keeping.as_mut()?;
        let same = keeping.instances.get_mut(&path)?;
        let found = same.pop_front();
        if same.is_empty() {
            keeping.instances.remove(&path);
        }
        if let Some(found) = &found {
            let cells = &self.program.comps[scope.plan.comp].cells;
            let is_there = |old: &CellState| {
                let mut states = cells
                    .iter()
                    .filter(|cell| matches!(cell.kind, CellKind::State(_)));
                states.any(|cell| cell.name == old.name)
            };
            let states = found.cells.iter().filter(|c| c.kind == CellRole::State);
            let gone = states.filter(|old| !is_there(old)).map(|old| Lost {
                path: path.clone(),
                cell: Some(old.name),
                why: "there is no such state any more".to_owned(),
            });
            keeping.restored.lost.extend(gone);
        }
        found
    }

    /// The old value of a state, if it still fits.
    pub(super) fn kept_state(
        &mut self,
        kept: &InstanceState,
        scope: &Rc<Scope>,
        index: u16,
    ) -> Option<Value> {
        let id = scope.plan.cells[BlockId(0)][index as usize];
        let program = self.program.clone();
        let cell = &program.comps[scope.plan.comp].cells[id];
        let is_it = |old: &&CellState| old.name == cell.name && old.kind == CellRole::State;
        // A new one, about which there is nothing to say.
        let old = kept.cells.iter().find(is_it)?;
        let ty = mosaic_ir::print::ty(&program, cell.ty);
        let value = if old.ty == ty {
            match &old.data {
                Some(data) => self.value_of(cell.ty, data),
                None => Err(format!("a `{ty}` belongs to the program that made it")),
            }
        } else {
            Err(format!("its type was `{}` and is `{ty}`", old.ty))
        };
        let restored = &mut self.keeping.as_mut()?.restored;
        match value {
            Ok(value) => {
                restored.kept += 1;
                Some(value)
            }
            Err(why) => {
                restored.lost.push(Lost {
                    path: kept.path.clone(),
                    cell: Some(cell.name),
                    why,
                });
                None
            }
        }
    }

    /// Takes the old result of an `async computed`, if it was for the same inputs. False if it has to run.
    pub(super) fn keep_load(
        &mut self,
        kept: &InstanceState,
        scope: &Rc<Scope>,
        at: usize,
    ) -> Result<bool, Trap> {
        if !self
            .keeping
            .as_ref()
            .is_some_and(|keeping| keeping.with_loads)
        {
            return Ok(false);
        }
        let (plan, program) = (scope.plan.clone(), self.program.clone());
        let (load, cells) = (&plan.loads[at], &program.comps[plan.comp].cells);
        let old = |kind: CellRole, id: CellId| {
            let mut old = kept.cells.iter();
            old.find(|old| old.kind == kind && old.name == cells[id].name)
        };
        let Some(old_load) = old(CellRole::Load, load.id) else {
            return Ok(false);
        };
        let is_done =
            matches!(&old_load.data, Some(Data::Enum(_, case, _)) if case.as_str() != "loading");
        let (Some(data), Some(old_inputs), true) = (&old_load.data, &old_load.inputs, is_done)
        else {
            return Ok(false);
        };
        let mut inputs = Vec::with_capacity(load.inputs.len());
        for (at, cell) in load.inputs.iter().enumerate() {
            let value = self.input_of_load(scope, *cell)?;
            let data = (value.as_ref()).and_then(|v| Data::of(&program, cells[*cell].ty, v));
            if data.is_none() || data.as_ref() != old_inputs.get(at) {
                return Ok(false);
            }
            inputs.push(value);
        }
        let Ok(value) = self.value_of(cells[load.id].ty, data) else {
            return Ok(false);
        };
        scope.cells[load.cell as usize].value.replace(value);
        if let Some(last) = load.last {
            let id = plan.cells[BlockId(0)][last as usize];
            let old = kept
                .cells
                .iter()
                .find(|old| old.kind == CellRole::Last && old.name == cells[id].name);
            if let Some(data) = old.and_then(|old| old.data.as_ref())
                && let Ok(value) = self.value_of(cells[id].ty, data)
            {
                scope.cells[last as usize].value.replace(value);
            }
        }
        scope.inst().loads.borrow_mut()[at].inputs = Some(inputs);
        Ok(true)
    }

    /// A value of a type of this program.
    ///
    /// # Errors
    /// Says what doesn't fit.
    pub(crate) fn value_of(&mut self, ty: mosaic_ir::TyId, data: &Data) -> Result<Value, String> {
        let mut cx = Cx {
            runtime: self,
            outside: Outside::Nothing,
            scope: None,
            func: FuncId(0),
            span: Default::default(),
        };
        data.to_value(&mut cx, ty)
    }

    /// The path of the view that has the focus in a window.
    pub(super) fn focus_in(&self, window: &Window) -> Option<String> {
        let focused = window.scene.focused()?;
        let mut views = window.nodes.iter().flatten();
        self.node_path(views.find(|view| view.id == focused)?)
    }

    /// Gives views the focus and the scroll offsets that they had. They must have been laid out.
    pub(crate) fn keep_places(&mut self, snapshot: &Snapshot) {
        if snapshot.focus.is_none() && snapshot.scrolled.is_empty() {
            return;
        }
        for window in self.windows().collect::<Vec<_>>() {
            // Each window has a focus of its own, which a snapshot doesn't tell apart.
            let of_app = self.windows[window as usize].of_app;
            let seat = of_app.and_then(|at| self.seat_of(at));
            let focus = seat.map_or(&snapshot.focus, |seat| &seat.focus).clone();
            let views: Vec<_> = self.windows[window as usize]
                .nodes
                .iter()
                .flatten()
                .cloned()
                .collect();
            for view in views {
                let Some(path) = self.node_path(&view) else {
                    continue;
                };
                let scene = self.scene_of(window);
                if let Some((_, at)) = snapshot.scrolled.iter().find(|(p, _)| *p == path) {
                    scene.scroll_to(view.id, *at);
                }
                if focus.as_ref() == Some(&path) {
                    scene.focus(Some(view.id), false);
                }
            }
        }
    }
}
