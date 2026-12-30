//! Letting go of removed instances that only hold on to each other.
//!
//! Values are counted by reference, so nothing lives longer than something refers to it, unless things refer to each other in a circle. A block
//! that provides a service is in one with the service, and a function in a cell of its own component is in one with that. What programs keep
//! forever would then grow with everything that comes and goes.
//!
//! So from time to time, everything is looked at that can be reached from the instances and blocks that were removed. If all references to
//! something come from what is looked at, and none of those from anything that is needed, nobody can ever get to it again. What isn't known here,
//! such as what library functions keep, only counts as needed: a mistake would keep something, but never take it away.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use mosaic_base::Idx;
use mosaic_ir::{CompId, Program, Ty, TyId};

use super::Runtime;
use crate::Value;
use crate::instance::{ContextCell, Entry, How, Level, Provided, Scope};
use crate::task::{Body, First, MapAsync, Pending, Task};
use crate::value::{Fields, View};
use crate::views::{Item, Made, NodeView, Press, Root, Shown};

/// Fewer removed instances and blocks than this aren't worth a look.
const FEW: usize = 64;

/// What services and contexts a level has.
type Entries = Rc<RefCell<Vec<Entry>>>;

/// Something with a count of the references to it.
#[derive(Clone)]
enum Thing {
    Scope(Rc<Scope>),
    Task(Rc<Task>),
    MapAsync(Rc<MapAsync>),
    Node(Rc<NodeView>),
    Press(Rc<Press>),
    Root(Rc<Root>),
    Made(Rc<Made>),
    Level(Rc<Level>),
    Entries(Entries),
    Provided(Rc<Provided>),
    Context(Rc<ContextCell>),
    /// A value that shares its parts.
    Value(Value),
}

/// A thing, and which references to it are known.
struct Known {
    thing: Thing,
    /// All, except for the one here.
    references: usize,
    /// Those from other things that are known.
    found: usize,
    /// Where the things that it refers to are in the list of these.
    refers: std::ops::Range<usize>,
}

/// Everything that can be reached from what was removed.
struct Reached {
    program: Rc<Program>,
    /// What to look at in the instances of a component.
    holds: HashMap<CompId, Rc<Holds>>,
    known: Vec<Known>,
    /// The place of each in `known`, by its address.
    places: HashMap<usize, u32>,
    /// Which things are referred to, one after the other for each thing.
    refers: Vec<u32>,
}

/// Which cells of a component, and which values of its watches, can refer to instances. Most only have data, of which there can be a lot.
#[derive(Default)]
struct Holds {
    cells: Box<[bool]>,
    watches: Box<[bool]>,
}

impl Holds {
    fn new(program: &Program, comp: CompId) -> Self {
        let comp = &program.comps[comp];
        let cells = comp.cells.iter().map(|cell| can_refer(program, cell.ty));
        let watches = comp.watches.iter();
        let watches = watches.map(|watch| can_refer(program, watch.value.expr.ty));
        Self {
            cells: cells.collect(),
            watches: watches.collect(),
        }
    }
}

/// Whether there can be a function, view, task or service in a value.
fn can_refer(program: &Program, ty: TyId) -> bool {
    let mut seen = HashSet::from([ty]);
    let mut work = vec![ty];
    while let Some(ty) = work.pop() {
        let mut look = |ty: TyId| {
            if seen.insert(ty) {
                work.push(ty);
            }
        };
        match program.types.get(ty) {
            Ty::Func { .. } | Ty::View | Ty::Task(_) | Ty::Service(..) => return true,
            Ty::Optional(inner) | Ty::List(inner) | Ty::Set(inner) => look(*inner),
            Ty::Map(key, value) => {
                look(*key);
                look(*value);
            }
            Ty::Tuple(parts) => parts.iter().for_each(|part| look(*part)),
            Ty::Struct(id, _) => {
                let fields = &program.structs[*id].fields;
                fields.iter().for_each(|field| look(field.ty));
            }
            Ty::Enum(id, _) => {
                let cases = &program.enums[*id].cases;
                let parts = cases.iter().flat_map(|case| &case.payload);
                parts.for_each(|(_, ty)| look(*ty));
            }
            Ty::Refined(id) => look(program.refined[*id].base),
            _ => {}
        }
    }
    false
}

