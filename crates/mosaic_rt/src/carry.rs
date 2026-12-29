//! What views carry to other places, and what takes it. The scene knows only the numbers of types. The program has the values, and here is
//! which view belongs to which item of which `for`.

use std::ffi::c_void;
use std::ptr;

use mosaic_abi::{EventId, NodeKind};
use mosaic_scene::{Carried, DropItem, Items, NodeId, Scene, Takes};

use crate::abi::{self, Bring, Item, Places, Take};
use crate::core::{mos_handles, mos_item_around, mos_node_after};
use crate::events::{drop_items, free_drop_items};
use crate::nodes::{Cx, More, Number};
use crate::runtime::{Runtime, with};

/// What a view carries, or the use of a component whose root it is.
#[derive(Clone, Copy)]
pub(crate) struct Carry {
    /// The number of the type, or 0 for nothing.
    what: i32,
    bring: Bring,
    /// The frame that has the value.
    cx: Cx,
}

/// A handler for `drop`.
#[derive(Clone, Copy)]
pub(crate) struct Taker {
    take: Take,
    cx: Cx,
}

/// A `for` in a view whose items can carry what a target asks for.
#[derive(Clone, Copy)]
pub(crate) struct Listed {
    /// Where the program counts its items, which no other list has.
    count: *const u32,
    /// The `for` is here in this frame.
    frame: Cx,
    pos: u32,
    places: &'static [Places],
    /// Its place in the source.
    at: u32,
}

/// What was let go last, so that the view that shows it afterwards can be found.
#[derive(Clone, Copy)]
pub(crate) struct LetGo {
    /// The hash of the key of the item that it was in.
    key: Option<u32>,
    /// That of the value.
    value: u32,
}

/// A view that may show now what was let go.
pub(crate) struct Candidate {
    item: NodeId,
    key: Option<u32>,
    view: Number,
}

/// A `for` with places for what is carried.
struct Found {
    list: NodeId,
    of: Listed,
    is_sure: bool,
    /// The item that was looked at last.
    last: Cx,
    /// Each item, and the view in it that carries its value.
    items: Vec<(NodeId, NodeId)>,
    problem: Option<&'static str>,
}

impl Taker {
    fn takes(&self) -> Takes {
        Takes {
            what: self.take.what,
            before: self.take.before,
            is_asked: self.take.is_asked,
        }
    }

    /// Runs the handler. False if its condition doesn't hold.
    fn run(&self, value: *const c_void, before: *const c_void) -> bool {
        // SAFETY: the program gave the function and `cx` together, and the values have the types with these numbers.
        unsafe {
            mos_handles();
            (self.take.call)(self.cx, value, before, false)
        }
    }

    /// Whether its condition holds.
    fn would_take(&self, value: *const c_void) -> bool {
        // SAFETY: as above.
        unsafe { (self.take.call)(self.cx, value, ptr::null(), true) }
    }
}

impl More {
    /// That of a use counts before that of the view itself.
    fn carried(&self) -> Option<Carry> {
        self.carries
            .iter()
            .rev()
            .find(|carry| carry.what != 0)
            .copied()
    }

    /// Whether what is inside of the view belongs to that one.
    fn is_target(&self, what: i32, before: i32) -> bool {
        self.takers
            .iter()
            .any(|taker| (taker.take.what, taker.take.before) == (what, before))
    }
}

// What the program says.

/// A view carries a value of the type with this number, or nothing if it is 0. Called again when that changes.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_carry(node: Number, what: i32, bring: Bring, cx: Cx) {
    with(|rt| {
        let Some(more) = rt.nodes.more(node) else {
            return;
        };
        let same = |carry: &&mut Carry| carry.cx == cx && ptr::fn_addr_eq(carry.bring, bring);
        match more.carries.iter_mut().find(same) {
            Some(carry) => carry.what = what,
            None => more.carries.push(Carry { what, bring, cx }),
        }
        let what = more.carried().map_or(0, |carry| carry.what);
        if let Some((scene, id)) = rt.at(node) {
            scene.set_carry(id, what);
        }
    });
}

