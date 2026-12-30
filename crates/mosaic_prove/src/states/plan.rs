//! What the solver found, as something that can be tried: values for everything from outside, and what each turn does with them.

use std::rc::Rc;

use mosaic_abi::Interaction;
use mosaic_ir::{CellId, CellKind, CompId, Dim, Program, ServiceId, TyId, TypeTable};
use mosaic_solver::{Formula, Model, Rational, Term};

use super::decide::Spot;
use super::follow::{Act, Given as FromOutside};
use super::graph::Explored;
use super::stage::{Does, Given, Planned, PlannedCall, view_named};
use super::turns::Cause;
use super::values::{Fixed, least};
use super::walk::{Found, Walk};
use super::world::own_cells;
use crate::answer::{Input, Shown};
use crate::boxes::NodeId;
use crate::exec::{Leaves, Machine, Moment, Waits};
use crate::scope::Scope;
use crate::text::Text;
use crate::value::{List, Value};

/// Where the tag of the person's language comes from.
const LANGUAGE: &str = "locale.tag";

/// How deep values are looked into.
pub(super) const DEEPEST: usize = 6;

/// How many properties get a value that a person would choose.
const MOST_CHOSEN: usize = 24;

/// Widths and heights of windows that a person would try first.
const USUAL_SIZES: [(i64, i64); 3] = [(1280, 800), (768, 1024), (390, 844)];

/// Numbers that a person would try first.
const USUAL_NUMBERS: [i64; 4] = [1, 0, 2, 100];

/// What comes from outside and stays the same.
pub(super) struct World {
    pub given: Given,
    /// Width and height of the window.
    pub size: [Rational; 2],
    /// All of that as conditions.
    pub pins: Vec<Formula>,
    /// Nobody points at anything unless a step says so.
    pub calm: Vec<Formula>,
}

/// A cell that code changes.
#[derive(Clone)]
pub(super) struct Own {
    pub home: Scope,
    pub comp: CompId,
    pub id: CellId,
    pub ty: TyId,
    /// What it is before a turn.
    pub before: Value,
}

impl Own {
    /// What it is called in paths.
    pub fn name(&self, program: &Program) -> String {
        let name = program.comps[self.comp].cells[self.id].name;
        self.home.instance().name(name.as_str())
    }

    /// It belongs to a component inside.
    pub fn is_inside(&self) -> bool {
        !self.home.instance().path.is_empty()
    }
}

/// The cells of the component, and then those of components inside.
pub(super) fn cells_of(explored: &mut Explored<'_>) -> Vec<Own> {
    let scope = explored.turns.case.scope.clone();
    let comp = scope.instance().comp;
    let m = explored.m();
    let program = m.program;
    m.reset_steps();
    let own = own_cells(&program.comps[comp]).into_iter();
    let mut all: Vec<(Scope, CellId)> = own.map(|id| (scope.clone(), id)).collect();
    let inside = m.changing.iter();
    all.extend(
        inside
            .filter(|(home, _)| !home.instance().path.is_empty())
            .cloned(),
    );
    let cells = all.into_iter().map(|(home, id)| {
        let before = m.at_moment(&Moment::default(), |m| m.cell(&home, id));
        m.look_into(&before, DEEPEST);
        let comp = home.instance().comp;
        let ty = program.comps[comp].cells[id].ty;
        Own {
            home,
            comp,
            id,
            ty,
            before,
        }
    });
    cells.collect()
}

