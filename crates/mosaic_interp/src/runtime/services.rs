//! Services and contexts: who provides them, and when they are made.

use std::rc::Rc;

use mosaic_abi::Address;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::{CellId, CompId, ContextId, ServiceId};

use super::{Props, Runtime};
use crate::instance::{
    ContextCell, Entry, How, Inst, Level, Provided, Scope, context_in, service_in,
};
use crate::plan::CompPlan;
use crate::{Code, Trap, Value};

impl Runtime {
    /// The instance of a service that the code of an instance uses. Code outside of any instance has what the whole program has.
    pub(crate) fn service_for(
        &mut self,
        scope: Option<&Rc<Scope>>,
        service: ServiceId,
    ) -> Result<Rc<Scope>, Trap> {
        let Some(scope) = scope else {
            let level = self.root.clone();
            return self.service_at(&level, service);
        };
        let user = scope.instance();
        if let Some(found) = known(user, service) {
            return Ok(found);
        }
        let level = user.level.clone();
        let made = self.service_at(&level, service)?;
        // Making it can have made this one use it already.
        if known(user, service).is_none() {
            user.inst()
                .services
                .borrow_mut()
                .push((service, made.clone()));
            made.inst().users.add(user);
            self.now.has_reader();
        }
        Ok(made)
    }

    fn service_at(&mut self, level: &Rc<Level>, service: ServiceId) -> Result<Rc<Scope>, Trap> {
        if let Some((provided, at)) = level.service(service) {
            return self.provided(service, &provided, &at, Some(service));
        }
        // An implementation that the program doesn't replace sees everything that the program provides, any other everything but itself.
        let (inside, defaults) = level.defaults();
        let found = service_in(&defaults.borrow(), service);
        if let Some(provided) = found {
            return self.provided(service, &provided, inside, None);
        }
        let stand_in = self
            .stand_ins
            .iter()
            .find(|(s, _)| *s == service)
            .map(|(_, comp)| *comp);
        let Some(comp) = stand_in.or(self.program.services[service].default) else {
            let name = self.program.services[service].name;
            return Err(Trap::new(
                Code::Unsupported,
                format!("nothing provides the service `{name}`"),
            ));
        };
        let provided = Provided::new(How::Default(comp));
        defaults
            .borrow_mut()
            .push(Entry::Service(service, provided.clone()));
        self.provided(service, &provided, inside, None)
    }

    /// The instance of what a level provides. It is made if this is the first time, and doesn't see the service `hidden` then.
    fn provided(
        &mut self,
        service: ServiceId,
        provided: &Rc<Provided>,
        level: &Level,
        hidden: Option<ServiceId>,
    ) -> Result<Rc<Scope>, Trap> {
        if provided.is_making.get() {
            let name = self.program.services[service].name;
            let message = format!(
                "the implementation of `{name}` needs itself to be made, through the services that it uses"
            );
            return Err(Trap::new(Code::ServiceCycle, message));
        }
        if let Some(instance) = provided.instance.get() {
            return Ok(instance.clone());
        }
        let above = provided.above.borrow().upgrade();
        let window = above.as_ref().map_or(0, |scope| scope.inst().window);
        let values;
        let (comp, props) = match &provided.how {
            How::Default(comp) => (*comp, Props::None),
            How::App(at) => {
                let program = self.program.clone();
                let given = &program.app.as_ref().expect("the app provides it").provides[*at].1;
                let value = |(cell, code): &(CellId, mosaic_ir::Code)| {
                    Ok((*cell, self.run_code(None, code)?))
                };
                values = given
                    .props
                    .iter()
                    .map(value)
                    .collect::<Result<Vec<_>, Trap>>()?;
                (given.comp, Props::Values(&values))
            }
            How::Plan(plan, scope) => (plan.comp, Props::Plan(plan, scope.as_ref())),
            How::Values(comp, values) => (*comp, Props::Values(values)),
            How::Made => unreachable!("it is there"),
        };
        let instance = self.new_service(comp, level.hiding(hidden), window)?;
        if let Some(scope) = &above {
            *instance.above.borrow_mut() = Rc::downgrade(scope);
        }
        provided.is_making.set(true);
        let _ = provided.instance.set(instance.clone());
        let done = self.create(&instance, props, None);
        provided.is_making.set(false);
        if above.is_none() {
            // It takes its place after those that it uses.
            self.services.push(instance.clone());
        }
        done.map(|()| instance)
    }