/// Adds handlers for `drop` with their `cx`.
///
/// # Safety
/// The table lives as long as the program, and `cx` as long as the node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_takes(node: Number, takes: *const Take, count: u32, cx: Cx) {
    // SAFETY: the caller promises it.
    let takes = unsafe { abi::slice(takes, count as usize) };
    with(|rt| {
        let Some(more) = rt.nodes.more(node) else {
            return;
        };
        let takers = takes.iter().map(|take| Taker { take: *take, cx });
        more.takers.extend(takers);
        let all: Vec<Takes> = more.takers.iter().map(Taker::takes).collect();
        if let Some((scene, id)) = rt.at(node) {
            // What is carried comes without an event of the system.
            if all.iter().any(|takes| takes.what == Takes::FILES) {
                scene.listen(id, EventId::Drop);
            }
            scene.set_drops(id, all);
        }
    });
}

/// The views of a `for` are children of this node, and some of its items may carry what a target takes.
///
/// # Safety
/// The table lives as long as the program, and the others until [`mos_node_items_end`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_items(
    node: Number,
    count: *const u32,
    frame: Cx,
    pos: u32,
    places: *const Places,
    places_count: u32,
    at: u32,
) {
    // SAFETY: the caller promises it.
    let places = unsafe { abi::slice(places, places_count as usize) };
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.lists.push(Listed {
                count,
                frame,
                pos,
                places,
                at,
            });
            rt.lists.insert(count, node);
        }
    });
}

/// The `for` with this count is taken away.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_items_end(count: *const u32) {
    with(|rt| {
        // The node may be gone already.
        let node = rt.lists.remove(&count);
        let entry = node.and_then(|node| rt.nodes.get_mut(node));
        if let Some(more) = entry.and_then(|entry| entry.more.as_mut()) {
            more.lists.retain(|list| list.count != count);
        }
    });
}

// What the scene asks.

/// Runs the handler of a target for what was let go on it.
pub(crate) fn put_down(window: u16, target: Number, carried: &Carried) {
    let (taker, from, before) = with(|rt| {
        rt.last_drop = None;
        let number = |node| rt.nodes.number(window, node);
        let before = carried.before.and_then(number);
        (
            taker(rt, target, carried.handler),
            number(carried.from),
            before,
        )
    });
    let (Some(taker), Some(from)) = (taker, from) else {
        return;
    };
    let key = with(|rt| carried_by(rt, from)).and_then(|carry| key_of(&item_around(carry.cx)?));
    brought(from, &mut |value, hash| {
        with(|rt| rt.last_drop = Some(LetGo { key, value: hash }));
        let mut has_run = false;
        if let Some(before) = before {
            brought(before, &mut |before, _| {
                has_run = true;
                taker.run(value, before)
            });
        }
        has_run || taker.run(value, ptr::null())
    });
}

/// Runs the first handler of a view that takes files and text from other programs.
pub(crate) fn take_from_outside(target: Number, items: &[DropItem]) {
    let takers = with(|rt| more_of(rt, target).map(|more| more.takers.clone()));
    let mut takers = takers.unwrap_or_default();
    takers.retain(|taker| taker.take.what == Takes::FILES);
    if takers.is_empty() {
        return;
    }
    let list = drop_items(items);
    let value = ptr::from_ref(&list).cast();
    takers.iter().any(|taker| taker.run(value, ptr::null()));
    // SAFETY: made above, and nobody else has it.
    unsafe { free_drop_items(list) };
}

/// Whether the condition of a handler holds for what a view carries, or for files if there is none. It changes nothing.
pub(crate) fn would_take(target: Number, handler: usize, from: Option<Number>) -> bool {
    let Some(taker) = with(|rt| taker(rt, target, handler)) else {
        return false;
    };
    if let Some(from) = from {
        return brought(from, &mut |value, _| taker.would_take(value));
    }
    // They are known only when they are let go, and the condition doesn't ask for them.
    let list = drop_items(&[]);
    let does = taker.would_take(ptr::from_ref(&list).cast());
    // SAFETY: made above, and nobody else has it.
    unsafe { free_drop_items(list) };
    does
}

