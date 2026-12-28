//! What graphics cards have in common.

use std::num::NonZeroU32;
use std::rc::Rc;

use crate::Shader;

/// Memory on a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Buffer(pub NonZeroU32);

/// A kernel that is ready to run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Program(pub NonZeroU32);

/// Something that was started. It has to be asked for until it is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ticket(pub NonZeroU32);

/// Why something didn't work.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Trouble {
    /// Everything on the card is gone, and nothing will work any more.
    Lost(String),
    /// The card can't do this, but it can do other things.
    Refused(String),
}

/// What became of something that was started.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    /// The least position of an item that stopped.
    pub stopped: Option<usize>,
    /// What was read. If an item stopped, the word that says why. This is what lists have here, so that nothing is copied twice.
    pub words: Rc<[u32]>,
    /// How long the card worked on it, in nanoseconds, if it knows.
    pub time: Option<f64>,
}

/// Items to compute.
// In browsers, the page knows the shader by its program.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) struct Run<'a> {
    pub program: Program,
    pub shader: &'a Shader,
    /// The first item, how many there are, two that don't matter, and what is the same for all, padded to groups of four.
    pub numbers: &'a [u32],
    pub lists: &'a [Buffer],
    pub out: Buffer,
}

#[cfg(not(target_arch = "wasm32"))]
impl Run<'_> {
    pub fn count(&self) -> usize {
        self.numbers[1] as usize
    }
}

/// A graphics card. Nothing here waits, except for [`Card::answer`] when it is told to.
pub(crate) trait Card {
    /// What it is called, with the version of the driver: costs are remembered for it.
    fn name(&self) -> &str;

    /// Whether it is only a program that does the work of a card on the processor. Then the processor is faster without it.
    fn is_software(&self) -> bool {
        is_software(self.name())
    }

    /// How long the shortest way there and back takes, in nanoseconds.
    fn latency(&self) -> f64;

    /// Pieces of work have to begin at a multiple of so many items.
    fn step(&self) -> usize;

    /// Prepares a kernel.
    fn program(&mut self, shader: &Shader) -> Result<Program, Trouble>;

    /// Makes room for so many items with so many words each. What is in there is undefined.
    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble>;

    /// Fills a buffer from the start.
    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble>;

    /// Frees a buffer. What was started with it still gets done.
    fn free(&mut self, buffer: Buffer);

    /// Starts to compute.
    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble>;

    /// Starts to bring a buffer here.
    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble>;

    /// Whether something is done. Waits for it if `wait` is set, where that is possible, but maybe not until it is done. A ticket is gone when it has
    /// been answered.
    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble>;

    /// Nobody will ask for this any more.
    fn forget(&mut self, ticket: Ticket);
}

/// Whether a card of this name does its work on the processor. `mosaic_gpu` knows the same names.
fn is_software(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "llvmpipe",
        "softpipe",
        "swrast",
        "swiftshader",
        "software",
        "gdi generic",
        "basic render",
        "lavapipe",
        "openswr",
    ]
    .iter()
    .any(|part| name.contains(part))
}

/// Things with numbers, which are used again.
pub(crate) struct Slots<T>(Vec<Option<T>>);

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

// Which cards there are depends on the system.
#[allow(dead_code)]
impl<T> Slots<T> {
    pub fn add(&mut self, value: T) -> NonZeroU32 {
        let free = self.0.iter().position(Option::is_none);
        let i = free.unwrap_or_else(|| {
            self.0.push(None);
            self.0.len() - 1
        });
        self.0[i] = Some(value);
        NonZeroU32::MIN.saturating_add(i as u32)
    }

    pub fn get(&mut self, name: NonZeroU32) -> Option<&mut T> {
        self.0.get_mut(name.get() as usize - 1)?.as_mut()
    }

    pub fn into_iter(self) -> impl Iterator<Item = T> {
        self.0.into_iter().flatten()
    }

    pub fn take(&mut self, name: NonZeroU32) -> Option<T> {
        self.0.get_mut(name.get() as usize - 1)?.take()
    }
}