impl Walk<'_, '_> {
    /// A model in which what comes from outside is as a person would choose it, if that is possible.
    pub fn usual_model(&mut self, facts: &[Formula]) -> Option<Model> {
        let mut wishes: Vec<Vec<Formula>> = Vec::new();
        let m = self.explored.m();
        let window = m.g.window.clone();
        let sizes = USUAL_SIZES.map(|(w, h)| window.0.eq(w) & window.1.eq(h));
        wishes.push(sizes.to_vec());
        let dark = m.dark();
        wishes.push(vec![!dark]);
        if let Some((_, usual)) = m.text_sizes().first() {
            wishes.push(vec![usual.clone()]);
        }
        if let Some(Value::Str(tag)) = seen(m, LANGUAGE).map(|tag| m.settle(&tag)) {
            let own = Text::constant(&m.usual_tag());
            wishes.push(vec![m.texts.equal(&mut m.g.cx, &tag, &own)]);
        }
        // Somebody looks at the window. No run is replayed in another one.
        for name in ["window.visible", "window.active"] {
            if let Some(value) = seen(m, name) {
                wishes.push(vec![m.truth(&value)]);
            }
        }
        if let Some(value) = seen(m, "window.full_screen") {
            wishes.push(vec![!m.truth(&value)]);
        }
        let names: Vec<String> = {
            let comp = &m.program.comps[self.comp];
            let props = comp.props.iter().map(|prop| comp.cells[prop.cell].name);
            props.map(|name| name.to_string()).collect()
        };
        for later in m.seen.clone() {
            let is_part = |name: &String| {
                let rest = later.path.strip_prefix(name.as_str());
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[', '?']))
            };
            if wishes.len() > MOST_CHOSEN || !names.iter().any(is_part) {
                continue;
            }
            match later.value.get() {
                Some(Value::Num(term)) => {
                    wishes.push(USUAL_NUMBERS.map(|number| term.eq(number)).to_vec());
                }
                Some(Value::Bool(holds)) => wishes.push(vec![!holds]),
                Some(Value::Cases(cases)) => {
                    wishes.extend(cases.first().map(|case| vec![case.when.clone()]));
                }
                _ => {}
            }
        }
        let solver = &mut m.g.cx.solver;
        solver.push();
        for fact in facts {
            solver.assert(fact.clone());
        }
        let mut found = None;
        if let mosaic_solver::Outcome::Sat(model) = solver.check() {
            let mut model = model;
            for wish in wishes {
                for one in wish {
                    if model.holds(&one) {
                        solver.assert(one);
                        break;
                    }
                    solver.push();
                    solver.assert(one.clone());
                    let outcome = solver.check();
                    solver.pop();
                    if let mosaic_solver::Outcome::Sat(better) = outcome {
                        solver.assert(one);
                        model = better;
                        break;
                    }
                }
            }
            // Conditions such as `self.width >= 400px` are taken less exactly here than in a run, and the solver likes to go to the very edge.
            for size in [&window.0, &window.1] {
                let is = model.eval(size);
                if is.is_integer() {
                    continue;
                }
                for whole in [is.ceil(), is.floor()] {
                    let whole = size.eq(whole);
                    solver.push();
                    solver.assert(whole.clone());
                    let outcome = solver.check();
                    solver.pop();
                    if let mosaic_solver::Outcome::Sat(better) = outcome {
                        solver.assert(whole);
                        model = better;
                        break;
                    }
                }
            }
            found = Some(model);
        }
        solver.pop();
        found
    }

    /// What comes from outside in a model.
    pub fn world(&mut self, model: &Model) -> World {
        let scope = self.explored.turns.case.scope.clone();
        let comp = self.comp;
        let contexts = self.contexts.clone();
        let m = self.explored.m();
        let program = m.program;
        m.reset_steps();
        let mut given = Given {
            can_hover: true,
            visible: true,
            active: true,
            ..Given::default()
        };
        let mut pins = Vec::new();
        for prop in &program.comps[comp].props {
            let ty = program.comps[comp].cells[prop.cell].ty;
            let value = m.at_moment(&Moment::default(), |m| m.cell(&scope, prop.cell));
            let fixed = m.fixed(model, &value, ty);
            pins.push(m.pin(&value, &fixed));
            given.props.push((prop.cell, fixed));
        }
        for (context, value) in contexts {
            let ty = program.contexts[context].ty;
            let fixed = m.fixed(model, &value, ty);
            pins.push(m.pin(&value, &fixed));
            given.contexts.push((context, fixed));
        }
        for (service, cell, value) in m.service_values() {
            let ty = program.services[service].cells[cell as usize].1;
            let fixed = m.fixed(model, &value, ty);
            pins.push(m.pin(&value, &fixed));
            let id = (service, cell);
            if !given.services.iter().any(|(known, _)| *known == id) {
                given.services.push((id, fixed));
            }
        }
        // Nobody has asked for the others.
        for (id, service) in program.services.iter_enumerated() {
            for (cell, (_, ty)) in service.cells.iter().enumerate() {
                let id: (ServiceId, u32) = (id, cell as u32);
                if !given.services.iter().any(|(known, _)| *known == id) {
                    given.services.push((id, least(program, *ty, DEEPEST)));
                }
            }
        }
        let window = [m.g.window.0.clone(), m.g.window.1.clone()];
        let given_size = [m.g.given_width.clone(), m.g.given_height.clone()];
        let size = window.each_ref().map(|size| model.eval(size));
        for (term, size) in window
            .iter()
            .chain(&given_size)
            .zip(size.iter().chain(&size))
        {
            pins.push(term.eq(size.clone()));
        }
        given.size = size.each_ref().map(Rational::to_f64);
        let dark = m.dark();
        given.dark = model.holds(&dark);
        given.language = m.usual_tag();
        if let Some(tag) = seen(m, LANGUAGE) {
            let fixed = m.fixed(model, &tag, TypeTable::STR);
            pins.push(m.pin(&tag, &fixed));
            if let Fixed::Text(tag) = fixed {
                given.language = tag;
            }
        }
        pins.push(if given.dark { dark } else { !dark });
        let sizes = m.text_sizes().into_iter();
        if let Some((step, holds)) = { sizes }.find(|(_, holds)| model.holds(holds)) {
            given.text_size = step;
            pins.push(holds);
        }
        for (name, is_set) in [
            ("reduced_motion", &mut given.reduced_motion),
            ("can_hover", &mut given.can_hover),
            ("window.visible", &mut given.visible),
            ("window.active", &mut given.active),
            ("window.full_screen", &mut given.full_screen),
            ("direction", &mut given.rtl),
        ] {
            match seen(m, name).map(|value| m.settle(&value)) {
                Some(Value::Bool(holds)) => {
                    *is_set = model.holds(&holds);
                    pins.push(if *is_set { holds } else { !holds });
                }
                Some(Value::Cases(cases)) => {
                    let case = cases.iter().find(|case| model.holds(&case.when));
                    *is_set = case.is_some_and(|case| case.tag == 1);
                    pins.extend(case.map(|case| case.when.clone()));
                }
                _ => {}
            }
        }
        let interactions = m.scene.nodes.iter().flat_map(|seen| &seen.interactions);
        let of_person = interactions.filter(|(what, _)| *what != Interaction::Disabled);
        let calm = of_person.map(|(_, does)| !does).collect();
        World {
            given,
            size,
            pins,
            calm,
        }
    }

    /// The cells after a turn.
    pub fn after(&mut self, turn: usize) -> Vec<Value> {
        let all = &self.explored.turns.all[turn];
        let (after, is_start) = (all.after.clone(), all.cause == Cause::Start);
        let cells = self.cells.clone();
        let m = self.explored.m();
        m.reset_steps();
        let cells = cells.iter().map(|cell| {
            m.at_moment(&after, |m| {
                if is_start && cell.is_inside() {
                    first_value(m, cell)
                } else {
                    m.cell(&cell.home, cell.id)
                }
            })
        });
        cells.collect()
    }

    pub fn cells_in(&mut self, model: &Model) -> Vec<Fixed> {
        let cells = self.cells.clone();
        let m = self.explored.m();
        let cells = cells.iter();
        cells
            .map(|cell| m.fixed(model, &cell.before, cell.ty))
            .collect()
    }

    /// The cells have these values before a turn.
    pub fn pins(&mut self, cells: &[Fixed]) -> Vec<Formula> {
        let all = self.cells.clone();
        let m = self.explored.m();
        let all = all.iter().zip(cells);
        all.map(|(cell, fixed)| m.pin(&cell.before, fixed))
            .collect()
    }

    /// Whether the interpreter can be told to make such a turn.
    pub fn can_be_tried(&mut self, turn: usize) -> bool {
        match self.explored.turns.all[turn].cause {
            Cause::Start | Cause::Mount | Cause::Appear | Cause::Event(..) => true,
            Cause::GoOn(point) => {
                let log = self.explored.turns.follow.0.borrow();
                match log.points[point].waits {
                    Waits::Time | Waits::Work => true,
                    Waits::Service => {
                        let program = self.explored.turns.case.machine.program;
                        let methods = &log.points[point].methods;
                        !methods.is_empty() && !methods.iter().any(|f| is_clock(program, *f))
                    }
                    Waits::Outside | Waits::Tasks => false,
                }
            }
            Cause::Answer | Cause::Outside => false,
        }
    }

    /// What a turn does in a model.
    pub fn planned(&mut self, turn: usize, after: &[Value], model: &Model) -> Planned {
        let types: Vec<TyId> = self.cells.iter().map(|cell| cell.ty).collect();
        let all = &self.explored.turns.all[turn];
        let (cause, inputs, acts) = (all.cause, all.inputs.clone(), all.acts.clone());
        let (methods, is_work) = match cause {
            Cause::GoOn(point) => {
                let log = self.explored.turns.follow.0.borrow();
                let point = &log.points[point];
                (point.methods.clone(), point.waits == Waits::Work)
            }
            _ => (Vec::new(), false),
        };
        let m = self.explored.m();
        let program = m.program;
        let cells = after.iter().zip(types);
        let cells = cells.map(|(value, ty)| m.fixed(model, value, ty)).collect();
        let mut args = inputs.iter().map(|given| m.outside_in(model, given));
        let does = match cause {
            Cause::Start => Does::Start,
            Cause::Event(node, event) => {
                let args = args.collect();
                let (view, which) = m.view_in(model, node);
                Does::Event {
                    event,
                    view,
                    which,
                    args,
                }
            }
            Cause::GoOn(_) if !methods.is_empty() => {
                let value = args.next().unwrap_or(Fixed::Void);
                Does::Answers(match (&methods[..], value) {
                    ([method], value) => vec![(*method, value)],
                    // `await (a(), b())` gives a tuple.
                    (_, Fixed::Parts(values)) => methods.into_iter().zip(values).collect(),
                    _ => Vec::new(),
                })
            }
            Cause::GoOn(_) if is_work => Does::Work,
            Cause::GoOn(_) => Does::Time,
            _ => Does::Frame,
        };
        let mut calls = Vec::new();
        for done in &acts {
            let Act::Call(call) = &done.act else {
                continue;
            };
            if !model.holds(&done.when) || is_clock(program, call.method) {
                continue;
            }
            let at_once = call.at_once.as_ref();
            let is_early = at_once.is_some_and(|at_once| model.holds(at_once));
            let has_answer = is_early || !program.funcs[call.method].is_async;
            let answer = has_answer.then(|| m.outside_in(model, &call.answer));
            calls.push(PlannedCall {
                method: call.method,
                answer,
                is_early,
            });
        }
        Planned { does, calls, cells }
    }

    /// What the component gets, for people.
    pub fn inputs(&mut self, world: &World) -> Vec<Input> {
        let m = self.explored.m();
        let program = m.program;
        let comp = &program.comps[self.comp];
        let mut inputs = vec![Input {
            path: "window.width".into(),
            value: Shown::Number(world.given.size[0], Some(Dim::Px)),
        }];
        for (cell, value) in &world.given.props {
            let cell = &comp.cells[*cell];
            inputs.push(Input {
                path: cell.name.to_string(),
                value: value.shown(program, cell.ty),
            });
        }
        for (context, value) in &world.given.contexts {
            let context = &program.contexts[*context];
            inputs.push(Input {
                path: context.name.to_string(),
                value: value.shown(program, context.ty),
            });
        }
        for ((service, cell), value) in &world.given.services {
            let uses = &comp.consumes;
            let service_ = &program.services[*service];
            let (name, ty) = service_.cells[*cell as usize];
            if uses.contains(service) {
                inputs.push(Input {
                    path: format!("{}.{name}", service_.name),
                    value: value.shown(program, ty),
                });
            }
        }
        if world.given.language != m.own_tag() {
            inputs.push(Input {
                path: LANGUAGE.into(),
                value: Shown::Text(world.given.language.clone()),
            });
        }
        if let Some(size @ 1..) = Some(world.given.text_size) {
            let size = mosaic_abi::TEXT_SIZES[usize::from(size)];
            inputs.push(Input {
                path: "system.text_scale".into(),
                value: Shown::Number(size.into(), None),
            });
        }
        for (name, is_set, usual) in [
            ("dark", world.given.dark, false),
            ("reduced_motion", world.given.reduced_motion, false),
            ("can_hover", world.given.can_hover, true),
            ("window.visible", world.given.visible, true),
            ("window.active", world.given.active, true),
            ("window.full_screen", world.given.full_screen, false),
        ] {
            if is_set != usual {
                inputs.push(Input {
                    path: name.into(),
                    value: Shown::Truth(is_set),
                });
            }
        }
        inputs
    }

    /// What it takes to be in a place that no run was found to.
    pub fn inputs_at(&mut self, spot: &Spot) -> Vec<Input> {
        let options = &self.explored.classes[spot.class].options;
        let mut facts = vec![self.explored.is_in(options), spot.holds.clone()];
        facts.extend(spot.known.iter().cloned());
        let Some(model) = self.usual_model(&facts) else {
            return Vec::new();
        };
        let world = self.world(&model);
        let cells = self.cells_in(&model);
        let mut inputs = self.inputs(&world);
        inputs.extend(self.shown(&cells));
        inputs
    }

    /// The cells of a state for people, by their names.
    pub fn shown(&mut self, cells: &[Fixed]) -> Vec<Input> {
        let program = self.explored.m().program;
        let own = self.cells.iter().zip(cells);
        let own = own.filter(|(cell, _)| !cell.is_inside());
        own.map(|(cell, value)| Input {
            path: cell.name(program),
            value: value.shown(program, cell.ty),
        })
        .collect()
    }
}

/// The values from outside in a state that a run got to, by path, as an [`Example`](crate::replay::Example) has them. `None` if not all of them
/// are known.
pub(super) fn leaves_of(program: &Program, found: &Found, cells: &[Own]) -> Option<Leaves> {
    let mut leaves = Leaves::new();
    let mut add = |value: &Fixed, ty: TyId, path: &str| {
        value.leaves(program, ty, path, &mut leaves);
        value.is_whole()
    };
    let mut is_whole = true;
    for (cell, value) in cells.iter().zip(&found.before) {
        let name = cell.name(program);
        // One name stands for the cells of all items of a list.
        is_whole &= add(value, cell.ty, &name) && !name.contains("[#");
    }
    let comp = cells.first().map(|cell| &program.comps[cell.comp])?;
    for (cell, value) in &found.given.props {
        let cell = &comp.cells[*cell];
        add(value, cell.ty, cell.name.as_str());
    }
    for (context, value) in &found.given.contexts {
        let context = &program.contexts[*context];
        add(value, context.ty, context.name.as_str());
    }
    for ((service, cell), value) in &found.given.services {
        let service = &program.services[*service];
        let (name, ty) = service.cells[*cell as usize];
        add(value, ty, &format!("{}.{name}", service.name));
    }
    is_whole.then_some(leaves)
}

/// The value with which a cell of a component inside starts.
fn first_value(m: &mut Machine<'_>, cell: &Own) -> Value {
    match &m.program.comps[cell.comp].cells[cell.id].kind {
        CellKind::State(code) => m.isolated(|m| m.code(code, Some(&cell.home))).0,
        CellKind::Async { .. } => Value::case(0, Vec::new()),
        _ => Value::none(),
    }
}

/// `clock` passes time by itself.
pub(super) fn is_clock(program: &Program, method: mosaic_ir::FuncId) -> bool {
    let clock = program.library_service("clock");
    clock.is_some_and(|(_, service)| service.methods.contains(&method))
}

/// Something from outside that code has looked at.
pub(super) fn seen(m: &Machine<'_>, path: &str) -> Option<Value> {
    let found = m.seen.iter().find(|later| *later.path == *path)?;
    Some(Value::Later(Rc::clone(found)))
}

impl Machine<'_> {
    /// Something that comes from outside in a turn. If no code looks at it, any value will do.
    fn outside_in(&mut self, model: &Model, given: &FromOutside) -> Fixed {
        match seen(self, &given.path) {
            Some(value) => self.fixed(model, &value, given.ty),
            None if given.ty == TypeTable::VOID => Fixed::Void,
            None => least(self.program, given.ty, DEEPEST),
        }
    }