/// The items between which a handler of a target puts what is let go.
pub(crate) fn places_in(
    window: u16,
    scene: &Scene,
    target: NodeId,
    handler: usize,
) -> Option<Items> {
    let (mut found, app) = with(|rt| {
        let number = rt.nodes.number(window, target)?;
        let taker = taker(rt, number, handler)?;
        let mut search = Search {
            rt,
            window,
            scene,
            what: taker.take.what,
            before: taker.take.before,
            lists: Vec::new(),
        };
        search.children(target);
        Some((search.lists, rt.app))
    })?;
    let has_items = |list: &Found| {
        // SAFETY: a list that was taken away isn't found any more.
        unsafe { *list.of.count > 0 }
    };
    found.retain(|list| list.is_sure || !has_items(list));
    if found.iter().any(|list| list.is_sure) {
        found.retain(|list| list.is_sure);
    } else if found.len() > 1 {
        found.clear();
    }
    let is_alone = found.len() < 2;
    let Some(list) = found.into_iter().next() else {
        // Its list isn't shown now: something else is there while it is empty.
        return Some(Items {
            list: target,
            items: Vec::new(),
            next: None,
        });
    };
    let can_make_room = matches!(
        scene.kind(list.list),
        Some(NodeKind::Column | NodeKind::Row | NodeKind::Flow | NodeKind::Grid)
    );
    let problem = if !is_alone {
        Some("two lists in this view carry the same type, and only one can have the places")
    } else if !can_make_room {
        Some("the places are between views: put this `for` into a `Column` or `Row`")
    } else {
        list.problem
    };
    if let Some(problem) = problem {
        if with(|rt| rt.warned.insert((list.of.at, problem))) {
            crate::stop::warn_at("view.places", problem, app, list.of.at);
        }
        return None;
    }
    // SAFETY: the frame is there as long as the list.
    let next = unsafe { mos_node_after(list.of.frame, list.of.pos) };
    Some(Items {
        list: list.list,
        items: list.items,
        next: with(|rt| rt.nodes.get(next)?.node),
    })
}

/// The items of a target that carry what one of its handlers takes.
pub(crate) fn candidates(
    window: u16,
    scene: &Scene,
    target: NodeId,
    handler: usize,
) -> Vec<Candidate> {
    with(|rt| {
        let number = rt.nodes.number(window, target);
        let Some(taker) = number.and_then(|number| taker(rt, number, handler)) else {
            return Vec::new();
        };
        let what = taker.take.what;
        let mut search = Search {
            rt,
            window,
            scene,
            what,
            before: what,
            lists: Vec::new(),
        };
        search.children(target);
        search.candidates()
    })
}

/// The one of these that shows now what was let go last.
pub(crate) fn shows_let_go(candidates: Vec<Candidate>) -> Option<NodeId> {
    // It stays known: a lazy list may make the view only for the next layout, and then the scene asks again.
    let LetGo { key, value } = with(|rt| rt.last_drop)?;
    let is_it = |of: &Candidate| match (key, of.key) {
        (Some(old), Some(new)) => old == new,
        _ => brought(of.view, &mut |_, hash| hash == value),
    };
    candidates.into_iter().find(is_it).map(|of| of.item)
}

fn more_of(rt: &Runtime, node: Number) -> Option<&More> {
    rt.nodes.get(node)?.more.as_deref()
}

fn carried_by(rt: &Runtime, node: Number) -> Option<Carry> {
    more_of(rt, node)?.carried()
}

fn taker(rt: &Runtime, target: Number, handler: usize) -> Option<Taker> {
    more_of(rt, target)?.takers.get(handler).copied()
}

