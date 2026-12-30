//! Instances of components and of their blocks.

use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use mosaic_base::{Idx, Span};
use mosaic_ir::{BlockId, CellId, CompId, ContextId, FuncId, ServiceId};

use crate::Value;
use crate::plan::{CompPlan, ProvidePlan};
use crate::task::Task;
use crate::views::{Item, Root};

/// What lives as long as a part of the interface: an instance of a component or service with its cells, or one appearance
/// of a block in it.
pub struct Scope {
    pub(crate) plan: Rc<CompPlan>,
    /// Which block. The first one for an instance.
    pub(crate) block: BlockId,
    /// The block around it in the source. Nothing for an instance.
    pub(crate) outer: Option<Rc<Scope>>,
    pub(crate) cells: Box<[Slot]>,
    /// Block instances in it, as the source nests them, wherever they are shown.
    pub(crate) inner: RefCell<Vec<Rc<Scope>>>,
    /// Its place in the list of the block around it.
    pub(crate) index: Cell<u32>,
    /// What it is shown in.
    pub(crate) above: RefCell<Weak<Scope>>,
    /// Services and contexts for what is shown in it.
    pub(crate) level: Rc<Level>,
    pub(crate) contents: RefCell<Vec<Item>>,
    /// When each piece of code in its views ran last.
    pub(crate) ran: Box<[Ran]>,
    pub(crate) flags: Cell<Flags>,
    pub(crate) gone: Cell<bool>,
    /// In which pass over the views it was made.
    pub(crate) made: Cell<u32>,
    /// What only a whole instance has.
    pub(crate) inst: Option<Box<Inst>>,
    /// What library functions keep.
    native: RefCell<Option<Box<dyn Any>>>,
}

/// A cell with its value.
#[derive(Default)]
pub(crate) struct Slot {
    pub value: RefCell<Value>,
    /// When it changed last.
    pub changed: Cell<u64>,
    /// When what reads it was flagged last, as an epoch of [`crate::runtime::Changes`].
    pub marked: Cell<u64>,
    /// For computed values: when the code ran last. 0 before that, and [`GIVEN`] for a property with an argument.
    pub seen: Cell<u64>,
    /// For computed values: up to when it is known that nothing has changed. With [`NO_VALUE`] added if the code stopped when it ran last.
    pub checked: Cell<u64>,
}

/// Added to [`Slot::checked`] while a computed value has no value, because its code stops. The program goes on until somebody reads it.
pub(crate) const NO_VALUE: u64 = 1 << 63;

impl Slot {
    /// Whether this is a computed value whose code stopped when it ran last. What is in the slot then is old.
    pub fn has_no_value(&self) -> bool {
        self.checked.get() & NO_VALUE != 0
    }
}

/// When a piece of code in a view ran.
#[derive(Default)]
pub(crate) struct Ran {
    pub seen: Cell<u64>,
    pub due: Cell<Due>,
}

/// Whether a piece of code in a view runs in this pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Due {
    #[default]
    No,
    /// If something that it reads really has another value.
    Maybe,
    Yes,
}

/// See [`Slot::seen`].
pub(crate) const GIVEN: u64 = u64::MAX;

/// What only a whole instance has.
pub(crate) struct Inst {
    /// Handlers of its events, and where they belong.
    pub handlers: Box<[(u32, FuncId)]>,
    pub handler_scope: Option<Rc<Scope>>,
    /// What it is where it is shown. Services are nowhere.
    pub root: Option<Rc<Root>>,
    /// Which window it is in.
    pub window: u32,
    /// Services that it has found.
    pub services: RefCell<Vec<(ServiceId, Rc<Scope>)>>,
    pub contexts: RefCell<Vec<(ContextId, Rc<ContextCell>)>>,
    /// Running tasks, the newest last.
    pub tasks: RefCell<Vec<Rc<Task>>>,
    /// `mount`s that have ended, with `defer`s that wait for the end of the instance.
    pub mounted: RefCell<Vec<Rc<Task>>>,
    pub watches: RefCell<Vec<Watch>>,
    pub loads: RefCell<Vec<Load>>,
    /// Width and height that its root view was given last.
    pub size: Cell<(f64, f64)>,
    /// They are known.
    pub is_sized: Cell<bool>,
    pub size_changed: Cell<u64>,
    /// Whether the pointer, a press or the focus is somewhere in it: a bit for each [`mosaic_abi::Interaction`].
    pub state: Cell<u8>,
    pub state_changed: Cell<u64>,
    /// The number of the frame in which it heard of another size than its first last. See [`crate::Runtime`]'s `frame_count`.
    pub resized_in: Cell<u64>,
    /// When the code that draws or places ran last.
    pub looked: Cell<u64>,
    /// Blocks with the flag [`Flags::VIEWS`].
    pub dirty: RefCell<Vec<Rc<Scope>>>,
    /// Instances that use this service.
    pub users: Users,
    /// Events that a test sees.
    pub heard: Option<RefCell<Vec<Value>>>,
    /// Its `mount`s didn't run yet.
    pub is_fresh: Cell<bool>,
}

