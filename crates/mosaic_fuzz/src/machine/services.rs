//! Scopes, services, contexts, and calls between instances.

use super::tasks::TaskCode;
use super::*;
use crate::eval::Outcome;

/// The scope with the default implementations of all services.
const BASE: usize = 0;
/// The scope with what a test gives.
const ROOT: usize = 1;

impl<'p> Eval<'p> {
    pub(super) fn first_scopes(&mut self) -> usize {
        self.screen.scopes = vec![
            Scope {
                around: None,
                entries: Vec::new(),
            },
            Scope {
                around: Some(BASE),
                entries: Vec::new(),
            },
        ];
        ROOT
    }

    fn find_entry(&self, scope: usize, part: usize) -> Option<(usize, Entry)> {
        let mut at = Some(scope);
        while let Some(id) = at {
            let scope = &self.screen.scopes[id];
            if let Some((_, entry)) = scope.entries.iter().find(|(of, _)| *of == part) {
                return Some((id, *entry));
            }
            at = scope.around;
        }
        None
    }

    /// What an instance gets for a name that it consumes.
    pub(super) fn connect(&mut self, scope: usize, used: Used) -> Result<(usize, Link), Exit> {
        let Used::Part(part) = used else {
            return Ok((usize::MAX, Link::Clock));
        };
        if let PartKind::Context(_, value) = &self.part(part).kind {
            let cell = match self.find_entry(scope, part) {
                Some((_, Entry::Context(cell))) => cell,
                _ => {
                    let (value, _) =
                        self.tracked(|this| this.eval(&mut Frame::default(), value))?;
                    self.new_cell(value)
                }
            };
            return Ok((part, Link::Context(cell)));
        }
        let (level, provider) = match self.find_entry(scope, part) {
            Some((level, Entry::Service(provider))) => (level, provider),
            _ => {
                self.screen.impls.push(Provider {
                    part,
                    props: &[],
                    at: None,
                    inst: None,
                    spot: None,
                });
                let provider = self.screen.impls.len() - 1;
                self.screen.scopes[BASE]
                    .entries
                    .push((part, Entry::Service(provider)));
                (BASE, provider)
            }
        };
        if let Some(inst) = self.screen.impls[provider].inst {
            return Ok((part, Link::Service(inst)));
        }
        let scope = if level == BASE {
            ROOT
        } else {
            self.without(level, part)
        };
        let Provider {
            part: is,
            props,
            at,
            spot,
            ..
        } = self.screen.impls[provider];
        let inst = self.new_instance(is, scope);
        self.screen.impls[provider].inst = Some(inst);
        if let Some(spot) = spot {
            self.screen.spots[spot].contents.insert(0, inst);
        }
        self.create(inst, props, at)?;
        if spot.is_none() {
            // Behind the services that it uses.
            self.screen.services.push(inst);
        }
        Ok((part, Link::Service(inst)))
    }

    /// A level without one of its entries: what the implementation of a service sees.
    fn without(&mut self, level: usize, part: usize) -> usize {
        let scope = &self.screen.scopes[level];
        let entries = scope
            .entries
            .iter()
            .copied()
            .filter(|(of, _)| *of != part)
            .collect();
        self.screen.scopes.push(Scope {
            around: scope.around,
            entries,
        });
        self.screen.scopes.len() - 1
    }

    /// The function that an instance of a service has for one of the service.
    pub(super) fn function_like(&self, service: PlaceId, func: usize) -> usize {
        let p = self.program;
        let part = self.screen.places[service]
            .instance
            .as_ref()
            .expect("a service is an instance")
            .part;
        let name = p.name(p.funcs[func].name);
        let own = p.parts[part].members.iter().filter_map(|m| {
            if let Member::Func(f) = m {
                Some(*f)
            } else {
                None
            }
        });
        own.into_iter()
            .find(|f| p.name(p.funcs[*f].name) == name)
            .unwrap_or(func)
    }

    /// Calls a function of a service that waits for nothing.
    pub fn call_service(
        &mut self,
        f: &Frame,
        part: usize,
        func: usize,
        args: Vec<Value>,
    ) -> Outcome {
        if self.program.funcs[func].mode == Mode::Async {
            let Link::Service(service) = self.link(f, part) else {
                panic!("a context has no functions")
            };
            let func = self.function_like(service, func);
            let frame = Frame {
                this: Some(service),
                ..Frame::default()
            };
            return self.start_in(&frame, func, args, false, Some(service), None);
        }
        let Link::Service(service) = self.link(f, part) else {
            panic!("a context has no functions")
        };
        let func = self.function_like(service, func);
        let frame = Frame {
            this: Some(service),
            ..Frame::default()
        };
        self.call(&frame, func, Vec::new(), args, None)
    }

    /// An event of the component around the code.
    pub fn emit(&mut self, f: &Frame, event: Id, args: Vec<Value>) -> Outcome {
        let this = f.this.expect("events belong to components");
        let part = self.screen.places[this]
            .instance
            .as_ref()
            .expect("an instance")
            .part;
        let position = self
            .part(part)
            .events
            .iter()
            .position(|e| e.name == event)
            .expect("the event exists");
        self.outside(|eval| eval.tell(this, position, args))
    }

