//! Runs a function for every item of lists: on a graphics card where that is faster, and otherwise on the processor.
//!
//! ```
//! use mosaic_compute::{Arg, Column, Compute, Error, Kernel, Shader};
//!
//! // `mosaic_shader::Kernel` writes shaders. Without one, everything runs on the processor.
//! let double = Kernel::new(Shader::none(1), |items, columns, out| {
//!     let [Column::Each(x)] = columns else { return Ok(()) };
//!     items.zip(out).for_each(|(i, out)| *out = x[i] * 2);
//!     Ok(())
//! });
//! let mut compute = Compute::new();
//! let numbers = compute.list(1, vec![1, 2, 3]);
//! let doubled = compute.over(&double, vec![Arg::Each(numbers)])?;
//! let doubled = compute.wait(doubled)?;
//! assert_eq!(compute.read(&doubled)?[..], [2, 4, 6]);
//! # Ok::<(), Error>(())
//! ```
//!
//! - **What is right.** The function for the processor defines the result. Kernels of integers give the same on a card, and stop for the same item: the
//!   first one that does. If one stops there, the processor computes this item again and says why. Kernels with floating-point numbers run on a card
//!   only after [`Kernel::nearly`], because there `float` has 32 bits. If one of these stops only there, the processor computes everything, and this
//!   kernel from then on.
//! - **Where.** The first items of a new kernel show what it costs on the processor. The card gets it when it could have saved as much as preparing it and
//!   a try there cost, and shows the cost there. From then on the faster place is taken, which depends on the number of items and on where the lists are,
//!   and the other one gets a try now and then. No single measurement counts, because a computer may be busy with something else at that moment. So a
//!   program never loses more with a card than the card could have saved. [`Compute::memory`] is for remembering it until the program runs again.
//! - **Long items.** While a card computes one item, it does nothing else, and the screen stands still. So its loops have a limit for each item. If one needs
//!   more, the processor computes all of them, and this kernel from then on.
//! - **Data** goes to the card once, and results stay there until somebody reads them.
//! - **Time.** Work is cut into pieces of a few milliseconds, because a card that computes doesn't paint. [`Compute::poll`] does one and returns.
//! - **A card that is lost** is no error. What was only there is made again, on the card if it comes back, and otherwise on the processor.
//!
//! Values are words with 32 bits, as `mosaic_shader::Kernel` says: an integer, color or number of a case is one, `bool` is 0 or 1, and `float` is a
//! number with 32 bits. The fields of a structure follow each other.

mod card;
mod costs;
mod data;
mod job;
#[cfg(target_vendor = "apple")]
mod metal;
#[cfg(not(target_arch = "wasm32"))]
mod opengl;
mod pace;
mod processor;
#[cfg(test)]
mod tests;
#[cfg(all(feature = "vulkan", not(target_arch = "wasm32")))]
mod vulkan;
#[cfg(target_arch = "wasm32")]
mod web;

use std::borrow::Cow;
use std::cell::Cell;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

use card::{Buffer, Card, Program, Trouble};
use costs::{Costs, PREPARING};
use data::{Node, State, Trash, Waste};
use pace::Pace;

pub use data::Data;
pub use job::Job;
#[cfg(all(feature = "vulkan", not(target_arch = "wasm32")))]
pub use mosaic_vulkan;
pub use processor::{Column, Reference};

/// A kernel for graphics cards: what `mosaic_shader::Kernel` has. Only what is for the system on which the program runs is needed.
#[derive(Clone, Debug, Default)]
pub struct Shader {
    /// For macOS and iOS.
    pub metal: Cow<'static, str>,
    /// For OpenGL with compute shaders.
    pub compute: Cow<'static, str>,
    /// For Vulkan: what `mosaic_spirv::kernel` makes of the text for WebGPU. Drivers don't look whether it is right.
    pub spirv: Cow<'static, [u32]>,
    /// For WebGPU.
    pub wgsl: Cow<'static, str>,
    /// For WebGL 2.
    pub pixels: Cow<'static, str>,
    /// How many words a result has.
    pub result: usize,
    /// How many words an item has, for each parameter that is a list, also if it is [one for all](Arg::Whole).
    pub lists: Cow<'static, [usize]>,
    /// Whether results are the same as on the processor, to the last bit.
    pub exact: bool,
}