impl Runtime {
    /// Forgets the instances and blocks that were removed and that nobody can reach any more.
    pub(super) fn sweep_removed(&mut self) {
        if self.removed.len() <= 2 * self.removed_before.max(FEW) {
            return;
        }
        self.removed.retain(|scope| scope.strong_count() > 0);
        if self.removed.len() > FEW {
            self.break_circles();
        }
        self.removed_before = self.removed.len();
    }

    /// The components whose instances and blocks were removed though something still refers to them. For tests: none may be left without a
    /// reason. Services of the program and what a test has rendered are kept as long as the program, and don't count, with all that they
    /// refer to.
    #[doc(hidden)]
    pub fn remains(&mut self) -> Vec<String> {
        self.break_circles();
        let reached = self.reach();
        let services = self.outer_services();
        let rendered = self
            .windows
            .iter()
            .filter_map(|window| window.heard.clone());
        let kept = reached.places_of(services.iter().chain(&rendered.collect::<Vec<_>>()));
        let kept = reached.reachable(kept);
        let left = reached.known.iter().zip(kept);
        left.filter_map(|(known, is_kept)| match &known.thing {
            Thing::Scope(scope) if !is_kept => {
                let name = self.program.comps[scope.component()].name;
                Some(match scope.inst {
                    Some(_) => name.to_string(),
                    None => format!("a block of {name}"),
                })
            }
            _ => None,
        })
        .collect()
    }

    /// The services outside of the components, though they have ended.
    fn outer_services(&self) -> Vec<Rc<Scope>> {
        let is_service = |scope: &Rc<Scope>| {
            scope.plan.implements.is_some() && scope.above.borrow().ptr_eq(&Weak::new())
        };
        let removed = self.removed.iter().filter_map(Weak::upgrade);
        removed.filter(is_service).collect()
    }

    /// How many of them are there now, without a look at who needs them.
    #[doc(hidden)]
    pub fn removed(&self) -> usize {
        let is_there = |scope: &&Weak<Scope>| scope.strong_count() > 0;
        self.removed.iter().filter(is_there).count()
    }

    /// Finds everything that what was removed refers to.
    fn reach(&self) -> Reached {
        let mut reached = Reached {
            program: self.program.clone(),
            holds: HashMap::new(),
            known: Vec::new(),
            places: HashMap::new(),
            refers: Vec::new(),
        };
        for scope in self.removed.iter().filter_map(Weak::upgrade) {
            // The reference that `scope` is doesn't count.
            let references = Rc::strong_count(&scope) - 1;
            reached.add(Thing::Scope(scope), references);
        }
        reached.go_on();
        reached
    }

    fn break_circles(&mut self) {
        self.reach().dissolve();
        self.removed.retain(|scope| scope.strong_count() > 0);
    }
}

impl Reached {
    fn add(&mut self, thing: Thing, references: usize) -> u32 {
        let place = self.known.len() as u32;
        self.places.insert(thing.address(), place);
        self.known.push(Known {
            thing,
            references,
            found: 0,
            refers: 0..0,
        });
        place
    }

    /// Follows all references.
    fn go_on(&mut self) {
        let mut at = 0;
        while at < self.known.len() {
            let start = self.refers.len();
            let thing = self.known[at].thing.clone();
            let holds = match &thing {
                Thing::Scope(scope) => self.holds(scope.component()),
                _ => Rc::default(),
            };
            thing.references(&holds, &mut |thing, references| {
                self.refer(thing, references)
            });
            self.known[at].refers = start..self.refers.len();
            at += 1;
        }
    }

    fn holds(&mut self, comp: CompId) -> Rc<Holds> {
        let program = &self.program;
        let holds = self.holds.entry(comp);
        holds
            .or_insert_with(|| Rc::new(Holds::new(program, comp)))
            .clone()
    }

    /// One of the `references` to a thing was found.
    fn refer(&mut self, thing: &dyn Counted, references: usize) {
        let place = match self.places.get(&thing.address()) {
            Some(place) => *place,
            None => self.add(thing.thing(), references),
        };
        self.known[place as usize].found += 1;
        self.refers.push(place);
    }