    /// Runs what an instance was given for an event. Nobody hears one that is removed.
    fn tell(&mut self, inst: PlaceId, event: usize, args: Vec<Value>) -> Outcome {
        if self.screen.places[inst].is_gone {
            return Ok(Value::Unit);
        }
        let handlers: Vec<_> = (self.instance(inst).handlers.iter())
            .filter(|(of, ..)| *of == event)
            .map(|(_, handler, at)| (*handler, *at))
            .collect();
        for (handler, at) in handlers {
            self.handle(handler, at, args.clone())?;
        }
        Ok(Value::Unit)
    }

    /// Offers a key to the handlers for it, until the condition of one holds, and says whether one does.
    pub(super) fn offer_key(
        &mut self,
        handlers: &'p [Handler],
        at: PlaceId,
        pressed: &str,
    ) -> Result<bool, Exit> {
        for handler in handlers {
            let Some(of) = &handler.key else {
                continue;
            };
            if of.named.is_some_and(|named| named != pressed) {
                continue;
            }
            let tracking = std::mem::take(&mut self.cells.tracking);
            let mut f = self.frame_at(at);
            let is_used = self.conds(&mut f, &of.conds)?;
            if is_used {
                self.run_block(f, &handler.body)?;
            }
            self.cells.tracking = tracking;
            if is_used {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Runs a handler that is written in a block.
    pub(super) fn handle(
        &mut self,
        handler: OnEvent<'p>,
        at: PlaceId,
        args: Vec<Value>,
    ) -> Result<(), Exit> {
        let tracking = std::mem::take(&mut self.cells.tracking);
        let mut f = self.frame_at(at);
        match handler {
            OnEvent::Store(place) => {
                let value = args.into_iter().next().expect("the event brings the value");
                self.store(&mut f, place, value)?;
            }
            OnEvent::Run(handler) => {
                for (id, value) in handler.params.iter().zip(args) {
                    f.vars.extend(id.map(|id| (id, value)));
                }
                self.run_block(f, &handler.body)?;
            }
        }
        self.cells.tracking = tracking;
        Ok(())
    }

    /// Runs a block that nobody waits for: as a task, if it waits itself.
    pub(super) fn run_block(
        &mut self,
        mut f: Frame,
        block: &'p Block,
    ) -> Result<Option<TaskId>, Exit> {
        if tasks::waits(block) {
            let owner = f.this.expect("the code belongs to an instance");
            return Ok(Some(self.start(owner, TaskCode::Block(block), f, None)?));
        }
        let current = self.tasks.current.take();
        let result = self.block(&mut f, block);
        self.tasks.current = current;
        match result {
            Ok(_) | Err(Exit::Return(_)) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// `bind`: gives the place the value that the event brings, or passes it on for a property.
    fn store(
        &mut self,
        f: &mut Frame,
        place: &'p crate::ast::Place,
        value: Value,
    ) -> Result<(), Exit> {
        if let Root::State(id) = place.root {
            let inst = f.this.expect("a bound place belongs to a component");
            let part = self.screen.places[inst]
                .instance
                .as_ref()
                .expect("an instance")
                .part;
            if let Some(prop) = self
                .part(part)
                .props
                .iter()
                .position(|p| p.name == Some(id))
            {
                let event =
                    bound_event(self.program, part, prop).expect("the property can be bound");
                self.tell(inst, event, vec![value])?;
                return Ok(());
            }
        }
        let steps = self.steps(f, place)?;
        let whole = self.root(f, place.root)?;
        self.set_root(f, place.root, crate::eval::write(&whole, &steps, value)?)
    }
}

/// The event that says that a property should change.
pub fn bound_event(program: &Program, part: usize, prop: usize) -> Option<usize> {
    let part = &program.parts[part];
    let name = program.name(part.props[prop].name?);
    let own = format!("{name}_change");
    part.events
        .iter()
        .position(|e| program.name(e.name) == own)
        .or_else(|| {
            part.events.iter().position(|e| {
                program.name(e.name) == "change"
                    && e.params.len() == 1
                    && program.name(e.params[0].0) == name
            })
        })
}

impl Eval<'_> {
    /// The states of all services, with the part to which each belongs.
    pub fn service_states(&self) -> Vec<(usize, Id, Value)> {
        let mut all = Vec::new();
        for service in &self.screen.services {
            let place = &self.screen.places[*service];
            let part = place
                .instance
                .as_ref()
                .expect("a service is an instance")
                .part;
            for (id, cell) in &place.cells {
                let is_state = self.program.parts[part]
                    .members
                    .iter()
                    .any(|m| matches!(m, Member::State(of, ..) if of == id));
                if is_state {
                    all.push((part, *id, self.cell_value(*cell)));
                }
            }
        }
        all
    }

    /// Gives a state of a service a value from another run.
    pub fn set_service_state(&mut self, part: usize, id: Id, value: Value) {
        let places = &self.screen.places;
        let found = self.screen.services.iter().find(|s| {
            places[**s]
                .instance
                .as_ref()
                .is_some_and(|i| i.part == part)
        });
        if let Some(cell) = found.map(|service| self.cell_like(*service, id)) {
            self.set_cell(cell, value);
        }
    }

    /// What code of the component in the window sees.
    pub fn app_frame(&self) -> Frame {
        self.frame_at(self.screen.window.expect("the program has started"))
    }
}