impl Inst {
    pub(crate) fn new(window: u32) -> Self {
        Self {
            handlers: Box::default(),
            handler_scope: None,
            root: None,
            window,
            services: RefCell::default(),
            contexts: RefCell::default(),
            tasks: RefCell::default(),
            mounted: RefCell::default(),
            watches: RefCell::default(),
            loads: RefCell::default(),
            size: Cell::default(),
            is_sized: Cell::default(),
            size_changed: Cell::default(),
            state: Cell::default(),
            state_changed: Cell::default(),
            resized_in: Cell::default(),
            looked: Cell::default(),
            dirty: RefCell::default(),
            users: Users::default(),
            heard: None,
            is_fresh: Cell::default(),
        }
    }
}

/// Instances that read something, which has to tell them when it changes.
#[derive(Default)]
pub(crate) struct Users(RefCell<UserList>);

#[derive(Default)]
struct UserList {
    all: Vec<Weak<Scope>>,
    /// How many were left when those that are gone were forgotten last.
    living: usize,
}

impl UserList {
    fn forget_gone(&mut self) {
        self.all
            .retain(|user| user.upgrade().is_some_and(|user| !user.gone.get()));
        self.living = self.all.len();
    }
}

impl Users {
    pub(crate) fn add(&self, user: &Rc<Scope>) {
        let mut list = self.0.borrow_mut();
        // Something that never changes can still have users that come and go.
        if list.all.len() > 2 * list.living.max(16) {
            list.forget_gone();
        }
        list.all.push(Rc::downgrade(user));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.borrow().all.is_empty()
    }

    /// Those that are still there.
    pub(crate) fn living(&self) -> Vec<Rc<Scope>> {
        let mut list = self.0.borrow_mut();
        let found: Vec<Rc<Scope>> = list
            .all
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|scope| !scope.gone.get())
            .collect();
        if found.len() < list.all.len() {
            list.forget_gone();
        }
        found
    }
}

/// A `watch`.
#[derive(Default)]
pub(crate) struct Watch {
    /// The value that it remembers.
    pub known: Value,
    /// When its expression was looked at last. 0 while it waits for the size.
    pub seen: u64,
    pub run: Option<Rc<Task>>,
}

/// An `async computed`.
#[derive(Default)]
pub(crate) struct Load {
    /// What its inputs were when the last run started, with nothing for one whose code would have stopped the program. Nothing at all before that.
    pub inputs: Option<Vec<Option<Value>>>,
    /// `reload()` was called.
    pub asked: bool,
    pub run: Option<Rc<Task>>,
    /// Whether the run goes on for inputs that are others by now.
    pub outdated: Outdated,
}

/// Whether the run of an `async computed` that only computes is out of date.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Outdated {
    #[default]
    No,
    /// It may still go on, until the timer with this number.
    Since(u64),
    TooLong,
}

/// The theme for a part of the tree.
#[derive(Debug)]
pub(crate) struct ThemeAt {
    /// Without one, that around it.
    pub theme: Cell<Option<crate::value::Theme>>,
    /// The next one around it.
    pub around: Option<Rc<ThemeAt>>,
}

/// What has to be looked at.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Flags(u16);

