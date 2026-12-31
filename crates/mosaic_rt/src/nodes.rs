//! The nodes of the program: numbers that are used again, what they mean in a scene, and what the program wants to hear about them.

use std::ffi::c_void;

use mosaic_abi::{EventId, Part};
use mosaic_scene::{NodeId, PointerKind, Transition};

use crate::abi::{ArrangeFn, DrawFn, Handler, ItemsFn};
use crate::carry::{Carry, Listed, Taker};
use crate::styles::Use;

/// The number of a node in the program. 0 is none.
pub(crate) type Number = u32;

/// Something of the program that is given back to its functions.
pub(crate) type Cx = *mut c_void;

/// Handlers with the same `cx`: those of a view, of the use of a component, or of a gesture.
#[derive(Clone, Copy)]
pub(crate) struct Listener {
    pub handlers: &'static [Handler],
    pub cx: Cx,
}

impl Listener {
    /// The functions for an event.
    pub fn of(&self, event: EventId) -> impl Iterator<Item = &'static Handler> + use<> {
        self.handlers
            .iter()
            .filter(move |handler| handler.event == event as u32)
    }
}

/// A press of a pointer on a node with more than one listener, or one that its only listener has claimed.
pub(crate) struct Press {
    pub pointer: (PointerKind, i32),
    /// Which listener has claimed it, by its `cx`.
    pub claimed: Option<Cx>,
    /// The others have heard that it is over for them.
    pub told: bool,
    pub is_over: bool,
    /// How many listeners have heard that it began.
    pub reached: usize,
}

/// A value that changes with the theme, in a slot.
pub(crate) enum Themed {
    Use(Use),
    /// A transition that has the usual motion of a view that leaves or comes for these parts, in the order of [`Part::ALL`].
    Transition(Transition, [bool; Part::ALL.len()], bool),
}

/// A component that wants to know whether the pointer, a press or the focus is in its root view.
pub(crate) struct Asker {
    pub cx: Cx,
    /// The bit `1 << Interaction` of each that it asks for.
    pub wants: u32,
    /// Those that hold, as far as it knows.
    pub holds: u32,
}

/// What only some nodes have.
#[derive(Default)]
pub(crate) struct More {
    pub listeners: Vec<Listener>,
    pub presses: Vec<Press>,
    /// The styles after the first one.
    pub layers: Vec<u32>,
    /// How many of the listeners are gestures, which hear everything before the others.
    pub gestures: usize,
    /// Who asks for the size: components whose root it is, and what paints or arranges in it.
    pub watchers: Vec<Cx>,
    /// Components whose root it is and that ask for `self.hovered` and its like.
    pub askers: Vec<Asker>,
    /// Instances that find the node with `focus.to`.
    pub named: Vec<Cx>,
    pub items: Option<(ItemsFn, Cx)>,
    /// What it carries, and what the uses of components carry whose root it is.
    pub carries: Vec<Carry>,
    /// Its handlers for `drop`.
    pub takers: Vec<Taker>,
    /// Lists in it whose items may be carried.
    pub lists: Vec<Listed>,
    pub draw: Option<(DrawFn, Cx)>,
    pub arrange: Option<(ArrangeFn, Cx)>,
    /// The theme from here on, as a place in `mos_app.themes`.
    pub theme: Option<u16>,
    /// Those that uses of components give their root, which is this node: the layer of the use and the theme, the innermost first.
    pub themes_around: Vec<(u32, u16)>,
    pub themed: Vec<(u32, Themed)>,
    /// The pictures of each slot that has any, and of [`DRAWING`]. The node is an owner of them.
    pub pictures: Vec<(u32, Vec<u32>)>,
}

/// Stands for what `draw` has painted, where others are slots.
pub(crate) const DRAWING: u32 = u32::MAX;

pub(crate) struct Entry {
    /// Nothing while the number is free.
    pub node: Option<NodeId>,
    /// The first style.
    pub style: u32,
    pub window: u16,
    pub more: Option<Box<More>>,
}

/// All nodes of all windows.
#[derive(Default)]
pub(crate) struct Nodes {
    /// By number; the first one isn't used.
    all: Vec<Entry>,
    free: Vec<Number>,
    /// For each window, the numbers by the place of a node in its scene.
    places: Vec<Vec<Number>>,
}

fn place(node: NodeId) -> usize {
    // The lower half of the number is the place.
    node.to_u64() as u32 as usize
}

impl Nodes {
    pub fn add(&mut self, window: u16, node: NodeId, style: u32) -> Number {
        let entry = Entry {
            node: Some(node),
            style,
            window,
            more: None,
        };
        let number = match self.free.pop() {
            Some(number) => {
                self.all[number as usize] = entry;
                number
            }
            None => {
                if self.all.is_empty() {
                    let none = Entry {
                        node: None,
                        style: 0,
                        window: 0,
                        more: None,
                    };
                    self.all.push(none);
                }
                self.all.push(entry);
                self.all.len() as u32 - 1
            }
        };
        let window = usize::from(window);
        if self.places.len() <= window {
            self.places.resize_with(window + 1, Vec::new);
        }
        let places = &mut self.places[window];
        if places.len() <= place(node) {
            places.resize(place(node) + 1, 0);
        }
        places[place(node)] = number;
        number
    }

    /// Nothing for 0 and for numbers that are free.
    pub fn get(&self, number: Number) -> Option<&Entry> {
        self.all.get(number as usize).filter(|e| e.node.is_some())
    }

    pub fn get_mut(&mut self, number: Number) -> Option<&mut Entry> {
        let entry = self.all.get_mut(number as usize)?;
        entry.node.is_some().then_some(entry)
    }

    /// What only some nodes have, which this one has from now on.
    pub fn more(&mut self, number: Number) -> Option<&mut More> {
        Some(self.get_mut(number)?.more.get_or_insert_default())
    }

    /// The number of a node of a scene, if the program still has it.
    pub fn number(&self, window: u16, node: NodeId) -> Option<Number> {
        let number = *self.places.get(usize::from(window))?.get(place(node))?;
        (self.get(number)?.node == Some(node)).then_some(number)
    }

    /// The program doesn't have it any more. Gives what its pictures were.
    #[must_use]
    pub fn remove(&mut self, number: Number) -> Vec<(u32, Vec<u32>)> {
        let Some(entry) = self.get_mut(number) else {
            return Vec::new();
        };
        let node = entry.node.take();
        let more = entry.more.take();
        let window = usize::from(entry.window);
        self.free.push(number);
        if let Some(node) = node
            && self.places[window][place(node)] == number
        {
            self.places[window][place(node)] = 0;
        }
        more.map_or_else(Vec::new, |more| more.pictures)
    }

    /// Forgets all nodes of a window, and gives what their pictures were.
    #[cfg(feature = "embed")]
    #[must_use]
    pub fn clear(&mut self, window: u16) -> Vec<(u32, Vec<u32>)> {
        let mut pictures = Vec::new();
        let Some(places) = self.places.get_mut(usize::from(window)) else {
            return pictures;
        };
        for number in std::mem::take(places)
            .into_iter()
            .filter(|number| *number != 0)
        {
            let entry = &mut self.all[number as usize];
            entry.node = None;
            if let Some(more) = entry.more.take() {
                pictures.extend(more.pictures);
            }
            self.free.push(number);
        }
        pictures
    }

    /// All nodes that are there, with their numbers.
    pub fn iter(&self) -> impl Iterator<Item = (Number, &Entry)> {
        let all = self.all.iter().enumerate();
        all.filter(|(_, entry)| entry.node.is_some())
            .map(|(number, entry)| (number as Number, entry))
    }
}
