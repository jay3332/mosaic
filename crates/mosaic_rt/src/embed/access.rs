//! The accessibility tree of an instance, as `mosaic/view.h` has it.

use std::ffi::{CString, c_char, c_int};
use std::ptr;

use mosaic_abi::{Live, Tristate};
use mosaic_scene::{AccessActions, AccessNode, AssistAction, NodeId, Scene, Str};

use super::c_string;

/// `mosaic_item`.
#[repr(C)]
pub(super) struct Item {
    id: u64,
    parent: u64,
    role: *const c_char,
    label: *const c_char,
    value: *const c_char,
    hint: *const c_char,
    placeholder: *const c_char,
    tag: *const c_char,
    kind: *const c_char,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    now: f32,
    min: f32,
    max: f32,
    labelled_by: u64,
    described_by: u64,
    controls: u64,
    active: u64,
    from: i32,
    to: i32,
    level: i32,
    position: i32,
    count: i32,
    checked: i32,
    expanded: i32,
    live: i32,
    actions: i32,
    has_range: bool,
    several: bool,
    selected: bool,
    disabled: bool,
    modal: bool,
    multiline: bool,
    secure: bool,
    read_only: bool,
}

/// `mosaic_tree`.
#[repr(C)]
pub(super) struct Told {
    items: *const Item,
    count: usize,
    focus: u64,
    said: *const c_char,
    aside: *const c_char,
}

/// The items, and the texts that they lead to.
#[derive(Default)]
pub(super) struct Tree {
    items: Vec<Item>,
    /// A text stays where it is when this gets longer.
    texts: Vec<CString>,
    focus: u64,
    said: Option<CString>,
    aside: Option<CString>,
}

impl Tree {
    /// The tree, if it is another one than the last time.
    pub fn update(scene: &mut Scene) -> Option<Self> {
        let update = scene.access_update()?;
        let from = scene.access_told()?;
        let mut tree = Self {
            items: Vec::with_capacity(from.items.len()),
            texts: Vec::new(),
            focus: from.focus.to_u64(),
            said: update.said.map(|said| c_string(&said)),
            aside: update.aside.map(|aside| c_string(&aside)),
        };
        for item in &from.items {
            tree.add(item);
        }
        Some(tree)
    }

    /// Nothing is read out twice.
    pub fn was_told(&mut self) {
        self.said = None;
        self.aside = None;
    }

    pub fn told(&self) -> Told {
        let text = |text: &Option<CString>| text.as_ref().map_or(ptr::null(), |text| text.as_ptr());
        Told {
            items: self.items.as_ptr(),
            count: self.items.len(),
            focus: self.focus,
            said: text(&self.said),
            aside: text(&self.aside),
        }
    }

    fn text(&mut self, text: &str) -> *const c_char {
        if text.is_empty() {
            return c"".as_ptr();
        }
        let text = c_string(text);
        let at = text.as_ptr();
        self.texts.push(text);
        at
    }

    fn add(&mut self, from: &AccessNode) {
        let id = |node: Option<NodeId>| node.map_or(0, NodeId::to_u64);
        let number = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        let range = from.range.unwrap_or_default();
        let field = from.field.as_ref();
        let selection = from.text.as_ref().and_then(|text| text.selection);
        let selection = selection.map_or((-1, -1), |(from, to)| (number(from), number(to)));
        let item = Item {
            id: from.node.to_u64(),
            parent: id(from.parent),
            role: self.text(from.role.name()),
            label: self.text(&from.label),
            value: self.text(&from.value),
            hint: self.text(&from.hint),
            placeholder: self.text(&from.placeholder),
            tag: self.text(&from.id),
            kind: self.text(field.map_or("", |field| field.kind.name())),
            x: from.bounds.origin.x,
            y: from.bounds.origin.y,
            width: from.bounds.size.width,
            height: from.bounds.size.height,
            now: range.now,
            min: range.min,
            max: range.max,
            labelled_by: id(from.labelled_by),
            described_by: id(from.described_by),
            controls: id(from.controls),
            active: id(from.active),
            from: selection.0,
            to: selection.1,
            level: from.level,
            position: from.position.map_or(0, |(at, _)| number(at)),
            count: from
                .count
                .or(from.position.map(|(_, count)| count))
                .map_or(0, number),
            checked: state(from.checked),
            expanded: state(from.expanded),
            live: match from.live {
                Live::Off => 0,
                Live::Polite => 1,
                Live::Assertive => 2,
            },
            actions: actions(from.actions),
            has_range: from.range.is_some(),
            several: from.several,
            selected: from.selected,
            disabled: from.disabled,
            modal: from.modal,
            multiline: field.is_some_and(|field| field.multiline),
            secure: field.is_some_and(|field| field.secure),
            read_only: field.is_some_and(|field| field.read_only),
        };
        self.items.push(item);
    }
}

fn state(state: Tristate) -> i32 {
    match state {
        Tristate::Unset => -1,
        Tristate::Off => 0,
        Tristate::On => 1,
        Tristate::Mixed => 2,
    }
}

/// In the order of the bits in `mosaic/view.h`.
const ACTIONS: [AccessActions; 7] = [
    AccessActions::PRESS,
    AccessActions::FOCUS,
    AccessActions::INCREMENT,
    AccessActions::DECREMENT,
    AccessActions::SET_TEXT,
    AccessActions::SCROLL_INTO_VIEW,
    AccessActions::MOVE,
];

fn actions(all: AccessActions) -> i32 {
    let bits = ACTIONS.iter().enumerate();
    bits.map(|(bit, &action)| i32::from(all.has(action)) << bit)
        .sum()
}

/// What a bit asks for. Nothing if it is none, or if it needs a text and there is none.
pub(super) fn action(bit: c_int, text: Option<&str>) -> Option<AssistAction> {
    Some(match bit {
        1 => AssistAction::Press,
        2 => AssistAction::Focus,
        4 => AssistAction::Increment,
        8 => AssistAction::Decrement,
        16 => AssistAction::SetText(Str::new(text?)),
        32 => AssistAction::ScrollIntoView,
        64 => AssistAction::Move,
        _ => return None,
    })
}