impl Flags {
    pub(crate) const NONE: Self = Self(0);
    /// Code in its views may be out of date.
    pub(crate) const VIEWS: Self = Self(1);
    /// There is something to do for the views in something shown in it.
    pub(crate) const VIEWS_IN: Self = Self(2);
    /// Blocks of the instance have the flag before.
    pub(crate) const BEGIN: Self = Self(4);
    pub(crate) const WATCHES: Self = Self(8);
    pub(crate) const WATCHES_IN: Self = Self(16);
    pub(crate) const LOADS: Self = Self(32);
    pub(crate) const LOADS_IN: Self = Self(64);
    /// Code in its views has to run.
    pub(crate) const DUE: Self = Self(128);
    /// Its `mount`s or `appear` handlers have to run.
    pub(crate) const FRESH: Self = Self(256);
    pub(crate) const FRESH_IN: Self = Self(512);
    /// A view in it waits for the size of the instance.
    pub(crate) const WAITS: Self = Self(1024);

    pub(crate) const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The flags for everything around something with these.
    const fn above(self) -> Self {
        let mut above = 0;
        if self.has(Self(2 | 4 | 128)) {
            above |= 2;
        }
        if self.has(Self(8 | 16)) {
            above |= 16;
        }
        if self.has(Self(32 | 64)) {
            above |= 64;
        }
        if self.has(Self(256 | 512)) {
            above |= 512;
        }
        Self(above)
    }
}

impl Scope {
    /// Makes an instance or a block instance without contents. Its cells are empty.
    pub(crate) fn new(
        plan: Rc<CompPlan>,
        block: BlockId,
        cells: u16,
        outer: Option<Rc<Self>>,
        level: Rc<Level>,
        inst: Option<Box<Inst>>,
    ) -> Rc<Self> {
        let reactions = plan.blocks.get(block).map_or(0, |b| b.reactions.len());
        Rc::new(Self {
            ran: (0..reactions).map(|_| Ran::default()).collect(),
            plan,
            block,
            outer,
            cells: (0..cells).map(|_| Slot::default()).collect(),
            inner: RefCell::default(),
            index: Cell::new(0),
            above: RefCell::default(),
            level,
            contents: RefCell::default(),
            flags: Cell::default(),
            gone: Cell::new(false),
            made: Cell::new(0),
            inst,
            native: RefCell::default(),
        })
    }

    /// Which component it is an instance of, or a part of one.
    pub fn component(&self) -> CompId {
        self.plan.comp
    }

    /// The instance that the block belongs to.
    pub(crate) fn instance(self: &Rc<Self>) -> &Rc<Self> {
        let mut at = self;
        while let Some(outer) = &at.outer {
            at = outer;
        }
        at
    }

    /// Where the component is called that it belongs to, and the components around those calls, the innermost first.
    pub(crate) fn calls(self: &Rc<Self>) -> Vec<Span> {
        let mut calls = Vec::new();
        let mut scope = Some(self);
        while let Some(at) = scope {
            let inst = at.instance().inst.as_ref();
            let Some(root) = inst.and_then(|inst| inst.root.as_ref()) else {
                break;
            };
            calls.extend(root.usage.as_ref().map(|usage| usage.span));
            scope = root.site.as_ref();
        }
        calls
    }

    /// What only the whole instance has.
    pub(crate) fn inst(&self) -> &Inst {
        let mut at = self;
        while let Some(outer) = &at.outer {
            at = outer;
        }
        at.inst
            .as_ref()
            .expect("the outermost block is an instance")
    }

    /// The block so many blocks further out.
    pub(crate) fn out(self: &Rc<Self>, hops: u8) -> &Rc<Self> {
        let mut at = self;
        for _ in 0..hops {
            at = at.outer.as_ref().expect("there is a block further out");
        }
        at
    }

    /// The cell with this number, counted in the block that has it.
    pub(crate) fn slot(&self, hops: u8, index: u16) -> &Slot {
        let mut at = self;
        for _ in 0..hops {
            at = at.outer.as_ref().expect("there is a block further out");
        }
        &at.cells[index as usize]
    }

    /// Whether the value of a cell can have functions or views in it.
    pub(crate) fn is_opaque(&self, index: u16) -> bool {
        let cell = self.plan.cells[self.block][index as usize];
        self.plan.opaque.contains(cell.index())
    }