    fn places_of<'a>(&self, scopes: impl Iterator<Item = &'a Rc<Scope>>) -> Vec<u32> {
        scopes
            .filter_map(|scope| self.places.get(&scope.address()).copied())
            .collect()
    }

    /// Which things can be reached from these.
    fn reachable(&self, mut work: Vec<u32>) -> Vec<bool> {
        let mut found = vec![false; self.known.len()];
        while let Some(at) = work.pop() {
            if !std::mem::replace(&mut found[at as usize], true) {
                let known = &self.known[at as usize];
                work.extend(&self.refers[known.refers.clone()]);
            }
        }
        found
    }

    /// Takes apart everything that isn't needed.
    fn dissolve(self) {
        let known = self.known.iter().enumerate();
        // Something refers to these that isn't known.
        let needed = known.filter(|(_, known)| known.references > known.found);
        let needed = self.reachable(needed.map(|(at, _)| at as u32).collect());
        // All of them are still held here, so that nothing goes deep when the references between them go.
        for (known, is_needed) in self.known.iter().zip(needed) {
            if !is_needed {
                known.thing.let_go();
            }
        }
    }
}

/// A reference that is found on the way.
trait Counted {
    fn address(&self) -> usize;
    fn thing(&self) -> Thing;
}

macro_rules! counted {
    ($($ty:ty => $case:ident,)*) => {
        $(impl Counted for Rc<$ty> {
            fn address(&self) -> usize {
                Rc::as_ptr(self).addr()
            }
            fn thing(&self) -> Thing {
                Thing::$case(self.clone())
            }
        })*
    };
}
counted! {
    Scope => Scope,
    Task => Task,
    MapAsync => MapAsync,
    NodeView => Node,
    Press => Press,
    Root => Root,
    Made => Made,
    Level => Level,
    RefCell<Vec<Entry>> => Entries,
    Provided => Provided,
    ContextCell => Context,
}

/// Calls something with each reference and how many there are to the same thing.
type Visit<'a> = &'a mut dyn FnMut(&dyn Counted, usize);

fn refer<T>(to: &Rc<T>, visit: Visit<'_>)
where
    Rc<T>: Counted,
{
    visit(to, Rc::strong_count(to));
}

/// What is still in the tree is needed, and everything that it refers to. There is no reason to look at it.
fn refer_scope(to: &Rc<Scope>, visit: Visit<'_>) {
    if to.gone.get() {
        refer(to, visit);
    }
}

fn refer_all<'a, T: 'a>(to: impl IntoIterator<Item = &'a Rc<T>>, visit: Visit<'_>)
where
    Rc<T>: Counted,
{
    to.into_iter().for_each(|to| refer(to, visit));
}

fn refer_scopes<'a>(to: impl IntoIterator<Item = &'a Rc<Scope>>, visit: Visit<'_>) {
    to.into_iter().for_each(|to| refer_scope(to, visit));
}

impl Counted for Value {
    fn address(&self) -> usize {
        self.shared().map_or(0, |(address, _)| address)
    }
    fn thing(&self) -> Thing {
        Thing::Value(self.clone())
    }
}

fn refer_value(value: &Value, visit: Visit<'_>) {
    match value {
        Value::Task(task) => refer(task, visit),
        Value::Service(scope) => refer_scope(scope, visit),
        value => {
            if let Some((_, references)) = value.shared() {
                visit(value, references);
            }
        }
    }
}

fn refer_values<'a>(values: impl IntoIterator<Item = &'a Value>, visit: Visit<'_>) {
    values
        .into_iter()
        .for_each(|value| refer_value(value, visit));
}

fn refer_fields(fields: &Fields, visit: Visit<'_>) {
    // What shares its parts is the same, whichever value they are in.
    refer_value(&Value::Struct(fields.clone()), &mut |thing, references| {
        visit(thing, references - 1);
    });
}

fn refer_items(items: &[Item], visit: Visit<'_>) {
    for item in items {
        match item {
            Item::Waiting | Item::Choice(_, None) | Item::Slot(Shown::Nothing) => {}
            Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node)) => {
                refer(node, visit);
            }
            Item::Comp(scope) | Item::Choice(_, Some(scope)) | Item::Slot(Shown::Block(scope)) => {
                refer_scope(scope, visit);
            }
            Item::Slot(Shown::Comp(scope, made)) => {
                refer_scope(scope, visit);
                refer(made, visit);
            }
            Item::For(items) => {
                refer_scopes(&items.blocks, visit);
                if let Some(lazy) = &items.lazy {
                    refer_values(&lazy.values, visit);
                }
            }
            Item::Provide(scope, provided) => {
                refer_scope(scope, visit);
                refer_all(provided, visit);
            }
        }
    }
}