impl Shader {
    /// None at all, for a kernel that only the processor can run. Results have so many words.
    pub const fn none(result: usize) -> Self {
        Self {
            metal: Cow::Borrowed(""),
            compute: Cow::Borrowed(""),
            spirv: Cow::Borrowed(&[]),
            wgsl: Cow::Borrowed(""),
            pixels: Cow::Borrowed(""),
            result,
            lists: Cow::Borrowed(&[]),
            exact: false,
        }
    }

    /// Whether there is something for a system.
    fn is_for(&self, system: System) -> bool {
        match system {
            System::Metal => !self.metal.is_empty(),
            System::OpenGl => !self.compute.is_empty(),
            System::Vulkan => !self.spirv.is_empty(),
            System::Web => !self.wgsl.is_empty() || !self.pixels.is_empty(),
        }
    }
}

/// A way to graphics cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
enum System {
    Metal,
    OpenGl,
    Vulkan,
    Web,
}

impl System {
    /// The one that programs use here if nobody says anything else.
    const HERE: Self = if cfg!(target_vendor = "apple") {
        Self::Metal
    } else if cfg!(target_arch = "wasm32") {
        Self::Web
    } else {
        Self::OpenGl
    };
}

/// A function that can run for every item of lists.
pub struct Kernel {
    shader: Shader,
    reference: Box<Reference>,
    nearly: bool,
    /// Stands for it in what is remembered.
    key: u64,
    /// An item was too long for the card, or stopped only there, so it isn't asked again.
    is_unfit: Cell<bool>,
}

impl Kernel {
    /// Puts together the versions for cards and for the processor.
    pub fn new(
        shader: Shader,
        reference: impl Fn(Range<usize>, &[Column], &mut [u32]) -> Result<(), (usize, u32)>
        + Send
        + Sync
        + 'static,
    ) -> Rc<Self> {
        Rc::new(Self::make(shader, Box::new(reference), false))
    }

    /// The same for a kernel whose results may be slightly different on a card, because it has floating-point numbers.
    pub fn nearly(
        shader: Shader,
        reference: impl Fn(Range<usize>, &[Column], &mut [u32]) -> Result<(), (usize, u32)>
        + Send
        + Sync
        + 'static,
    ) -> Rc<Self> {
        Rc::new(Self::make(shader, Box::new(reference), true))
    }

    fn make(shader: Shader, reference: Box<Reference>, nearly: bool) -> Self {
        let texts = [&shader.metal, &shader.compute, &shader.wgsl, &shader.pixels];
        let key = if shader.spirv.is_empty() && texts.iter().all(|text| text.is_empty()) {
            costs::key_for_now()
        } else {
            costs::key(&texts.map(|text| &**text), &shader.spirv)
        };
        Self {
            shader,
            reference,
            nearly,
            key,
            is_unfit: Cell::new(false),
        }
    }

    fn may_use_card(&self, system: System) -> bool {
        self.shader.is_for(system) && (self.shader.exact || self.nearly) && !self.is_unfit.get()
    }
}

impl fmt::Debug for Kernel {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Kernel")
            .field("lists", &self.shader.lists)
            .field("result", &self.shader.result)
            .finish_non_exhaustive()
    }
}

/// An argument of a kernel.
#[derive(Clone, Debug)]
pub enum Arg {
    /// A value for each item.
    Each(Data),
    /// The words of one value for all items: as many as this parameter of the kernel has. Nobody checks that, and on a card, a wrong number of them
    /// changes the parameters that follow.
    Same(Rc<[u32]>),
    /// A list that every item can read anywhere. A reference gets all of its words, as [`Column::Same`].
    Whole(Data),
}

/// Something that computes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The processor, with all its threads.
    Processor,
    /// The graphics card.
    Card,
}

/// Why there is no result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    /// Two lists have different counts: `kernel.counts`.
    Counts(usize, usize),
    /// The kernel stopped, and this is the first item for which it does.
    Stopped {
        /// Its position.
        at: usize,
        /// Why: what the function for the processor gave.
        code: u32,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Counts(a, b) => {
                write!(f, "the lists have different counts: {a} and {b}")
            }
            Self::Stopped { at, .. } => write!(f, "the kernel stopped for item {at}"),
        }
    }
}

impl std::error::Error for Error {}

/// Finds a card, or gives nothing if that isn't done yet.
type Connect = Box<dyn FnMut() -> Result<Option<Box<dyn Card>>, String>>;

