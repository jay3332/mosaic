//! Events on their way from a scene to the handlers of a node.

use std::ffi::c_void;
use std::ptr;

use mosaic_abi::{EventId, ScrollAlign, ScrollGoal};
use mosaic_scene::{
    Drag, DropItem, EventData, Modifiers, Point, Pointer, PointerKind, Size, SpaceHit, Str,
};

use crate::abi::{self, List, TextRef};
use crate::core::{
    free_bytes, give, give_bytes, give_list, give_new, left, mos_free, mos_handles, take,
};
use crate::nodes::{Cx, Listener, Number, Press};
use crate::runtime::with;

fn point(p: Point) -> abi::Point {
    abi::Point {
        x: p.x.into(),
        y: p.y.into(),
    }
}

pub(crate) fn size(s: Size) -> abi::Size {
    abi::Size {
        width: s.width.into(),
        height: s.height.into(),
    }
}

fn modifiers(m: Modifiers) -> abi::Modifiers {
    abi::Modifiers {
        shift: m.shift,
        control: m.control,
        alt: m.alt,
        meta: m.meta,
    }
}

fn pointer(p: &Pointer) -> abi::Pointer {
    abi::Pointer {
        position: point(p.position),
        window_position: point(p.window_position),
        view_size: size(p.view_size),
        kind: p.kind as u8,
        button: p.button as u8,
        pressure: p.pressure.into(),
        modifiers: modifiers(p.modifiers),
        id: p.id,
        clicks: p.clicks,
    }
}

fn drag(d: &Drag) -> abi::Drag {
    abi::Drag {
        phase: d.phase as u8,
        start: point(d.start),
        position: point(d.position),
        offset: point(d.offset),
        delta: point(d.delta),
        velocity: point(d.velocity),
        size: size(d.size),
        claimed: d.claimed,
    }
}

fn place(at: [f32; 3]) -> abi::Place {
    let [x, y, z] = at.map(f64::from);
    abi::Place { x, y, z }
}

fn no_hit() -> SpaceHit {
    SpaceHit {
        at: [0.0; 3],
        normal: [0.0; 3],
        scene_at: [0.0; 3],
        pointer: Pointer::default(),
    }
}

fn hit(hit: &SpaceHit) -> abi::Hit {
    abi::Hit {
        at: place(hit.at),
        scene_at: place(hit.scene_at),
        normal: place(hit.normal),
        pointer: pointer(&hit.pointer),
    }
}

/// A `File` for the program.
pub(crate) fn give_file(
    path: &str,
    name: &str,
    size: u64,
    changed: Option<f64>,
    is_folder: bool,
) -> abi::File {
    abi::File {
        path: give_new(path),
        name: give_new(name),
        size: size.try_into().unwrap_or(i64::MAX),
        changed: abi::OptF64 {
            value: changed.unwrap_or_default(),
            has: changed.is_some(),
        },
        is_folder,
    }
}

/// Things that were dropped or pasted, as a list for the program.
pub(crate) fn drop_items(items: &[DropItem]) -> *mut List<abi::DropItem> {
    give_list(items.iter().map(|item| match item {
        DropItem::Text(text) => abi::DropItem {
            tag: 0,
            value: abi::DropValue {
                text: give(text.clone()),
            },
        },
        DropItem::File(file) => abi::DropItem {
            tag: 1,
            value: abi::DropValue {
                file: give_file(
                    &file.path,
                    &file.name,
                    file.size,
                    file.changed,
                    file.is_folder,
                ),
            },
        },
        DropItem::Picture(data) => abi::DropItem {
            tag: 2,
            value: abi::DropValue {
                picture: give_bytes(data),
            },
        },
    }))
}

/// Frees a list of these if the program hasn't kept it.
///
/// # Safety
/// The caller owns the list.
pub(crate) unsafe fn free_drop_items(list: *mut List<abi::DropItem>) {
    // SAFETY: made by `drop_items`; sizes are those that the core uses for lists.
    unsafe {
        if !left(list) {
            return;
        }
        for item in List::items(list) {
            match item.tag {
                0 => drop(take(item.value.text)),
                2 => free_bytes(item.value.picture),
                _ => {
                    drop(take(item.value.file.path));
                    drop(take(item.value.file.name));
                }
            }
        }
        let size = size_of::<List<u8>>() + (*list).room as usize * size_of::<abi::DropItem>();
        mos_free(list.cast(), size);
    }
}