    fn new_service(
        &mut self,
        comp: CompId,
        level: Rc<Level>,
        window: u32,
    ) -> Result<Rc<Scope>, Trap> {
        let plan = self.plan(comp)?;
        let cells = self.facts.sizes[comp].0;
        Ok(Scope::new(
            plan,
            mosaic_ir::BlockId(0),
            cells,
            None,
            level,
            Some(Box::new(Inst::new(window))),
        ))
    }

    /// Makes an instance of a service for code that asks for one: `TestClock()` in a test.
    pub(crate) fn make_service_now(
        &mut self,
        comp: CompId,
        values: Vec<(CellId, Value)>,
    ) -> Result<Rc<Scope>, Trap> {
        let level = self.root.clone();
        let instance = self.new_service(comp, level, 0)?;
        let done = self.create(&instance, Props::Values(&values), None);
        self.services.push(instance.clone());
        done.map(|()| instance)
    }

    /// Calls a function that whoever runs the program calls, in a turn: the one of the implementation that a window has. False if the program
    /// doesn't use the service.
    pub(super) fn call_from_outside(
        &mut self,
        what: FromOutside,
        window: u32,
        args: &mut [Value],
    ) -> bool {
        let Some((service, method)) = what.find(&self.program) else {
            return false;
        };
        let (_, name) = what.names();
        self.turn(name, |rt| {
            let top = rt.windows.get(window as usize).and_then(|w| w.top.clone());
            let level = top.map_or_else(|| rt.root.clone(), |top| top.instance().level.clone());
            let instance = rt.service_at(&level, service)?;
            let func = rt.method(&instance, method as usize)?;
            rt.call_func(func, Some(&instance), args).map(drop)
        });
        true
    }

    /// Shows a place in the program: somebody has followed a link to it from outside, to `/notes/7` or to an address with a scheme of the app. False
    /// if the address isn't one of a place, or the program has no routes. Links in the program do this by themselves.
    pub fn open_place(&mut self, address: &str) -> bool {
        let path = match Address::read(address) {
            Some(Address::Inside(path)) => Some(path.to_owned()),
            _ => self.own_place(address),
        };
        let Some(path) = path else {
            return false;
        };
        self.enter();
        self.arrive_at(0, &path)
    }

    /// The place that an address with a scheme of the app leads to.
    fn own_place(&self, address: &str) -> Option<String> {
        self.program.app.as_ref()?.place_of(address)
    }

    fn arrive_at(&mut self, window: u32, path: &str) -> bool {
        [FromOutside::Arrive, FromOutside::Push]
            .into_iter()
            .any(|what| self.call_from_outside(what, window, &mut [Value::Str(path.into())]))
    }