/// Runs kernels, and knows where they are fast.
pub struct Compute {
    system: System,
    connect: Connect,
    card: Option<Box<dyn Card>>,
    /// How often there will be another try to find one.
    tries: u32,
    /// Number of the card, and of the next one after it was lost.
    generation: u64,
    /// Kernels on the card and how fast it is with them, and those that it doesn't take.
    programs: Vec<(u64, Result<Program, Trouble>, Pace)>,
    /// How long it probably takes to prepare one, in nanoseconds: as long as the last one took. For the first one, what finding the card takes is in it.
    preparing: f64,
    costs: Costs,
    /// The card for which these are, as long as there is none: the one that was lost, or that of an earlier run of the program.
    measured: Option<String>,
    threads: usize,
    only: Option<Place>,
    reports: Vec<String>,
    trash: Trash,
}

impl Default for Compute {
    fn default() -> Self {
        Self::new()
    }
}

/// How often a card may be lost until it isn't looked for any more.
const MOST_LOSSES: u32 = 3;

impl Compute {
    /// Uses the graphics card of this computer, if there is one. It is only looked for when a kernel could need it. A driver that computes on
    /// the processor, such as llvmpipe, is only used if [`only`](Self::only) asks for a card. In a browser, only one of these can have the card of
    /// the page: the first one that needs it, until that goes away.
    ///
    /// On Linux, Windows and Android this needs the feature `vulkan`, and takes the first card that isn't only imitated by the processor. Without the
    /// feature there is [`Compute::with_opengl`] for a context that the program has.
    pub fn new() -> Self {
        #[cfg(all(feature = "vulkan", not(target_arch = "wasm32")))]
        if !cfg!(target_vendor = "apple") {
            return Self::with_vulkan(|card| !card.is_software);
        }
        Self::with(
            System::HERE,
            Box::new(|| {
                #[cfg(target_vendor = "apple")]
                return Ok(Some(Box::new(metal::Metal::new()?)));
                #[cfg(target_arch = "wasm32")]
                return Ok(web::Web::new()?.map(|card| Box::new(card) as Box<dyn Card>));
                #[cfg(not(any(target_vendor = "apple", target_arch = "wasm32")))]
                Err("there is no way to a graphics card".into())
            }),
        )
    }

    /// Computes with Vulkan from 1.1 on, and the first card for which this is true. Another thread opens it, which takes more than a tenth of a second,
    /// and until then kernels run on the processor.
    #[cfg(all(feature = "vulkan", not(target_arch = "wasm32")))]
    pub fn with_vulkan(
        may_use: impl Fn(&mosaic_vulkan::Card) -> bool + Send + Sync + 'static,
    ) -> Self {
        let mut connect = vulkan::connect(std::sync::Arc::new(may_use));
        let connect = move || Ok(connect()?.map(|card| Box::new(card) as Box<dyn Card>));
        Self {
            preparing: vulkan::PRICE,
            ..Self::with(System::Vulkan, Box::new(connect))
        }
    }

    /// Computes with OpenGL from 4.3 on, or OpenGL ES from 3.1 on. `enter` makes a context current, and returns `false` if it is gone. `find` finds
    /// a function by its name, and returns null if there is none. The context can be the one that paints: everything that is bound stays so, except
    /// for storage buffers.
    ///
    /// If the context is lost, `enter` may make another one, as soon as it is called again.
    ///
    /// # Safety
    /// After `enter` returned `true`, that context must be current on this thread as long as the call lasts that asked for it, and `find` must
    /// give functions of this context, which stay valid.
    #[cfg(not(target_arch = "wasm32"))]
    pub unsafe fn with_opengl(
        enter: impl FnMut() -> bool + 'static,
        find: impl FnMut(&std::ffi::CStr) -> *const std::ffi::c_void + 'static,
    ) -> Self {
        let enter = Rc::new(std::cell::RefCell::new(enter));
        let own = enter.clone();
        let mut context = opengl::Context {
            enter: Box::new(move || own.borrow_mut()()),
            find: Box::new(find),
        };
        let connect = move || {
            // SAFETY: the caller promises all of this.
            let mut card = unsafe { opengl::OpenGl::new(&mut context) }?;
            let enter = enter.clone();
            card.enter_with(Box::new(move || enter.borrow_mut()()));
            Ok(Some(Box::new(card) as Box<dyn Card>))
        };
        Self::with(System::OpenGl, Box::new(connect))
    }