/// Calls `f` with what the handlers get.
fn with_data<R>(data: &EventData, f: impl FnOnce(*const c_void) -> R) -> R {
    fn at<T>(value: &T) -> *const c_void {
        ptr::from_ref(value).cast()
    }
    match data {
        // `carry` knows which handler that is for.
        EventData::None | EventData::Carried(_) => f(ptr::null()),
        EventData::Pointer(p) => f(at(&pointer(p))),
        EventData::Hit(at_thing) => f(at(&hit(at_thing))),
        EventData::SpaceDrag(d) => f(at(&abi::SpaceDrag {
            pointer: drag(&d.pointer),
            over: abi::Over {
                has: d.over.is_some(),
                // Nobody reads it without `has`.
                value: hit(&d.over.unwrap_or_else(no_hit)),
            },
            began: place(d.began),
            taken: place(d.taken),
            eye: place(d.eye),
            way: place(d.way),
        })),
        EventData::Seen(seen) => f(at(&abi::Seen {
            size: size(seen.size),
            middle: place(seen.around.middle),
            radius: seen.around.radius.into(),
            height: seen.around.height.into(),
            in_scroll: seen.in_scroll,
        })),
        EventData::Hover(inside) => f(at(inside)),
        EventData::Drag(d) => f(at(&drag(d))),
        EventData::Wheel {
            delta,
            modifiers: keys,
            position,
        } => f(at(&abi::Wheel {
            delta: point(*delta),
            modifiers: modifiers(*keys),
            position: point(*position),
        })),
        EventData::Key(k) => {
            let (text, base) = (give(k.text.clone()), give(k.base.clone()));
            let result = f(at(&abi::Key {
                named: k.named as u8,
                text,
                modifiers: modifiers(k.modifiers),
                repeated: k.repeated,
                command: k.command,
                base,
            }));
            // SAFETY: these are the owners that were made above.
            drop(unsafe { (take(text), take(base)) });
            result
        }
        EventData::Size(s) => f(at(&size(*s))),
        EventData::Scroll {
            offset,
            viewport,
            content,
        } => {
            let name = give(Str::default());
            let result = f(at(&abi::ScrollPosition {
                offset: point(*offset),
                viewport: size(*viewport),
                content: size(*content),
                goal: ScrollGoal::Nowhere as u8,
                name,
                align: ScrollAlign::Nearest as u8,
            }));
            // SAFETY: this is the owner that was made above.
            drop(unsafe { take(name) });
            result
        }
        EventData::Pull { distance, let_go } => f(at(&abi::Pull {
            distance: f64::from(*distance),
            let_go: *let_go,
        })),
        EventData::Drop(items) => {
            let list = drop_items(items);
            let result = f(at(&list));
            // SAFETY: this is the owner that was made above.
            unsafe { free_drop_items(list) };
            result
        }
        EventData::Text(text) | EventData::Edited { text, .. } => {
            let text: TextRef = give(text.clone());
            let result = f(at(&text));
            // SAFETY: as above.
            drop(unsafe { take(text) });
            result
        }
        EventData::Range(range) => {
            let place = |at: u32| i32::try_from(at).unwrap_or(i32::MAX);
            f(at(&abi::TextRange {
                start: place(range.start),
                end: place(range.end),
                caret_first: range.caret_first,
            }))
        }
    }
}

/// Runs what a node has for an event: listeners in the order in which they were added. Doesn't end the turn. True if a handler has used the key or the wheel.
///
/// A press that one of them has claimed is only for that one. The scene tells the node once that such a press is over, which is for all others
/// that have heard of it.
pub(crate) fn offer(node: Number, event: EventId, data: &EventData) -> bool {
    let (listeners, is_claimed) = with(|rt| {
        let more = rt.nodes.get(node).and_then(|entry| entry.more.as_ref());
        more.map_or_else(Default::default, |more| {
            (more.listeners.clone(), !more.presses.is_empty())
        })
    });
    let pointer = match data {
        EventData::Pointer(p) if is_press(event) => Some((p.kind, p.id)),
        _ => None,
    };
    // Who is alone has no others to be told apart from, until it claims a press: then it doesn't hear what is for others.
    let Some(pointer) = pointer.filter(|_| listeners.len() > 1 || is_claimed) else {
        return with_data(data, |data| {
            let mut used = false;
            for listener in &listeners {
                used = used || call(listener, event, data);
            }
            used && event.is_answered()
        });
    };
    let plan = with(|rt| {
        let more = rt.nodes.more(node);
        more.map(|more| Plan::new(&mut more.presses, pointer, event))
    });
    let Some(plan) = plan else { return false };
    with_data(data, |data| {
        for (number, listener) in listeners.iter().enumerate() {
            let hears = with(|rt| {
                let press = rt
                    .nodes
                    .more(node)
                    .and_then(|more| find(&mut more.presses, pointer));
                press.is_none_or(|press| plan.hears(press, number, listener.cx, event))
            });
            if hears {
                call(listener, event, data);
            }
        }
    });
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.presses.retain(|press| !press.is_over);
        }
    });
    false
}

