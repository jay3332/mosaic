//! The cells of components and what they are when nothing has set them: contexts, sizes, the window and the theme.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::TEXT_SIZES;
use mosaic_base::Symbol;
use mosaic_ir::stacks::{PileId, Window};
use mosaic_ir::{CellId, CellKind, Program, ThemeId, Ty, TyId};
use mosaic_solver::{Formula, Term};

use super::{Cells, IssueKind, Leaf, Machine, Moment, Origin, Rounded, Updated};
use crate::math::{Range, is_false};
use crate::scope::{Instance, Scope};
use crate::value::Value;

/// Where text has only its usual size.
pub(super) const USUAL_TEXT: std::ops::Range<u8> = 0..1;

/// The sizes of text that the person can choose on one of the targets, steps of [`TEXT_SIZES`]. A component without an app may be used in one
/// where they can.
pub(crate) fn text_sizes(program: &Program) -> std::ops::Range<u8> {
    let has_sizes = |target: &Symbol| mosaic_abi::has_text_sizes(target.as_str());
    let follows = program.app.as_ref().is_none_or(|app| {
        app.follows_text_size && (app.targets.is_empty() || app.targets.iter().any(has_sizes))
    });
    if follows {
        0..TEXT_SIZES.len() as u8
    } else {
        USUAL_TEXT
    }
}