    fn with(system: System, connect: Connect) -> Self {
        Self {
            system,
            connect,
            card: None,
            tries: MOST_LOSSES,
            generation: 0,
            programs: Vec::new(),
            preparing: PREPARING,
            costs: Costs::default(),
            measured: None,
            threads: processor::threads(),
            only: None,
            reports: Vec::new(),
            trash: Trash::default(),
        }
    }

    /// Computes everything in one place, whatever is faster, also on a card that is only software. What can't run on a card still runs on the processor.
    /// For tests.
    pub fn only(&mut self, place: Option<Place>) {
        self.only = place;
    }

    /// Uses so many threads of the processor.
    pub fn threads(&mut self, count: usize) {
        self.threads = count.max(1);
    }

    /// What is worth keeping until the program runs again: how fast which kernels are.
    pub fn memory(&self) -> String {
        let card = self.card.as_ref().map(|card| card.name());
        match card.or(self.measured.as_deref()) {
            Some(name) => [name, "\n", &self.costs.write()].concat(),
            None => String::new(),
        }
    }

    /// Takes what [`memory`](Self::memory) gave when the program ran before. What it says is measured again as kernels run, and it doesn't count if
    /// there is another card now.
    pub fn remember(&mut self, memory: &str) {
        let (name, costs) = memory.split_once('\n').unwrap_or_default();
        self.costs = Costs::read(costs);
        self.measured = Some(name.into());
    }

    /// Everything that went wrong with the card since this was asked last, for a log. Nothing here is an error for the program.
    pub fn reports(&mut self) -> Vec<String> {
        std::mem::take(&mut self.reports)
    }

    /// Whether a graphics card is still being looked for, which takes browsers a moment. Kernels run on the processor until then.
    pub fn is_looking(&mut self) -> bool {
        self.latency().is_none() && self.tries > 0
    }

    /// The name of the graphics card, if there is one.
    pub fn card_name(&mut self) -> Option<String> {
        self.latency()?;
        Some(self.card.as_ref()?.name().into())
    }

    /// From now on, everything on the card is gone, as if its driver had been updated: for trying what a program does then.
    pub fn lose(&mut self) {
        self.trouble(Trouble::Lost("somebody wanted that".into()));
    }

    /// A list of values that have so many words each.
    ///
    /// # Panics
    /// If the last value isn't complete.
    pub fn list(&self, words: usize, all: impl Into<Rc<[u32]>>) -> Data {
        let all: Rc<[u32]> = all.into();
        assert_eq!(all.len() % words.max(1), 0, "a value isn't complete");
        let state = State {
            here: Some(all.clone()),
            ..State::default()
        };
        Data::new(words, all.len() / words.max(1), state, &self.trash)
    }

    /// Starts a kernel for the items of lists. All of them have the same count.
    ///
    /// # Errors
    /// If they haven't.
    ///
    /// # Panics
    /// If the arguments don't fit the kernel, none of them is a list, or one is a list of another `Compute`.
    pub fn over(&mut self, kernel: &Rc<Kernel>, args: Vec<Arg>) -> Result<Job, Error> {
        let mut items = None;
        let mut widths = Vec::new();
        for arg in &args {
            if let Arg::Each(data) | Arg::Whole(data) = arg {
                self.own(data);
            }
            if let Arg::Whole(data) = arg {
                widths.push(data.words());
            } else if let Arg::Each(data) = arg {
                widths.push(data.words());
                let first = *items.get_or_insert(data.len());
                if first != data.len() {
                    return Err(Error::Counts(first, data.len()));
                }
            }
        }
        if kernel.shader.is_for(self.system) {
            assert_eq!(widths, *kernel.shader.lists, "words of the lists");
        }
        let items = items.expect("one of the arguments is a list");
        Ok(self.job(kernel, args, items))
    }

    /// What is on a card has a number there, which would stand for something else on the card of another `Compute`.
    fn own(&self, data: &Data) {
        assert!(
            data.node().is_of(&self.trash),
            "the list belongs to another `Compute`"
        );
    }

    fn job(&self, kernel: &Rc<Kernel>, args: Vec<Arg>, items: usize) -> Job {
        let card = kernel.may_use_card(self.system);
        Job::new(kernel.clone(), args, items, card, &self.trash)
    }

    /// Goes on with a job for a few milliseconds. The result, or nothing if there is more to do. After that it gives nothing.
    ///
    /// # Errors
    /// If the kernel stopped, or one that made its lists: these are made again if the card was lost. That happens only for kernels that round in
    /// another way on the processor.
    ///
    /// # Panics
    /// If another `Compute` started the job.
    pub fn poll(&mut self, job: &mut Job) -> Result<Option<Data>, Error> {
        assert!(
            job.is_of(&self.trash),
            "the job belongs to another `Compute`"
        );
        self.clean();
        job.step(self, false)
    }