fn is_press(event: EventId) -> bool {
    use EventId as E;
    matches!(
        event,
        E::PointerDown | E::PointerMove | E::PointerUp | E::PointerCancel
    )
}

fn call(listener: &Listener, event: EventId, data: *const c_void) -> bool {
    let mut used = false;
    for handler in listener.of(event) {
        // SAFETY: it only remembers that a handler comes.
        unsafe { mos_handles() };
        // SAFETY: the program gave these together, and `data` is what this event has.
        used = used || unsafe { (handler.call)(listener.cx, data) } && event.is_answered();
    }
    used
}

fn find(presses: &mut [Press], pointer: (PointerKind, i32)) -> Option<&mut Press> {
    presses.iter_mut().find(|press| press.pointer == pointer)
}

/// Who hears of an event of a press.
struct Plan {
    /// Who had claimed it before this event.
    owner: Option<Cx>,
    /// It is over for everyone but the owner.
    is_for_others: bool,
}

impl Plan {
    fn new(presses: &mut Vec<Press>, pointer: (PointerKind, i32), event: EventId) -> Self {
        if event == EventId::PointerDown {
            presses.retain(|press| press.pointer != pointer);
            presses.push(Press {
                pointer,
                claimed: None,
                told: false,
                is_over: false,
                reached: 0,
            });
        }
        let Some(press) = find(presses, pointer) else {
            return Self {
                owner: None,
                is_for_others: false,
            };
        };
        let is_for_others = event == EventId::PointerCancel
            && press.claimed.is_some()
            && !std::mem::replace(&mut press.told, true);
        press.is_over =
            event == EventId::PointerUp || event == EventId::PointerCancel && !is_for_others;
        Self {
            owner: press.claimed,
            is_for_others,
        }
    }

    /// Whether a listener hears of it. Nobody does as soon as the press is claimed on the way.
    fn hears(&self, press: &mut Press, number: usize, cx: Cx, event: EventId) -> bool {
        let is_owner = self.owner == Some(cx);
        match event {
            EventId::PointerDown if press.claimed.is_some() => false,
            EventId::PointerDown => {
                press.reached = number + 1;
                true
            }
            _ if self.is_for_others => !is_owner && number < press.reached,
            _ if self.owner.is_some() => is_owner,
            EventId::PointerCancel => number < press.reached,
            _ => true,
        }
    }
}

/// Every press that began on the node and that nobody has claimed belongs to one of its listeners now.
pub(crate) fn claim(node: Number, listener: Cx) {
    with(|rt| {
        let Some((scene, id)) = rt.at(node) else {
            return;
        };
        let claimed = scene.claim(id);
        let Some(more) = rt.nodes.more(node) else {
            return;
        };
        for pointer in claimed {
            if find(&mut more.presses, pointer).is_none() {
                more.presses.push(Press {
                    pointer,
                    claimed: None,
                    told: false,
                    is_over: false,
                    reached: 0,
                });
            }
            if let Some(press) = find(&mut more.presses, pointer) {
                press.claimed = Some(listener);
            }
        }
    });
}

/// Whether a listener has claimed a press that isn't over.
pub(crate) fn has_press(node: Number, listener: Cx) -> bool {
    with(|rt| {
        let more = rt.nodes.get(node).and_then(|entry| entry.more.as_ref());
        let mine = |press: &Press| press.claimed == Some(listener) && !press.is_over;
        more.is_some_and(|more| more.presses.iter().any(mine))
    })
}
