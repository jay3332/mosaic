//! Reading what isn't simply there: computed values, facts about the surroundings, tokens and constants.

use std::rc::Rc;

use mosaic_base::{Idx, Symbol};
use mosaic_ir::{BlockId, CellId, CellKind, EnumId, GlobalId, StructId};

use super::Runtime;
use crate::code::bits;
use crate::context::Outside;
use crate::exec::to_text;
use crate::instance::{GIVEN, NO_VALUE, Scope};
use crate::plan::{Environment, Part, Quick};
use crate::value::identical_in;
use crate::views::Root;
use crate::{Code, Trap, Value};

/// A constant of a module.
#[derive(Default)]
pub(super) enum Global {
    #[default]
    Unknown,
    Running,
    Known(Value),
}

impl Runtime {
    /// The value of a cell as code in a block sees it.
    pub(crate) fn read_cell(&mut self, scope: &Rc<Scope>, cell: CellId) -> Result<Value, Trap> {
        let program = self.program.clone();
        let comp = scope.plan.comp;
        let place = self.facts.places[comp][cell];
        let home = scope.at_block(place.block.unwrap_or(BlockId(0)));
        let slot = &home.cells[place.index as usize];
        match &program.comps[comp].cells[cell].kind {
            // A property with an argument, or anything while pixels are computed.
            _ if slot.seen.get() == GIVEN => Ok(slot.value.borrow().clone()),
            CellKind::Service(service, index) => {
                let instance = self.service_for(Some(scope), *service)?;
                self.read_service_cell(&instance, *index)
            }
            CellKind::Context(context) => {
                let cell = self.context_for(Some(scope), *context)?;
                let value = cell.value.borrow().clone();
                Ok(value)
            }
            CellKind::SelfWidth => Ok(Value::Float(self.size_of(scope).0)),
            CellKind::SelfHeight => Ok(Value::Float(self.size_of(scope).1)),
            CellKind::SelfIs(what) => {
                let state = scope.inst().state.get();
                Ok(Value::Bool(state & (1 << *what as u8) != 0))
            }
            CellKind::Environment(name) => self.environment(scope, *name),
            _ => {
                self.refresh_here(home, cell, place.index)?;
                let value = slot.value.borrow().clone();
                Ok(value)
            }
        }
    }

    /// The value of a computed cell, if it is known without working it out.
    pub(crate) fn known_cell(&self, scope: &Rc<Scope>, cell: CellId) -> Option<Value> {
        let place = self.facts.places[scope.plan.comp][cell];
        let home = scope.at_block(place.block.unwrap_or(BlockId(0)));
        let slot = &home.cells[place.index as usize];
        let ran = slot.seen.get();
        let is_current = match &home.plan.lazy[cell] {
            Some(lazy) if ran != GIVEN => {
                let is_checked = slot.checked.get() == self.now.now();
                ran != 0
                    && !slot.has_no_value()
                    && (is_checked || !self.any_since(home, &lazy.piece.deps, ran))
            }
            _ => true,
        };
        is_current.then(|| slot.value.borrow().clone())
    }