fn refer_body(body: &Body, visit: Visit<'_>) {
    match body {
        Body::Nothing => {}
        Body::Code(saved) | Body::Defers(saved) => {
            refer_scopes(&saved.scope, visit);
            refer_values(&saved.values, visit);
        }
        Body::Worker(map, _, task) => {
            refer(map, visit);
            refer(task, visit);
        }
    }
}

impl Scope {
    fn references(&self, holds: &Holds, visit: Visit<'_>) {
        refer_scopes(&self.outer, visit);
        refer_scopes(&*self.inner.borrow(), visit);
        refer(&self.level, visit);
        refer_items(&self.contents.borrow(), visit);
        let cells = &self.plan.cells[self.block];
        for (slot, cell) in self.cells.iter().zip(&**cells) {
            if holds.cells[cell.index()] {
                refer_value(&slot.value.borrow(), visit);
            }
        }
        let Some(inst) = &self.inst else { return };
        refer_scopes(&inst.handler_scope, visit);
        refer_all(&inst.root, visit);
        refer_scopes(inst.services.borrow().iter().map(|(_, scope)| scope), visit);
        refer_all(inst.contexts.borrow().iter().map(|(_, cell)| cell), visit);
        refer_all(&*inst.tasks.borrow(), visit);
        refer_all(&*inst.mounted.borrow(), visit);
        refer_scopes(&*inst.dirty.borrow(), visit);
        for (watch, holds) in inst.watches.borrow().iter().zip(&holds.watches) {
            if *holds {
                refer_value(&watch.known, visit);
            }
            refer_all(&watch.run, visit);
        }
        for (load, plan) in inst.loads.borrow().iter().zip(&self.plan.loads) {
            let inputs = load.inputs.iter().flatten().zip(&plan.inputs);
            let inputs = inputs.filter(|(_, cell)| holds.cells[cell.index()]);
            refer_values(inputs.filter_map(|(value, _)| value.as_ref()), visit);
            refer_all(&load.run, visit);
        }
    }
}

impl Task {
    fn references(&self, visit: Visit<'_>) {
        refer_scopes(&self.owner, visit);
        refer_value(&self.value.borrow(), visit);
        refer_all(&*self.calls.borrow(), visit);
        refer_all(&*self.awaiters.borrow(), visit);
        refer_all(&*self.map.borrow(), visit);
        if let First::Won(value) = &*self.first.borrow() {
            refer_value(value, visit);
        }
        if let Some(Pending::Until(holds)) = &*self.pending.borrow() {
            // The one for this value isn't a reference of the task.
            refer_value(&Value::Func(holds.clone()), &mut |thing, references| {
                visit(thing, references - 1);
            });
        }
        refer_body(&self.body.borrow(), visit);
    }
}

impl Thing {
    fn address(&self) -> usize {
        match self {
            Self::Scope(it) => it.address(),
            Self::Task(it) => it.address(),
            Self::MapAsync(it) => it.address(),
            Self::Node(it) => it.address(),
            Self::Press(it) => it.address(),
            Self::Root(it) => it.address(),
            Self::Made(it) => it.address(),
            Self::Level(it) => it.address(),
            Self::Entries(it) => it.address(),
            Self::Provided(it) => it.address(),
            Self::Context(it) => it.address(),
            Self::Value(it) => it.address(),
        }
    }