    /// Where a view is written, and which of those on the screen that are written there it is.
    fn view_in(&self, model: &Model, node: NodeId) -> (String, usize) {
        let name = |index: usize| {
            let seen = &self.scene.nodes[index];
            let scope = seen.scope.as_ref()?;
            Some(view_named(scope.instance().comp, &seen.path))
        };
        let this = node.0 as usize;
        let view = name(this).unwrap_or_default();
        let path = &self.scene.nodes[this].path;
        // The position in the last list around it.
        let position = path.rsplit_once("[#").and_then(|(_, rest)| {
            let index: usize = rest.split(']').next()?.parse().ok()?;
            model.eval(self.positions.get(index)?).to_i64()
        });
        if let Some(position) = position {
            return (view, position.max(0) as usize);
        }
        let before = (0..this).filter(|index| {
            name(*index).as_deref() == Some(&view)
                && model.holds(&self.g.there(NodeId(*index as u32)))
        });
        let which = before.count();
        (view, which)
    }

    /// The condition that a value is this one, as far as that can be said.
    pub(super) fn pin(&mut self, value: &Value, fixed: &Fixed) -> Formula {
        let all = |m: &mut Self, values: &[Value], fixed: &[Fixed]| {
            let pairs = values.iter().zip(fixed);
            Formula::and(
                pairs
                    .map(|(value, fixed)| m.pin(value, fixed))
                    .collect::<Vec<_>>(),
            )
        };
        match (self.settle(value), fixed) {
            (_, Fixed::Other | Fixed::Void) => Formula::TRUE,
            (Value::Bool(holds), Fixed::Truth(true)) => holds,
            (Value::Bool(holds), Fixed::Truth(false)) => !holds,
            (Value::Num(term), Fixed::Number(number)) => term.eq(number.clone()),
            (Value::Str(text), Fixed::Text(fixed)) => {
                let fixed = crate::text::Text::constant(fixed);
                self.texts.equal(&mut self.g.cx, &text, &fixed)
            }
            (Value::Cases(cases), Fixed::Case(tag, parts)) => {
                match cases.iter().find(|case| case.tag == *tag) {
                    Some(case) => case.when.clone() & all(self, &case.parts, parts),
                    None => Formula::FALSE,
                }
            }
            (Value::Parts(values), Fixed::Parts(parts)) => all(self, &values, parts),
            (Value::List(List::Known(values)), Fixed::List(items)) => {
                if values.len() != items.len() {
                    return Formula::FALSE;
                }
                all(self, &values, items)
            }
            (Value::List(List::Unknown(list)), Fixed::List(items)) => {
                let mut every = vec![list.count.eq(items.len() as i64)];
                for (index, item) in items.iter().enumerate() {
                    let at: Term = (index as i64).into();
                    let value = self.item_of(&list, &at);
                    every.push(self.pin(&value, item));
                }
                // An item at some position, such as that of a row that is clicked, is the one that is there.
                let others = list.items.borrow().clone();
                let others = others.iter().filter(|(at, _)| at.as_constant().is_none());
                for (at, value) in others {
                    for (index, item) in items.iter().enumerate() {
                        let is_there = at.eq(index as i64);
                        every.push(is_there.implies(self.pin(value, item)));
                    }
                }
                Formula::and(every)
            }
            (Value::Either(both), fixed) => {
                let then = self.pin(&both.then, fixed);
                let otherwise = self.pin(&both.otherwise, fixed);
                (both.when.clone() & then) | (!&both.when & otherwise)
            }
            (Value::Map(entries), Fixed::Map(fixed)) => {
                if entries.len() != fixed.len() {
                    return Formula::FALSE;
                }
                let mut every = Vec::new();
                for ((key, value), (k, v)) in entries.iter().zip(fixed) {
                    every.push(self.pin(key, k) & self.pin(value, v));
                }
                Formula::and(every)
            }
            // They are of different kinds, or nothing is known about one of them.
            _ => Formula::TRUE,
        }
    }
}