    /// Goes on with a job until it is done. Browsers don't have this, because there nothing on the card gets done as long as the program doesn't return.
    ///
    /// # Errors
    /// As [`poll`](Self::poll).
    ///
    /// # Panics
    /// If another `Compute` started the job, or [`poll`](Self::poll) has given its result already.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(&mut self, mut job: Job) -> Result<Data, Error> {
        assert!(
            job.is_of(&self.trash),
            "the job belongs to another `Compute`"
        );
        assert!(!job.is_done(), "the job has given its result already");
        self.clean();
        loop {
            if let Some(data) = job.step(self, true)? {
                return Ok(data);
            }
        }
    }

    /// The words of a list, or nothing if they are still on their way.
    ///
    /// # Errors
    /// If the list had to be made again because the card was lost, and the kernel stopped. That happens only for kernels that round in another way on
    /// the processor.
    ///
    /// # Panics
    /// If it is a list of another `Compute`.
    pub fn poll_read(&mut self, data: &Data) -> Result<Option<Rc<[u32]>>, Error> {
        self.own(data);
        self.clean();
        let is_here = self.bring(data.node(), false)?;
        Ok(data.here().filter(|_| is_here))
    }

    /// The words of a list. Waits until they are here, and so browsers don't have this.
    ///
    /// # Errors
    /// As [`poll_read`](Self::poll_read).
    ///
    /// # Panics
    /// As [`poll_read`](Self::poll_read).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(&mut self, data: &Data) -> Result<Rc<[u32]>, Error> {
        self.own(data);
        self.clean();
        loop {
            if self.bring(data.node(), true)?
                && let Some(words) = data.here()
            {
                return Ok(words);
            }
        }
    }

    /// Frees what nobody needs any more.
    fn clean(&mut self) {
        let trash = std::mem::take(&mut *self.trash.borrow_mut());
        let Some(card) = &mut self.card else { return };
        for (generation, waste) in trash {
            if generation != self.generation {
                continue;
            }
            match waste {
                Waste::Memory(buffer) => card.free(buffer),
                Waste::Answer(ticket) => card.forget(ticket),
            }
        }
    }

    /// The card, or a loss if there is none.
    fn card(&mut self) -> Result<&mut (dyn Card + 'static), Trouble> {
        self.card
            .as_deref_mut()
            .ok_or_else(|| Trouble::Lost("there is no card".into()))
    }

    /// The latency of the card, which is looked for if that hasn't been done. Nothing if there is none.
    fn latency(&mut self) -> Option<f64> {
        if self.card.is_none() && self.tries > 0 {
            match (self.connect)() {
                Ok(None) => {}
                Ok(Some(card)) => {
                    if let Some(name) = self.measured.take()
                        && name != card.name()
                    {
                        self.costs = Costs::default();
                    }
                    self.card = Some(card);
                    // Nobody has to open it again.
                    self.preparing = self.preparing.min(PREPARING);
                }
                Err(reason) => {
                    self.tries = 0;
                    self.reports.push(reason);
                }
            }
        }
        Some(self.card.as_ref()?.latency())
    }

    /// Keeps a line for the log.
    fn report(&mut self, text: String) {
        if self.reports.len() < 100 && !self.reports.contains(&text) {
            self.reports.push(text);
        }
    }

    /// Something didn't work. After a loss, nothing on the card counts any more.
    fn trouble(&mut self, trouble: Trouble) {
        let (Trouble::Lost(text) | Trouble::Refused(text)) = &trouble;
        self.report(text.clone());
        if matches!(trouble, Trouble::Lost(_))
            && let Some(card) = self.card.take()
        {
            self.measured = Some(card.name().into());
            self.generation += 1;
            self.programs.clear();
            self.tries = self.tries.saturating_sub(1);
        }
    }

    /// The kernel on the card, which prepares it if that hasn't been done.
    fn program(&mut self, kernel: &Kernel) -> Result<Program, Trouble> {
        let mut programs = self.programs.iter();
        if let Some((_, known, _)) = programs.find(|(key, ..)| *key == kernel.key) {
            return known.clone();
        }
        let before = clock();
        let made = self.card()?.program(&kernel.shader);
        if made.is_ok() {
            self.preparing = (clock() - before).min(PREPARING);
        }
        if !matches!(made, Err(Trouble::Lost(_))) {
            let pace = Pace::default();
            self.programs.push((kernel.key, made.clone(), pace));
        }
        made
    }

    /// How fast the card is with a kernel that it has.
    fn pace(&mut self, key: u64) -> Option<&mut Pace> {
        let found = self.programs.iter_mut().find(|(k, ..)| *k == key);
        found.map(|(.., pace)| pace)
    }

    /// Memory on the card.
    fn room(&mut self, items: usize, words: usize) -> Result<(u64, Buffer), Trouble> {
        let generation = self.generation;
        Ok((generation, self.card()?.buffer(words, items)?))
    }

    /// Where a list is on the card. Brings it there if it is only here.
    fn send(&mut self, node: &Rc<Node>) -> Result<Buffer, Trouble> {
        let (here, there) = {
            let state = node.state.borrow();
            (state.here.clone(), state.there)
        };
        if let Some((_, buffer)) = there.filter(|(card, _)| *card == self.generation) {
            return Ok(buffer);
        }
        let here = here.ok_or_else(|| Trouble::Refused("a list was nowhere".into()))?;
        let there = self.room(node.items, node.words)?;
        let card = self.card()?;
        if let Err(trouble) = card.write(there.1, &here) {
            card.free(there.1);
            return Err(trouble);
        }
        node.state.borrow_mut().there = Some(there);
        Ok(there.1)
    }

    /// Makes sure that a list is here or on the card, although the card may have been lost. `false` if that isn't done yet.
    fn settle(&mut self, node: &Rc<Node>, wait: bool) -> Result<bool, Error> {
        loop {
            let mut state = node.state.borrow_mut();
            if state.there.is_some_and(|(card, _)| card != self.generation) {
                state.there = None;
                state.reading = None;
            }
            if state.here.is_some() || state.there.is_some() {
                return Ok(true);
            }
            let job = state.making.take().or_else(|| {
                let recipe = state.recipe.as_ref()?;
                let job = self.job(&recipe.kernel, recipe.args(), node.items);
                Some(Box::new(job))
            });
            drop(state);
            // Whatever isn't here has a recipe.
            let Some(mut job) = job else { return Ok(false) };
            let made = job.step(self, wait)?;
            match made {
                Some(made) => {
                    let mut from = made.node().state.borrow_mut();
                    match from.here.clone() {
                        Some(words) => node.arrive(words),
                        None => node.state.borrow_mut().there = from.there.take(),
                    }
                }
                None => {
                    node.state.borrow_mut().making = Some(job);
                    if !wait {
                        return Ok(false);
                    }
                }
            }
        }
    }

    /// Makes sure that a list is here. `false` if that isn't done yet.
    fn bring(&mut self, node: &Rc<Node>, wait: bool) -> Result<bool, Error> {
        loop {
            if node.state.borrow().here.is_some() {
                return Ok(true);
            }
            if !self.settle(node, wait)? {
                return Ok(false);
            }
            let (reading, there) = {
                let state = node.state.borrow();
                (state.reading, state.there)
            };
            let Some((generation, buffer)) = there else {
                continue;
            };
            let answer = match reading {
                Some((_, ticket)) => self.card().and_then(|card| card.answer(ticket, wait)),
                None => {
                    let started = self.card().and_then(|card| card.read(buffer));
                    match started {
                        Ok(ticket) => {
                            node.state.borrow_mut().reading = Some((generation, ticket));
                            continue;
                        }
                        Err(trouble) => Err(trouble),
                    }
                }
            };
            match answer {
                Ok(Some(answer)) => {
                    node.state.borrow_mut().reading = None;
                    node.arrive(answer.words);
                }
                Ok(None) => {
                    if !wait {
                        return Ok(false);
                    }
                }
                Err(trouble) => {
                    // It has to be made again, and not there if there is no way back.
                    node.state.borrow_mut().reading = None;
                    self.trouble(match trouble {
                        Trouble::Refused(text) => Trouble::Lost(text),
                        lost => lost,
                    });
                }
            }
        }
    }
}

/// Nanoseconds since some moment.
#[cfg(not(target_arch = "wasm32"))]
fn clock() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    #[cfg(test)]
    if let Some(now) = tests::NOW.get() {
        return now;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as f64
}

#[cfg(target_arch = "wasm32")]
use web::clock;
