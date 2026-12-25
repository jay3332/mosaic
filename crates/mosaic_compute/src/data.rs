//! Lists that are here, on the graphics card, or on both.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::card::{Buffer, Ticket};
use crate::job::Job;
use crate::{Arg, Kernel};

/// A list of values, each of which has the same number of words with 32 bits. Clones are the same list, which never changes.
///
/// The result of a kernel stays on the card until somebody [reads](crate::Compute::read) it, so another kernel can go on with it there.
///
/// If the card is lost, so is what is only there. That is no problem: a list knows how it was made, and is made again when it is needed. For this
/// it keeps the lists that it was made of, as long as it isn't here itself.
pub struct Data(Rc<Node>);

pub(crate) struct Node {
    /// Words of an item.
    pub words: usize,
    pub items: usize,
    /// How many [`Data`] there are for it. When there is none, others may only need to know how it was made.
    users: Cell<usize>,
    pub state: RefCell<State>,
    trash: Trash,
}

/// Where a list is.
#[derive(Default)]
pub(crate) struct State {
    pub here: Option<Rc<[u32]>>,
    /// On which card, and where there.
    pub there: Option<(u64, Buffer)>,
    /// How it is made, as long as it isn't here.
    pub recipe: Option<Rc<Recipe>>,
    /// How many kernels have to run again at most, one after the other, to make it.
    pub depth: u32,
    /// It is on its way here, from which card.
    pub reading: Option<(u64, Ticket)>,
    /// It is being made again.
    pub making: Option<Box<Job>>,
}

/// How a list was made.
pub(crate) struct Recipe {
    pub kernel: Rc<Kernel>,
    pub args: Vec<Ingredient>,
}

pub(crate) enum Ingredient {
    Each(Rc<Node>),
    Same(Rc<[u32]>),
    Whole(Rc<Node>),
}

/// What isn't needed on which card any more.
pub(crate) type Trash = Rc<RefCell<Vec<(u64, Waste)>>>;

pub(crate) enum Waste {
    Memory(Buffer),
    Answer(Ticket),
}

impl Recipe {
    pub fn new(kernel: &Rc<Kernel>, args: &[Arg]) -> Self {
        let args = args.iter().map(|arg| match arg {
            Arg::Each(data) => Ingredient::Each(data.0.clone()),
            Arg::Same(words) => Ingredient::Same(words.clone()),
            Arg::Whole(data) => Ingredient::Whole(data.0.clone()),
        });
        Self {
            kernel: kernel.clone(),
            args: args.collect(),
        }
    }

    pub fn args(&self) -> Vec<Arg> {
        let args = self.args.iter().map(|arg| match arg {
            Ingredient::Each(node) => Arg::Each(Data::of(node.clone())),
            Ingredient::Same(words) => Arg::Same(words.clone()),
            Ingredient::Whole(node) => Arg::Whole(Data::of(node.clone())),
        });
        args.collect()
    }

    /// How many kernels have to run one after the other to make this, if everything is lost.
    pub fn depth(&self) -> u32 {
        let depths = self.args.iter().map(|arg| match arg {
            Ingredient::Each(node) | Ingredient::Whole(node) => node.state.borrow().depth,
            Ingredient::Same(_) => 0,
        });
        1 + depths.max().unwrap_or(0)
    }
}

impl Data {
    pub(crate) fn new(words: usize, items: usize, state: State, trash: &Trash) -> Self {
        Self::of(Rc::new(Node {
            words,
            items,
            users: Cell::new(0),
            state: RefCell::new(state),
            trash: trash.clone(),
        }))
    }

    pub(crate) fn of(node: Rc<Node>) -> Self {
        node.users.set(node.users.get() + 1);
        Self(node)
    }

    pub(crate) fn node(&self) -> &Rc<Node> {
        &self.0
    }

    /// How many items it has.
    pub fn len(&self) -> usize {
        self.0.items
    }

    /// Whether it has no items.
    pub fn is_empty(&self) -> bool {
        self.0.items == 0
    }

    /// How many words an item has.
    pub fn words(&self) -> usize {
        self.0.words
    }

    /// Its words, if they are here already.
    pub fn here(&self) -> Option<Rc<[u32]>> {
        self.0.state.borrow().here.clone()
    }

    /// Whether it is on a graphics card, which may have been lost since.
    pub fn is_on_card(&self) -> bool {
        self.0.state.borrow().there.is_some()
    }
}

impl Clone for Data {
    fn clone(&self) -> Self {
        Self::of(self.0.clone())
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        self.0.users.set(self.0.users.get() - 1);
        if self.0.users.get() == 0 {
            // It is here, or can be made again if something that was made of it has to be.
            self.0.leave_card();
        }
    }
}

impl std::fmt::Debug for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Data")
            .field("items", &self.0.items)
            .field("words", &self.0.words)
            .field("is_on_card", &self.is_on_card())
            .finish()
    }
}

impl Node {
    /// Whether it belongs to the `Compute` with this trash.
    pub fn is_of(&self, trash: &Trash) -> bool {
        Rc::ptr_eq(&self.trash, trash)
    }

    /// Has the memory on the card freed.
    pub fn leave_card(&self) {
        let mut state = self.state.borrow_mut();
        let mut trash = self.trash.borrow_mut();
        if let Some((card, buffer)) = state.there.take() {
            trash.push((card, Waste::Memory(buffer)));
        }
        if let Some((card, ticket)) = state.reading.take() {
            trash.push((card, Waste::Answer(ticket)));
        }
    }

    /// It has arrived.
    pub fn arrive(&self, words: Rc<[u32]>) {
        let mut state = self.state.borrow_mut();
        state.here = Some(words);
        state.depth = 0;
        let recipe = state.recipe.take();
        // This can be the end of other lists.
        drop(state);
        drop(recipe);
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.leave_card();
    }
}