impl Machine<'_> {
    pub(super) fn join_cells(&mut self, when: &Formula, a: &Cells, b: &Cells) -> Cells {
        if Rc::ptr_eq(a, b) {
            return a.clone();
        }
        let mut all = HashMap::new();
        let mut keys: Vec<_> = a.keys().chain(b.keys()).copied().collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let (scope, _) = a.get(&key).or(b.get(&key)).expect("from one of them");
            let scope = scope.clone();
            let mut value = |cells: &Cells| match cells.get(&key) {
                Some((_, value)) => value.clone(),
                None => self.start_of(&scope, key.1),
            };
            let (x, y) = (value(a), value(b));
            let joined = self.join(when, x, y);
            all.insert(key, (scope, joined));
        }
        Rc::new(all)
    }

    /// The value of a cell before the code that runs changed it.
    pub(super) fn start_of(&mut self, scope: &Scope, cell: CellId) -> Value {
        let cells = std::mem::take(&mut self.cells);
        let value = self.with_first_services(|m| m.cell(scope, cell));
        self.cells = cells;
        value
    }

    /// The value of a cell now.
    pub fn cell(&mut self, scope: &Scope, id: CellId) -> Value {
        let comp = &self.program.comps[scope.instance().comp];
        let cell = &comp.cells[id];
        let home = scope.home(cell.block);
        if let Some((_, value)) = self.cells.get(&(home.id(), id)) {
            return value.clone();
        }
        if comp.kept.contains(id.0 as usize) && !matches!(self.updated, Updated::Now) {
            return self.updated_value(&home, id);
        }
        if let CellKind::Service(service, index) = cell.kind {
            return self.service_cell(service, index);
        }
        if matches!(cell.kind, CellKind::Environment(name) if name == "dark") {
            // That of the theme in force for the code that asks.
            return Value::Bool(self.dark_at(Some(scope)));
        }
        // While code has changed cells, what is computed from them isn't what it was.
        let changed = (!self.cells.is_empty() || self.have_services_changed())
            && matches!(cell.kind, CellKind::Computed(_) | CellKind::Let(_));
        if !changed {
            let known = home.0.values.borrow().get(&id).cloned();
            if let Some((value, issues)) = known {
                self.raise(&issues);
                return value;
            }
        }
        let (value, issues) = self.isolated(|m| m.start_value(&home, id));
        self.raise(&issues);
        if !changed {
            home.0
                .values
                .borrow_mut()
                .insert(id, (value.clone(), Rc::new(issues)));
        }
        value
    }

    /// A `let` of a view for a function that runs in a turn: what the views were updated with last.
    fn updated_value(&mut self, home: &Scope, id: CellId) -> Value {
        let updated = std::mem::take(&mut self.updated);
        let (then, was_before) = match &updated {
            Updated::Before => (Moment::default(), true),
            Updated::Then(then) => (then.clone(), false),
            Updated::Now | Updated::Sometime => {
                self.updated = updated;
                let ty = self.program.comps[home.instance().comp].cells[id].ty;
                return self.any("what the views were updated with last", ty);
            }
        };
        let (value, issues) = self.isolated(|m| m.at_moment(&then, |m| m.cell(home, id)));
        self.updated = updated;
        if was_before {
            let (stops, others): (Vec<_>, Vec<_>) = issues
                .into_iter()
                .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
            let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
            let never = self.path.clone() & stops;
            if !is_false(&never) {
                self.never.push(never);
            }
            self.raise(&others);
        } else {
            self.raise(&issues);
        }
        value
    }

    fn start_value(&mut self, home: &Scope, id: CellId) -> Value {
        let instance = home.instance().clone();
        let cell = &self.program.comps[instance.comp].cells[id];
        match &cell.kind {
            CellKind::Computed(code) | CellKind::Let(code) => {
                self.with_theme(home.0.theme.clone(), |m| m.code(code, Some(home)))
            }
            CellKind::Context(context) => {
                if let Some(value) = instance.around.contexts.get(context) {
                    return value.clone();
                }
                let is_direction = self.program.is_direction(*context);
                let context = &self.program.contexts[*context];
                if is_direction {
                    // Nothing around it has a direction of its own. That of the window can be both, so this is about every place.
                    return self.code(&context.default, None);
                }
                self.outside_value(context.name.as_str(), context.ty)
            }
            CellKind::SelfWidth => Value::Num(self.instance_size(&instance, true)),
            CellKind::SelfHeight => Value::Num(self.instance_size(&instance, false)),
            CellKind::SelfIs(_) => {
                self.changing.push((home.clone(), id));
                self.outside_value(&instance.name(cell.name.as_str()), cell.ty)
            }
            CellKind::Environment(name)
                if self.program.comps[instance.comp].implements.is_some() =>
            {
                self.environment_of_service(*name, cell.ty)
            }
            CellKind::Environment(name) => self.environment_cell(*name, cell.ty),
            CellKind::Service(service, index) => self.service_cell(*service, *index),
            CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_) => {
                self.changing.push((home.clone(), id));
                self.outside_value(&instance.name(cell.name.as_str()), cell.ty)
            }
            CellKind::Prop => {
                let path = instance.name(cell.name.as_str());
                if self.scene.passed_is_plain {
                    self.scene.passed.push(path.as_str().into());
                }
                if instance.path.is_empty() {
                    return self.input(&path, cell.ty);
                }
                self.outside_value(&path, cell.ty)
            }
            CellKind::Item | CellKind::Bound | CellKind::SlotParam => {
                self.outside_value(&instance.name(cell.name.as_str()), cell.ty)
            }
        }
    }

    /// Width or height of the root of an instance.
    pub fn instance_size(&mut self, instance: &Rc<Instance>, sideways: bool) -> Term {
        let slot = &instance.size[usize::from(!sideways)];
        if let Some(known) = slot.get() {
            return known.clone();
        }
        let name = instance.size_name(sideways);
        let size = match &self.origin {
            Origin::Example(leaves) => match leaves.get(&name) {
                Some(Leaf::Number(size)) => size.clone().into(),
                _ => Term::zero(),
            },
            Origin::Unknown => self.g.cx.real(&name, Range::from(0)),
        };
        // The one that is looked at gets a size of the window. Those inside can get a seventh of it.
        if !instance.path.is_empty() && size.as_constant().is_none() {
            self.computed.insert(size.clone(), Rounded::InLayout);
        }
        slot.set(size.clone()).expect("not known yet");
        self.size_later(instance, sideways, size.clone());
        size
    }

    /// A fact about the window or the settings of the person who uses it.
    pub fn environment_cell(&mut self, name: Symbol, ty: TyId) -> Value {
        if let Some(value) = self.environment.cells.get(&name) {
            return value.clone();
        }
        let value = match name.as_str() {
            "window.width" => Value::Num(self.g.window.0.clone()),
            "window.height" => Value::Num(self.g.window.1.clone()),
            "dark" => Value::Bool(self.find_dark(ty)),
            "window.active" => {
                let visible = self.environment_cell(Symbol::new("window.visible"), ty);
                let active = self.outside_value("window.active", ty);
                Value::Bool(self.truth(&visible) & self.truth(&active))
            }
            other => self.outside_value(other, ty),
        };
        self.environment.cells.insert(name, value.clone());
        value
    }

    /// The same for a service, for which a window is visible or active if any of them is.
    fn environment_of_service(&mut self, name: Symbol, ty: TyId) -> Value {
        let other = match name.as_str() {
            "window.visible" => "window.visible of another window",
            "window.active" => "window.active of another window",
            "window.full_screen" => "window.full_screen of another window",
            _ => return self.environment_cell(name, ty),
        };
        let here = self.environment_cell(name, ty);
        let other = self.environment_cell(Symbol::new(other), ty);
        Value::Bool(self.truth(&here) | self.truth(&other))
    }

    /// Whether the window runs from right to left.
    pub(crate) fn window_rtl(&mut self) -> Formula {
        let program = self.program;
        let mut contexts = program.contexts.iter_enumerated();
        let ty = contexts.find_map(|(id, context)| match program.types.get(context.ty) {
            Ty::Optional(way) if program.is_direction(id) => Some(*way),
            _ => None,
        });
        let Some(ty) = ty else {
            return Formula::FALSE;
        };
        let value = self.environment_cell(Symbol::new("direction"), ty);
        self.case_of(&value, 1).0
    }

    /// The themes that a window may have.
    pub fn themes(&mut self) -> Rc<Vec<(Formula, PileId)>> {
        if self.environment.themes.is_empty() {
            let window = |is_dark| self.stacks.window(Window::new(false, is_dark));
            let usual: Vec<PileId> = match &self.program.app {
                Some(app) => {
                    let is_terminal = app.targets.iter().any(|target| target == "terminal");
                    let has_terminal = is_terminal && self.has_cells;
                    let has_window = !has_terminal || app.targets.len() > 1;
                    let kinds = [(has_window, false), (has_terminal, true)];
                    let kinds = kinds.into_iter().filter(|(is_there, _)| *is_there);
                    let windows = kinds.flat_map(|(_, is_terminal)| {
                        [false, true].map(|is_dark| Window::new(is_terminal, is_dark))
                    });
                    let windows = windows.map(|window| self.stacks.window(window));
                    let around = self.worked_out.themes_around(self.program, self.shown);
                    let around = around
                        .into_iter()
                        .map(|id| self.stacks.on(window(false), id, None));
                    windows.chain(around).collect()
                }
                None => {
                    // Their sizes are cells of a terminal, so only an app for terminals has them.
                    let usual = self.program.usual;
                    let in_windows = |id: &ThemeId| {
                        [usual.light, usual.dark].contains(id)
                            || ![usual.terminal, usual.terminal_dark].contains(id)
                                && !self.program.hidden_themes.contains(id)
                    };
                    let all = self.program.themes.indices().filter(in_windows);
                    let pile = |id| self.stacks.on(window(false), id, None);
                    all.map(pile).collect()
                }
            };
            // Each size of text that the person can have has themes of its own.
            let steps = self.environment.text_sizes.clone();
            let all = steps.flat_map(|step| usual.iter().map(move |pile| (*pile, step)));
            let mut all: Vec<PileId> = all
                .map(|(pile, step)| self.stacks.sized(pile, step))
                .collect();
            let mut seen = HashSet::new();
            all.retain(|pile| seen.insert(*pile));
            let mut left = Formula::TRUE;
            let mut themes = Vec::new();
            for pile in all.iter().skip(1) {
                let name = self.stacks.name(self.program, *pile);
                let bool = mosaic_ir::TypeTable::BOOL;
                let value = self.outside_value(&format!("theme {name}"), bool);
                let this = self.truth(&value);
                themes.push((left.clone() & &this, *pile));
                left = left & !this;
            }
            themes.extend(all.first().map(|pile| (left, *pile)));
            self.environment.themes = Rc::new(themes);
        }
        self.environment.themes.clone()
    }

    /// When the text has which size, a step of [`TEXT_SIZES`]. Nothing if it always has the usual one.
    pub fn text_sizes(&mut self) -> Vec<(u8, Formula)> {
        let steps = self.environment.text_sizes.clone();
        if steps == USUAL_TEXT {
            return Vec::new();
        }
        let themes = self.themes();
        let when = |step: u8| {
            let of_size = themes
                .iter()
                .filter(|(_, pile)| self.stacks.step(*pile) == step);
            (step, Formula::or(of_size.map(|(when, _)| when.clone())))
        };
        steps.map(when).collect()
    }

    /// `dark` is the token `look.dark` of the theme in use.
    fn find_dark(&mut self, ty: TyId) -> Formula {
        let tokens = self.program.tokens.iter_enumerated();
        let token = tokens.into_iter().find(|(_, t)| t.name == "look.dark");
        let value = match token.map(|(id, _)| id) {
            Some(id) => self.token(id),
            None => self.outside_value("dark", ty),
        };
        self.truth(&value)
    }

    /// Whether the dark theme is in use.
    pub fn dark(&mut self) -> Formula {
        let value = self.environment_cell(Symbol::new("dark"), mosaic_ir::TypeTable::BOOL);
        self.truth(&value)
    }

    /// Sets a cell.
    pub fn write_cell(&mut self, scope: &Scope, id: CellId, value: Value) {
        let comp = &self.program.comps[scope.instance().comp];
        let home = scope.home(comp.cells[id].block);
        if comp.implements.is_some() {
            self.services_change();
        }
        let effects = self.effects.clone();
        effects.write(self, &home, id, &value);
        self.write_cell_quietly(&home, id, value);
    }

    pub(super) fn write_cell_quietly(&mut self, scope: &Scope, id: CellId, value: Value) {
        let comp = &self.program.comps[scope.instance().comp];
        let home = scope.home(comp.cells[id].block);
        self.touched.push((home.clone(), id));
        Rc::make_mut(&mut self.cells).insert((home.id(), id), (home, value));
    }

    /// Cells that code has changed since the start, with their values now.
    pub fn written(&self) -> impl Iterator<Item = (&Scope, CellId, &Value)> {
        self.cells
            .iter()
            .map(|((_, cell), (scope, value))| (scope, *cell, value))
    }

    /// Forgets what code has changed.
    pub fn forget_written(&mut self) {
        self.cells = Rc::default();
        self.services.start_again();
    }
}