    /// The block instance around it that belongs to a block of the source, which it is itself in or directly.
    pub(crate) fn at_block(self: &Rc<Self>, block: BlockId) -> &Rc<Self> {
        let mut at = self;
        while at.block != block {
            match &at.outer {
                Some(outer) => at = outer,
                None => break,
            }
        }
        at
    }

    /// Remembers what has to be looked at, here and in everything around it.
    pub(crate) fn flag(&self, flags: Flags) {
        self.flags.set(self.flags.get().and(flags));
        let above = flags.above();
        let mut next = self.above.borrow().upgrade();
        while let Some(scope) = next {
            let old = scope.flags.get();
            let new = old.and(above);
            if new == old {
                return;
            }
            scope.flags.set(new);
            next = scope.above.borrow().upgrade();
        }
    }

    pub(crate) fn clear(&self, flags: Flags) {
        self.flags.set(self.flags.get().without(flags));
    }

    /// Puts it into the list of the block around it.
    pub(crate) fn join(self: &Rc<Self>) {
        if let Some(outer) = &self.outer {
            let mut inner = outer.inner.borrow_mut();
            self.index.set(inner.len() as u32);
            inner.push(self.clone());
        }
    }

    /// Takes it out of the list again.
    pub(crate) fn leave(self: &Rc<Self>) {
        if let Some(outer) = &self.outer {
            let mut inner = outer.inner.borrow_mut();
            let at = self.index.get() as usize;
            if inner.get(at).is_some_and(|scope| Rc::ptr_eq(scope, self)) {
                inner.swap_remove(at);
                if let Some(moved) = inner.get(at) {
                    moved.index.set(at as u32);
                }
            }
        }
    }

    /// What a library function of a service keeps in the instance. Each type has one type of data.
    ///
    /// # Panics
    /// When it is used with another type of data than before, or by `f` itself.
    pub fn native<T: Default + 'static, R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let mut data = self.native.borrow_mut();
        let data = data.get_or_insert_with(|| Box::new(T::default()));
        f(data
            .downcast_mut()
            .expect("one type of data for each service"))
    }

    /// Forgets everything that could hold on to it.
    pub(crate) fn dissolve(self: &Rc<Self>) {
        for slot in &self.cells {
            slot.value.take();
        }
        for item in self.contents.take() {
            item.dissolve();
        }
        for block in self.inner.take() {
            block.dissolve();
        }
        if let Some(inst) = &self.inst {
            inst.services.take();
            inst.contexts.take();
            inst.tasks.take();
            inst.mounted.take();
            inst.watches.take();
            inst.loads.take();
            inst.dirty.take();
            if let Some(root) = &inst.root {
                root.gestures.take();
            }
        }
        self.level.dissolve();
    }
}

impl fmt::Debug for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "an instance of {:?}", self.plan.comp)?;
        if self.outer.is_some() {
            write!(f, ", block {}", self.block.index())?;
        }
        Ok(())
    }
}

/// Services and contexts that were provided together, and what is around them.
pub(crate) struct Level {
    pub around: Option<Rc<Level>>,
    /// Shared with the levels for its own services, which don't see themselves.
    pub entries: Rc<RefCell<Vec<Entry>>>,
    /// This service isn't seen here.
    pub hidden: Option<ServiceId>,
    /// The theme for what is shown here, if it is another one than around it.
    pub theme: Option<Rc<ThemeAt>>,
    /// What the program or a `render` with services of its own provides also has the implementations and values that nobody provides, made when
    /// they are first needed.
    pub defaults: Option<Rc<RefCell<Vec<Entry>>>>,
}

/// What a level provides.
#[derive(Clone)]
pub(crate) enum Entry {
    Service(ServiceId, Rc<Provided>),
    Context(ContextId, Rc<ContextCell>),
}

/// An implementation of a service, which is made when it is first needed.
pub(crate) struct Provided {
    pub how: How,
    pub instance: OnceCell<Rc<Scope>>,
    /// What it is shown in, for a service that is provided to a part of the tree.
    pub above: RefCell<Weak<Scope>>,
    pub is_making: Cell<bool>,
}