    /// Everything that it refers to and that is known here.
    fn references(&self, holds: &Holds, visit: Visit<'_>) {
        match self {
            Self::Scope(scope) => scope.references(holds, visit),
            Self::Task(task) => task.references(visit),
            Self::MapAsync(map) => {
                refer_all(&*map.workers.borrow(), visit);
                refer_value(&Value::List(map.items.clone()), &mut |thing, references| {
                    visit(thing, references - 1);
                });
                refer_value(
                    &Value::Func(map.change.clone()),
                    &mut |thing, references| {
                        visit(thing, references - 1);
                    },
                );
                refer_values(&*map.results.borrow(), visit);
            }
            Self::Node(node) => {
                refer_scope(&node.scope, visit);
                refer_items(&node.children.borrow(), visit);
                refer_scopes(&node.inner, visit);
                refer_scopes(&*node.gestures.borrow(), visit);
                refer_all(&node.root, visit);
                refer_scopes(&*node.sized.borrow(), visit);
                refer_scopes(&*node.asking.borrow(), visit);
                refer_all(&node.level, visit);
                refer_all(&*node.presses.borrow(), visit);
            }
            Self::Press(press) => refer_scopes(&*press.claimed.borrow(), visit),
            Self::Root(root) => {
                refer_scopes(&root.site, visit);
                refer_all(&*root.given.borrow(), visit);
                refer_all(&root.next, visit);
                refer_scopes(&*root.gestures.borrow(), visit);
            }
            Self::Made(made) => {
                refer_scopes(&made.scope, visit);
                refer_values(&made.given, visit);
            }
            Self::Level(level) => {
                refer_all(&level.around, visit);
                refer(&level.entries, visit);
                refer_all(&level.defaults, visit);
            }
            Self::Entries(entries) => {
                for entry in &*entries.borrow() {
                    match entry {
                        Entry::Service(_, provided) => refer(provided, visit),
                        Entry::Context(_, cell) => refer(cell, visit),
                    }
                }
            }
            Self::Provided(provided) => {
                refer_scopes(provided.instance.get(), visit);
                match &provided.how {
                    How::Plan(_, scope) => refer_scopes(scope, visit),
                    How::Values(_, values) => {
                        refer_values(values.iter().map(|(_, value)| value), visit);
                    }
                    How::Default(_) | How::App(_) | How::Made => {}
                }
            }
            Self::Context(cell) => refer_value(&cell.value.borrow(), visit),
            Self::Value(value) => match value {
                Value::Some(inner) => refer_value(inner, visit),
                Value::Struct(parts) | Value::Enum(_, parts) => {
                    refer_values(parts.as_slice(), visit);
                }
                Value::List(list) => refer_values(list.as_values().into_iter().flatten(), visit),
                Value::Map(map) => map
                    .iter()
                    .for_each(|(key, value)| refer_values([key, value], visit)),
                Value::Set(set) => refer_values(set.iter(), visit),
                Value::Func(closure) => {
                    refer_fields(&closure.captures, visit);
                    refer_scopes(&closure.scope, visit);
                }
                Value::View(view) => match &**view {
                    View::Text(_) => {}
                    View::Block(block) => {
                        refer_fields(&block.args, visit);
                        refer_scope(&block.scope, visit);
                    }
                    View::Comp(made) => refer(made, visit),
                },
                _ => {}
            },
        }
    }

    /// Forgets what can change. Everything else was there before the thing itself, so no circle goes only through that.
    fn let_go(&self) {
        match self {
            Self::Scope(scope) => {
                for slot in &scope.cells {
                    slot.value.take();
                }
                scope.contents.take();
                scope.inner.take();
                if let Some(inst) = &scope.inst {
                    inst.services.take();
                    inst.contexts.take();
                    inst.tasks.take();
                    inst.mounted.take();
                    inst.watches.take();
                    inst.loads.take();
                    inst.dirty.take();
                }
            }
            Self::Task(task) => {
                task.value.take();
                task.calls.take();
                task.awaiters.take();
                task.pending.take();
                task.map.take();
                task.first.take();
                task.body.take();
            }
            Self::MapAsync(map) => {
                map.workers.take();
                map.results.take();
            }
            Self::Node(node) => {
                node.children.take();
                node.gestures.take();
                node.sized.take();
                node.asking.take();
                node.presses.take();
            }
            Self::Press(press) => {
                press.claimed.take();
            }
            Self::Root(root) => {
                root.given.take();
                root.gestures.take();
            }
            Self::Entries(entries) => {
                entries.take();
            }
            Self::Context(cell) => {
                cell.value.take();
            }
            Self::Made(_) | Self::Level(_) | Self::Provided(_) | Self::Value(_) => {}
        }
    }
}