    /// `view.open(address)` in a test.
    pub(crate) fn open_in_test(&mut self, window: u32, address: &str) -> Result<bool, Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        let Some(path) = self.own_place(address) else {
            return Ok(false);
        };
        let is_place = self.arrive_at(window, &path);
        self.run_until_idle()?;
        Ok(is_place)
    }

    /// `notifications.answer(.opened)` in a test, for a message that leads to this place. Without a view, nobody sees it.
    pub(crate) fn lead_in_test(&mut self, place: &str) -> Result<(), Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        let last = self.windows.iter().rposition(|w| w.top.is_some());
        if let (Some(Address::Inside(path)), Some(window)) = (Address::read(place), last)
            && path.starts_with('/')
        {
            self.arrive_at(window as u32, path);
        }
        self.run_until_idle()
    }

    /// `view.open_files(paths)` in a test.
    pub(crate) fn open_files_in_test(&mut self, window: u32, paths: Value) -> Result<(), Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        self.call_from_outside(FromOutside::ArriveFiles, window, &mut [paths]);
        self.run_until_idle()
    }

    /// This place has other clocks now: the person went to another time zone, or chose one. What shows the time of clocks follows.
    pub fn travelled(&mut self) {
        self.enter();
        self.call_from_outside(FromOutside::Travelled, 0, &mut []);
    }

    /// Whether anything has asked for the clocks of this place, so that it matters when another day begins.
    pub fn uses_clocks(&self) -> bool {
        let found = FromOutside::Travelled.find(&self.program);
        let (_, defaults) = self.root.defaults();
        found.is_some_and(|(service, _)| service_in(&defaults.borrow(), service).is_some())
    }

    /// The cell with the value of a context, as an instance sees it.
    pub(super) fn context_for(
        &mut self,
        scope: Option<&Rc<Scope>>,
        context: ContextId,
    ) -> Result<Rc<ContextCell>, Trap> {
        let user = scope.map(|scope| scope.instance().clone());
        if let Some(user) = &user {
            let contexts = user.inst().contexts.borrow();
            if let Some((_, cell)) = contexts.iter().find(|(c, _)| *c == context) {
                return Ok(cell.clone());
            }
        }
        let level = user.as_ref().map_or(&self.root, |user| &user.level).clone();
        let (_, defaults) = level.defaults();
        let known = || context_in(&defaults.borrow(), context);
        let cell = match level.context(context).or_else(known) {
            Some(cell) => cell,
            None => {
                let program = self.program.clone();
                let value = self.run_code(None, &program.contexts[context].default)?;
                let cell = Rc::new(ContextCell {
                    value: value.into(),
                    ..ContextCell::default()
                });
                defaults
                    .borrow_mut()
                    .push(Entry::Context(context, cell.clone()));
                cell
            }
        };
        if let Some(user) = &user {
            user.inst()
                .contexts
                .borrow_mut()
                .push((context, cell.clone()));
            cell.users.add(user);
            self.now.has_reader();
        }
        Ok(cell)
    }

    /// The value of a context wherever nothing provides it, for a component that is shown by itself.
    pub(crate) fn give_context(&mut self, context: ContextId, value: Value) {
        let cell = Rc::new(ContextCell {
            value: value.into(),
            ..ContextCell::default()
        });
        let (_, defaults) = self.root.defaults();
        defaults.borrow_mut().push(Entry::Context(context, cell));
    }

    /// Whether something reads the value that a context has where nothing provides it.
    pub fn is_context_read(&self, context: ContextId) -> bool {
        let (_, defaults) = self.root.defaults();
        let cell = context_in(&defaults.borrow(), context);
        cell.is_some_and(|cell| !cell.users.living().is_empty())
    }

    /// Gives a context another value, for everything that reads it.
    pub(super) fn set_context(&mut self, context: ContextId, cell: &ContextCell, value: Value) {
        let is_opaque = self.facts.opaque[self.program.contexts[context].ty];
        if crate::value::identical_in(is_opaque, &cell.value.borrow(), &value) {
            return;
        }
        let old = cell.value.replace(value);
        drop(old);
        cell.changed.set(self.now.next());
        for user in cell.users.living() {
            if let Some(readers) = CompPlan::readers_of(&user.plan.context_readers, context) {
                super::changes::mark(&user, readers);
            }
            super::changes::touch(&user);
        }
    }
}

fn known(user: &Scope, service: ServiceId) -> Option<Rc<Scope>> {
    let services = user.inst().services.borrow();
    services
        .iter()
        .find(|(s, _)| *s == service)
        .map(|(_, instance)| instance.clone())
}