/// How an implementation is made.
pub(crate) enum How {
    /// Without arguments.
    Default(CompId),
    /// With arguments whose code belongs to a block.
    Plan(Rc<ProvidePlan>, Option<Rc<Scope>>),
    /// With values.
    Values(CompId, Vec<(CellId, Value)>),
    /// With arguments that the app gives, by position in its list.
    App(usize),
    /// It was there before.
    Made,
}

impl Provided {
    pub(crate) fn new(how: How) -> Rc<Self> {
        Rc::new(Self {
            how,
            instance: OnceCell::new(),
            above: RefCell::default(),
            is_making: Cell::new(false),
        })
    }
}

/// The value of a context, from one `provide`.
#[derive(Default)]
pub(crate) struct ContextCell {
    pub value: RefCell<Value>,
    pub changed: Cell<u64>,
    /// Instances that read it.
    pub users: Users,
}

pub(crate) fn service_in(entries: &[Entry], wanted: ServiceId) -> Option<Rc<Provided>> {
    entries.iter().find_map(|entry| match entry {
        Entry::Service(service, provided) if *service == wanted => Some(provided.clone()),
        _ => None,
    })
}

pub(crate) fn context_in(entries: &[Entry], wanted: ContextId) -> Option<Rc<ContextCell>> {
    entries.iter().find_map(|entry| match entry {
        Entry::Context(context, cell) if *context == wanted => Some(cell.clone()),
        _ => None,
    })
}

impl Level {
    pub(crate) fn new(
        around: Option<Rc<Self>>,
        entries: Vec<Entry>,
        theme: Option<Rc<ThemeAt>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            around,
            entries: Rc::new(RefCell::new(entries)),
            hidden: None,
            theme,
            defaults: None,
        })
    }

    /// What `app` or `with` provides.
    pub(crate) fn outermost(around: Option<Rc<Self>>, entries: Vec<Entry>) -> Rc<Self> {
        let entries = Rc::new(RefCell::new(entries));
        Rc::new(Self {
            around,
            entries,
            hidden: None,
            theme: None,
            defaults: Some(Rc::default()),
        })
    }

    /// Where the implementations and values are kept that nobody provides, and the level that has them.
    pub(crate) fn defaults(&self) -> (&Self, &Rc<RefCell<Vec<Entry>>>) {
        let mut level = self;
        loop {
            match (&level.defaults, level.around.as_deref()) {
                (Some(defaults), _) => return (level, defaults),
                (None, Some(around)) => level = around,
                (None, None) => unreachable!("every place is inside of what the program provides"),
            }
        }
    }

    /// Lets go of everything, which could refer to this again.
    pub(crate) fn dissolve(&self) {
        self.entries.take();
        if let Some(defaults) = &self.defaults {
            defaults.take();
        }
    }

    /// The same level for the implementation of one of its services, or for one that nobody provides.
    pub(crate) fn hiding(&self, hidden: Option<ServiceId>) -> Rc<Self> {
        Rc::new(Self {
            around: self.around.clone(),
            entries: self.entries.clone(),
            hidden,
            theme: self.theme.clone(),
            defaults: self.defaults.clone(),
        })
    }

    /// The implementation of a service, and the level that has it.
    pub(crate) fn service(self: &Rc<Self>, wanted: ServiceId) -> Option<(Rc<Provided>, Rc<Self>)> {
        let mut at = Some(self);
        while let Some(level) = at {
            if level.hidden != Some(wanted) {
                let found = service_in(&level.entries.borrow(), wanted);
                if let Some(found) = found {
                    return Some((found, level.clone()));
                }
            }
            at = level.around.as_ref();
        }
        None
    }

    /// The theme of the nearest view around it that has one.
    pub(crate) fn theme_here(&self) -> Option<Rc<ThemeAt>> {
        let mut at = Some(self);
        while let Some(level) = at {
            if let Some(theme) = &level.theme {
                return Some(theme.clone());
            }
            at = level.around.as_deref();
        }
        None
    }

    pub(crate) fn context(&self, wanted: ContextId) -> Option<Rc<ContextCell>> {
        let mut at = Some(self);
        while let Some(level) = at {
            let found = context_in(&level.entries.borrow(), wanted);
            if found.is_some() {
                return found;
            }
            at = level.around.as_deref();
        }
        None
    }
}