/// The innermost item of a `for` that a frame is in.
fn item_around(frame: Cx) -> Option<Item> {
    let mut item = Item::NONE;
    // SAFETY: a frame that a node has is there as long as the node.
    unsafe { mos_item_around(frame, &raw mut item) }.then_some(item)
}

/// The hash of the key of an item, if it has one.
fn key_of(item: &Item) -> Option<u32> {
    (item.hash != 0).then_some(item.hash)
}

/// Calls `f` with the value that a view carries now and its hash, and gives what that gives. False if it carries nothing.
fn brought(view: Number, f: &mut dyn FnMut(*const c_void, u32) -> bool) -> bool {
    type To<'a> = &'a mut dyn FnMut(*const c_void, u32) -> bool;
    unsafe extern "C" fn to(with: *mut c_void, value: *const c_void, hash: u32) -> bool {
        // SAFETY: it is what `brought` gives along, which waits.
        let f = unsafe { &mut *with.cast::<To<'_>>() };
        f(value, hash)
    }
    let Some(carry) = with(|rt| carried_by(rt, view)) else {
        return false;
    };
    let mut f: To<'_> = f;
    // SAFETY: the program gave the function and `cx` together, and `f` lives until it returns.
    unsafe { (carry.bring)(carry.cx, to, (&raw mut f).cast()) }
}

/// Looks for the items in a target.
struct Search<'a> {
    rt: &'a Runtime,
    window: u16,
    scene: &'a Scene,
    /// The number of the type that is carried, and of that of the items.
    what: i32,
    before: i32,
    lists: Vec<Found>,
}

impl Search<'_> {
    fn children(&mut self, view: NodeId) {
        let number = self.rt.nodes.number(self.window, view);
        let more = number.and_then(|number| more_of(self.rt, number));
        for of in more.iter().flat_map(|more| &more.lists) {
            let is_it = |places: &&Places| (places.what, places.before) == (self.what, self.before);
            if let Some(places) = of.places.iter().find(is_it) {
                self.lists.push(Found {
                    list: view,
                    of: *of,
                    is_sure: places.is_sure,
                    last: ptr::null_mut(),
                    items: Vec::new(),
                    problem: None,
                });
            }
        }
        for child in self.scene.children(view) {
            self.view(child);
        }
    }

    fn view(&mut self, view: NodeId) {
        // What only leaves has no number any more.
        let Some(number) = self.rt.nodes.number(self.window, view) else {
            return;
        };
        if let Some(more) = more_of(self.rt, number) {
            let carry = more.carried().filter(|carry| carry.what == self.before);
            if let Some(item) = carry.and_then(|carry| item_around(carry.cx)) {
                self.carrier(view, &item);
            }
            if more.is_target(self.what, self.before) {
                return;
            }
        }
        self.children(view);
    }

    /// A view carries the value of an item. The outermost one does, which comes first.
    fn carrier(&mut self, view: NodeId, item: &Item) {
        let is_it = |list: &&mut Found| list.of.frame == item.list && list.of.pos == item.pos;
        let Some(list) = self.lists.iter_mut().find(is_it) else {
            return;
        };
        if list.last == item.frame {
            return;
        }
        list.last = item.frame;
        list.is_sure = true;
        let node = self.rt.nodes.get(item.node).and_then(|entry| entry.node);
        match node.filter(|_| item.nodes == 1) {
            Some(node) => list.items.push((node, view)),
            None => {
                list.problem =
                    Some("the places are between views, and this `for` makes several for an item");
            }
        }
    }

    fn candidates(self) -> Vec<Candidate> {
        let items = self.lists.iter().flat_map(|list| &list.items);
        items
            .filter_map(|&(item, view)| {
                let view = self.rt.nodes.number(self.window, view)?;
                let around = item_around(carried_by(self.rt, view)?.cx)?;
                Some(Candidate {
                    item,
                    key: key_of(&around),
                    view,
                })
            })
            .collect()
    }
}