    /// Brings a cell up to date if it is computed, for somebody who wants to know whether it has changed. If its code stops, that is a change
    /// too, and the program goes on: only those who read the value need it.
    pub(super) fn refresh(&mut self, scope: &Rc<Scope>, cell: CellId) -> Result<(), Trap> {
        let comp = scope.plan.comp;
        match self.program.comps[comp].cells[cell].kind {
            CellKind::Service(service, index) => {
                let instance = self.service_for(Some(scope), service)?;
                match self.service_cell(&instance, index) {
                    Some(cell) => self.refresh(&instance, cell),
                    None => Ok(()),
                }
            }
            CellKind::Prop | CellKind::Computed(_) | CellKind::Let(_) => {
                let place = self.facts.places[comp][cell];
                let home = scope.at_block(place.block.unwrap_or(BlockId(0)));
                // Nobody has read one whose code never ran.
                if home.cells[place.index as usize].seen.get() == 0
                    || self.still_stops(home, cell, place.index)?
                {
                    return Ok(());
                }
                match self.refresh_here(home, cell, place.index) {
                    Err(trap) if trap.code() == Code::Interrupted => Err(trap),
                    _ => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    /// Whether a computed value has none, and its code would stop again at the same place.
    fn still_stops(&mut self, home: &Rc<Scope>, cell: CellId, index: u16) -> Result<bool, Trap> {
        let slot = &home.cells[index as usize];
        if !slot.has_no_value() {
            return Ok(false);
        }
        if slot.checked.get() != self.now.now() | NO_VALUE {
            let lazy = home.plan.lazy[cell].clone();
            let deps = lazy.as_ref().map_or(&[][..], |lazy| &lazy.piece.deps);
            if self.has_changed(home, deps, slot.seen.get())? {
                return Ok(false);
            }
            slot.checked.set(self.now.now() | NO_VALUE);
        }
        Ok(true)
    }

    fn refresh_here(&mut self, home: &Rc<Scope>, cell: CellId, index: u16) -> Result<(), Trap> {
        let slot = &home.cells[index as usize];
        let ran = slot.seen.get();
        if ran == GIVEN || ran != 0 && slot.checked.get() == self.now.now() {
            return Ok(());
        }
        let Some(lazy) = home.plan.lazy[cell].clone() else {
            return Ok(());
        };
        let had_value = !slot.has_no_value();
        if ran != 0 && had_value && !self.has_changed(home, &lazy.piece.deps, ran)? {
            slot.checked.set(self.now.now());
            return Ok(());
        }
        // Its code belongs to the instance, whatever theme the view around the reader has.
        let theme = std::mem::take(&mut self.theme_now);
        let value = self.evaluate(&lazy.piece.code, home);
        self.theme_now = theme;
        let value = match value {
            Ok(value) => value,
            Err(trap) => {
                if ran != 0 {
                    slot.seen.set(self.now.now());
                    if had_value {
                        slot.changed.set(self.now.next());
                    }
                    slot.checked.set(self.now.now() | NO_VALUE);
                }
                return Err(trap);
            }
        };
        slot.seen.set(self.now.now());
        if ran == 0 {
            // Whoever has read it saw this value.
            slot.value.replace(value);
        } else if !had_value || !identical_in(home.is_opaque(index), &slot.value.borrow(), &value) {
            slot.value.replace(value);
            slot.changed.set(self.now.next());
        }
        slot.checked.set(self.now.now());
        Ok(())
    }

    /// The value of a cell that a service shows to others.
    pub(crate) fn read_service_cell(
        &mut self,
        instance: &Rc<Scope>,
        index: u32,
    ) -> Result<Value, Trap> {
        match self.service_cell(instance, index) {
            Some(cell) => self.read_cell(instance, cell),
            None => Err(Trap::new(
                Code::Unsupported,
                "the implementation of a service lacks a value",
            )),
        }
    }

    fn service_cell(&self, instance: &Scope, index: u32) -> Option<CellId> {
        let implements = self.program.comps[instance.plan.comp].implements.as_ref()?;
        implements.cells.get(index as usize).copied()
    }

    /// Width and height of an instance. While they are unknown, those of the window.
    pub(super) fn size_of(&self, scope: &Scope) -> (f64, f64) {
        let inst = scope.inst();
        if inst.is_sized.get() {
            return inst.size.get();
        }
        let around = &self.around(inst.window);
        (around.width, around.height)
    }

    fn environment(&mut self, scope: &Rc<Scope>, name: Symbol) -> Result<Value, Trap> {
        let around = self.around(scope.inst().window);
        let is_service = self.program.comps[scope.plan.comp].implements.is_some();
        let sight = if is_service {
            self.sight_anywhere()
        } else {
            around.sight
        };
        Ok(match Environment::named(name) {
            Some(Environment::Width) => Value::Float(around.width),
            Some(Environment::Height) => Value::Float(around.height),
            Some(Environment::Visible) => Value::Bool(sight.is_visible()),
            Some(Environment::Active) => Value::Bool(sight.is_active()),
            Some(Environment::FullScreen) => Value::Bool(sight.is_full),
            Some(Environment::Dark) => Value::Bool(self.is_dark(Some(scope))?),
            Some(Environment::ReducedMotion) => Value::Bool(around.reduced_motion),
            Some(Environment::CanHover) => Value::Bool(around.can_hover),
            Some(Environment::Direction) => Value::case(u32::from(around.rtl), []),
            Some(Environment::Locale) => self.locale(),
            Some(Environment::Fonts) => Value::Int(around.fonts),
            Some(Environment::StorageProblem) => {
                (self.storage.known.map(|why| Value::case(why as u32, []))).into()
            }
            Some(Environment::Typing) => Value::Bool(sight.is_typing),
            None => Value::Void,
        })
    }

    /// Takes back the value of an `async computed`, so that it starts again.
    pub(crate) fn reload(&mut self, scope: &Rc<Scope>, cell: CellId) {
        let instance = scope.instance();
        let Some(at) = instance.plan.loads.iter().position(|load| load.id == cell) else {
            return;
        };
        if let Some(load) = instance.inst().loads.borrow_mut().get_mut(at) {
            load.asked = true;
        }
        if !instance.gone.get() {
            instance.flag(crate::instance::Flags::LOADS);
        }
    }

    /// The value of a constant.
    pub(crate) fn global(&mut self, id: GlobalId) -> Result<Value, Trap> {
        match &self.globals[id.index()] {
            Global::Known(value) => return Ok(value.clone()),
            Global::Running => return Err(Trap::new(Code::TooDeep, "a constant needs itself")),
            Global::Unknown => {}
        }
        self.globals[id.index()] = Global::Running;
        let program = self.program.clone();
        let value = self.run_code(None, &program.globals[id].value);
        // Whoever uses it after it has failed is told the same again.
        self.globals[id.index()] = value.clone().map_or(Global::Unknown, Global::Known);
        value
    }

    /// Runs pure code that isn't part of anything that is prepared.
    pub(super) fn run_code(
        &mut self,
        scope: Option<&Rc<Scope>>,
        code: &mosaic_ir::Code,
    ) -> Result<Value, Trap> {
        self.run_expr(scope, &code.locals, &code.expr)
    }

    pub(super) fn run_expr(
        &mut self,
        scope: Option<&Rc<Scope>>,
        locals: &mosaic_base::IndexVec<mosaic_ir::LocalId, mosaic_ir::Local>,
        expr: &mosaic_ir::Expr,
    ) -> Result<Value, Trap> {
        let program = self.program.clone();
        if let Some(value) = crate::compile::constant::value(&program, expr) {
            return Ok(value);
        }
        let source = crate::compile::Source {
            program: &program,
            facts: &self.facts,
        };
        let home = scope.map(|scope| (scope.plan.comp, scope.block));
        let chunk = Rc::new(crate::compile::expression(source, home, locals, expr));
        self.call_chunk(chunk, scope.cloned(), &[], &mut [], &mut Outside::Nothing)
    }

    /// Evaluates the default of a field of a struct.
    pub(crate) fn field_default(&mut self, id: StructId, field: usize) -> Result<Value, Trap> {
        let program = self.program.clone();
        let code = program.structs[id].fields[field]
            .default
            .as_ref()
            .expect("the field has a default");
        self.run_code(None, code)
    }

    /// The same for a part of a case of an enum.
    pub(crate) fn part_default(
        &mut self,
        id: EnumId,
        case: u32,
        part: usize,
    ) -> Result<Value, Trap> {
        let program = self.program.clone();
        let code = program.enums[id].cases[case as usize].default_of(part);
        self.run_code(None, code.expect("the part has a default"))
    }

    /// The value of a property of a service, by name.
    pub(crate) fn property(&self, scope: &Rc<Scope>, name: &str) -> Value {
        let comp = &self.program.comps[scope.plan.comp];
        let cell = comp
            .member(Symbol::new(name))
            .expect("the service has this property");
        let index = self.facts.places[scope.plan.comp][cell].index;
        scope.instance().cells[index as usize]
            .value
            .borrow()
            .clone()
    }

    /// Runs prepared code.
    pub(crate) fn evaluate(&mut self, code: &Quick, scope: &Rc<Scope>) -> Result<Value, Trap> {
        match code {
            Quick::Value(value) => Ok(value.clone()),
            Quick::Cell { hops, index } => Ok(scope.slot(*hops, *index).value.borrow().clone()),
            Quick::Text {
                hops, index, how, ..
            } => {
                self.go_deeper()?;
                let bits = bits(&scope.slot(*hops, *index).value.borrow());
                Ok(to_text(*how, bits))
            }
            Quick::Chunk(chunk) => self.call_chunk(
                chunk.clone(),
                Some(scope.clone()),
                &[],
                &mut [],
                &mut Outside::Nothing,
            ),
            Quick::Given(_) => unreachable!("only calls that functions make have given values"),
        }
    }

    /// Runs a piece of code in a view, and notes when.
    pub(crate) fn run_part(
        &mut self,
        part: &Part,
        scope: Option<&Rc<Scope>>,
        root: Option<&Rc<Root>>,
    ) -> Result<Value, Trap> {
        if let Quick::Given(index) = part.code {
            return Ok(root.map_or(Value::Void, |root| root.given(index)));
        }
        let Some(scope) = scope else {
            let Quick::Value(value) = &part.code else {
                unreachable!("code of a view belongs to a component")
            };
            return Ok(value.clone());
        };
        let value = self.evaluate(&part.code, scope)?;
        self.note_run(scope, part.at);
        Ok(value)
    }

    /// A piece of code in a view has just run.
    pub(crate) fn note_run(&self, scope: &Rc<Scope>, at: u16) {
        if let Some(ran) = scope.ran.get(at as usize) {
            if self.is_traced() {
                self.trace_run(scope, at, ran.seen.get());
            }
            ran.seen.set(self.now.now());
            ran.due.set(crate::instance::Due::No);
        }
    }
}
