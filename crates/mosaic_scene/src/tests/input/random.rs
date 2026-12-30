//! Random windows, pointers, keys, and handlers that change the tree while events are on their way, compared with
//! simpler ways to find out the same.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::{Anchor, EventId, Interaction, NodeKind, PropId};
use mosaic_paint::Pixmap;

use super::super::{Call, Spec, World, px, view};
use super::POINTER;
use crate::node::{LIFTED, bit};
use crate::test_util::Random;
use crate::{
    Button, DragPhase, EventData, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction,
    PointerKind, Scene, Value,
};

/// How many times to try something, more if `MOSAIC_THOROUGH` says so.
pub(super) fn count(normal: u32) -> u32 {
    let times = std::env::var("MOSAIC_THOROUGH").ok();
    normal * times.and_then(|v| v.parse().ok()).unwrap_or(1)
}

fn pick<T: Copy>(r: &mut Random, of: &[T]) -> T {
    of[r.below(of.len() as u32) as usize]
}

// What is hit is what is painted there.

/// Another one for every number and every `set`. Those of two views mixed can be that of a third, but hardly in two
/// sets.
fn color(n: u32, set: u32) -> u32 {
    // Each step only changes the order of all numbers with 24 bits.
    let mut mixed = n + 1000 * set;
    for by in [0x9e_3779, 0x85_ebcb, 0xc2_b2af] {
        mixed = mixed.wrapping_mul(by) & 0xff_ffff;
        mixed ^= mixed >> 11;
    }
    mixed << 8 | 0xff
}

/// Views of different colors that cover each other, stick out, are cut off, turned, scaled and scrolled.
fn colored(r: &mut Random, depth: u32, set: u32, next: &mut u32) -> Spec {
    let kinds = [
        NodeKind::Box,
        NodeKind::Row,
        NodeKind::Column,
        NodeKind::Column,
        NodeKind::Scroll,
        NodeKind::Layer,
    ];
    let kind = if depth == 0 {
        NodeKind::Column
    } else {
        pick(r, &kinds)
    };
    *next += 1;
    let mut spec = view(kind).fill(color(*next, set));
    if r.below(3) > 0 || kind == NodeKind::Scroll {
        let side = |r: &mut Random| 10.0 + r.below(600) as f32 / 4.0;
        spec = spec.size(side(r), side(r));
    }
    let mut maybe = |spec: Spec, chance: u32, f: &mut dyn FnMut(Spec, &mut Random) -> Spec| {
        if r.below(chance) == 0 {
            f(spec, r)
        } else {
            spec
        }
    };
    let around = |r: &mut Random, by: u32| r.below(2 * by) as f32 / 2.0 - by as f32 / 2.0;
    spec = maybe(spec, 3, &mut |spec, r| spec.pad(r.below(20) as f32 / 2.0));
    spec = maybe(spec, 4, &mut |spec, r| spec.radius(r.below(40) as f32));
    spec = maybe(spec, 4, &mut |spec, r| {
        spec.f(PropId::OffsetX, around(r, 60))
    });
    spec = maybe(spec, 4, &mut |spec, r| {
        spec.f(PropId::OffsetY, around(r, 60))
    });
    spec = maybe(spec, 4, &mut |spec, r| {
        spec.p(PropId::Z, Value::I32(r.below(5) as i32 - 2))
    });
    spec = maybe(spec, 4, &mut |spec, _| {
        spec.p(PropId::Clip, Value::Bool(true))
    });
    spec = maybe(spec, 8, &mut |spec, r| {
        spec.f(PropId::Rotate, around(r, 180))
    });
    spec = maybe(spec, 8, &mut |spec, r| {
        spec.f(PropId::Scale, 0.5 + r.below(4) as f32 / 4.0)
    });
    spec = maybe(spec, 8, &mut |spec, r| {
        spec.f(PropId::Gap, r.below(8) as f32)
    });
    if kind == NodeKind::Layer {
        let anchors = [
            Anchor::Below,
            Anchor::After,
            Anchor::Window,
            Anchor::WindowEnd,
        ];
        spec = spec.p(PropId::Anchor, Value::Enum(pick(r, &anchors) as u8));
        if r.below(3) == 0 {
            // What is behind has other colors.
            let scrim = Value::Color(0x0000_00a0);
            spec = spec
                .p(PropId::Modal, Value::Bool(true))
                .p(PropId::Scrim, scrim);
        }
    }
    let children = if depth < 5 { r.below(4) } else { 0 };
    for _ in 0..children {
        spec = spec.with([colored(r, depth + 1, set, next)]);
    }
    spec
}

fn all_in(scene: &Scene, from: NodeId) -> Vec<NodeId> {
    let mut all = Vec::new();
    let mut work = vec![from];
    while let Some(node) = work.pop() {
        all.push(node);
        let children: Vec<NodeId> = scene.children(node).collect();
        work.extend(children.into_iter().rev());
    }
    all
}

/// A window full of such views, each with its color.
fn colorful(seed: u32, set: u32) -> (World, HashMap<u32, NodeId>) {
    let r = &mut Random::new(u64::from(seed) + 1);
    let mut world = World::new(400.0, 300.0);
    world.resize(400.0, 300.0, pick(r, &[1.0, 1.0, 1.5, 2.0]));
    world.scene.set_rtl(r.below(3) == 0);
    world.scene.set_system(crate::System::Apple);
    let mut next = 0;
    let spec = colored(r, 0, set, &mut next);
    let first = world.add(spec.size(380.0, 290.0));
    world.frame();
    let nodes = all_in(&world.scene, first);
    let numbers = (1..=next).map(|n| color(n, set));
    let colors: HashMap<u32, NodeId> = numbers.zip(nodes.clone()).collect();
    assert_eq!((nodes.len(), colors.len()), (next as usize, next as usize));
    for &node in &nodes {
        if world.scene.kind(node) == Some(NodeKind::Scroll) {
            let to = Point::new(around_zero(r), r.below(100) as f32);
            world.scene.scroll_to(node, to);
        }
    }
    world.frame();
    // Without scroll bars.
    world.now += 5000.0;
    world.frame();
    (world, colors)
}

#[test]
fn what_is_hit_is_what_is_painted() {
    let compared: usize = (0..count(60)).map(hit_everywhere).sum();
    assert!(compared > 1_000_000, "only {compared} pixels");
}

/// One window of it again, given as `MOSAIC_SEED`.
#[test]
fn one_window() {
    let seed = std::env::var("MOSAIC_SEED").ok();
    if let Some(seed) = seed.and_then(|v| v.parse().ok()) {
        hit_everywhere(seed);
    }
}

/// Compares all pixels that belong to one view, and says how many.
fn hit_everywhere(seed: u32) -> usize {
    let (mut world, colors) = colorful(seed, 0);
    let (mut other, others) = colorful(seed, 1);
    let (picture, second) = (world.whole(), other.whole());
    let scale = world.scene.window.scale;
    let find = |picture: &Pixmap, colors: &HashMap<u32, NodeId>, x: i32, y: i32| {
        let color = u32::from_be_bytes(picture.get(x, y).to_le_bytes());
        colors.get(&color).copied()
    };
    let mut compared = 0;
    for y in 0..picture.height() as i32 {
        for x in 0..picture.width() as i32 {
            // Pixels that belong to several views have a color that none has.
            let Some(node) = find(&picture, &colors, x, y) else {
                continue;
            };
            if find(&second, &others, x, y) != Some(node) {
                continue;
            }
            let at = Point::new((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let hit = world.scene.hit(at).map(|ix| world.scene.nodes.id(ix));
            compared += 1;
            assert!(
                hit == Some(node),
                "at {at:?}, seed {seed}: {hit:?} instead of {node:?}\n{}",
                world.scene.dump(world.scene.root())
            );
        }
    }
    compared
}

fn around_zero(r: &mut Random) -> f32 {
    r.below(200) as f32 - 100.0
}

// Whatever handlers do, everyone hears a story that makes sense.

const EVENTS: [EventId; 16] = [
    EventId::Click,
    EventId::DoubleClick,
    EventId::LongPress,
    EventId::ContextMenu,
    EventId::Hover,
    EventId::Hover,
    EventId::Focus,
    EventId::Focus,
    EventId::Drag,
    EventId::Drag,
    EventId::Wheel,
    EventId::Key,
    EventId::Dismiss,
    EventId::Dismiss,
    EventId::Drop,
    EventId::Scroll,
];

/// Slots of every view here.
const SLOTS: [PropId; 5] = [
    PropId::Disabled,
    PropId::OffsetX,
    PropId::Height,
    PropId::Z,
    PropId::Focusable,
];

fn value(r: &mut Random, slot: usize, disabling: bool) -> Value {
    match SLOTS[slot] {
        PropId::Disabled => Value::Bool(disabling && r.below(3) == 0),
        PropId::OffsetX => Value::F32(r.below(100) as f32 - 50.0),
        PropId::Height => px(10.0 + r.below(120) as f32),
        PropId::Z => Value::I32(r.below(3) as i32),
        _ => Value::Bool(r.below(3) != 0),
    }
}

/// A view that hears of some things, with some in it.
fn make(scene: &mut Scene, r: &mut Random, depth: u32, disabling: bool) -> NodeId {
    let kinds = [
        NodeKind::Box,
        NodeKind::Row,
        NodeKind::Row,
        NodeKind::Column,
        NodeKind::Column,
        NodeKind::Scroll,
        NodeKind::TextInput,
        NodeKind::Layer,
    ];
    let kind = pick(r, &kinds);
    let mut spec = view(kind).fill(r.below(0x00ff_ffff) << 8 | 0xff);
    spec = spec.p(PropId::Width, px(20.0 + r.below(200) as f32));
    for (n, prop) in SLOTS.into_iter().enumerate() {
        spec = spec.slot(prop, n as u8);
    }
    if kind == NodeKind::Layer {
        let anchors = [Anchor::Below, Anchor::Window, Anchor::Pointer];
        spec = spec.p(PropId::Anchor, Value::Enum(pick(r, &anchors) as u8));
        match r.below(6) {
            0 => spec = spec.p(PropId::Modal, Value::Bool(true)),
            1 => spec = spec.p(PropId::HoverOnly, Value::Bool(true)),
            _ => {}
        }
    }
    match r.below(12) {
        0 => spec = spec.p(PropId::Autofocus, Value::Bool(true)),
        1 => spec = spec.p(PropId::FocusGroup, Value::Enum(r.below(3) as u8)),
        2 => spec = spec.p(PropId::TabIndex, Value::I32(r.below(4) as i32 - 1)),
        _ => {}
    }
    if r.below(2) == 0 {
        spec = super::hears(spec, &POINTER);
    }
    for _ in 0..r.below(4) {
        let event = pick(r, &EVENTS);
        spec = spec.on(event);
        if event == EventId::Focus {
            spec = spec.on(EventId::Blur);
        }
    }
    match r.below(12) {
        0 => spec = spec.carry(1),
        1 => spec = spec.takes(1, 0),
        2 => spec = spec.takes(1, 1),
        3 => spec = spec.p(PropId::Grip, Value::Bool(true)),
        _ => {}
    }
    let node = spec.build(scene);
    for slot in 0..SLOTS.len() {
        let value = value(r, slot, disabling);
        scene.set(node, 0, slot as u8, value);
    }
    if kind != NodeKind::TextInput && depth < 4 {
        for _ in 0..r.below(4) {
            let child = make(scene, r, depth + 1, disabling);
            scene.insert(node, child, None);
        }
    }
    node
}

/// What a program does to its views.
fn change(scene: &mut Scene, r: &mut Random, disabling: bool, claims: &mut Vec<Claimed>) -> String {
    let root = scene.root();
    let all = all_in(scene, root);
    let node = pick(r, &all);
    match r.below(12) {
        0 | 1 if node != root => {
            scene.remove(node);
            format!("remove {node:?}")
        }
        2 | 3 if node != root => {
            let inside = all_in(scene, node);
            let to = pick(r, &all);
            if inside.contains(&to) || scene.kind(to) == Some(NodeKind::TextInput) {
                return String::new();
            }
            let children: Vec<NodeId> = scene.children(to).filter(|&n| n != node).collect();
            let place = r.below(children.len() as u32 + 1) as usize;
            scene.insert(to, node, children.get(place).copied());
            format!("move {node:?} to {to:?} at {place}")
        }
        4 | 5 if scene.kind(node) != Some(NodeKind::TextInput) && all.len() < 80 => {
            let new = make(scene, r, 2, disabling);
            scene.insert(node, new, None);
            format!("add {new:?} to {node:?}")
        }
        6 | 7 if node != root => {
            let slot = r.below(SLOTS.len() as u32) as usize;
            let value = value(r, slot, disabling);
            scene.set(node, 0, slot as u8, value.clone());
            format!("set {:?} of {node:?} to {value:?}", SLOTS[slot])
        }
        8 => {
            let to = (r.below(4) != 0).then_some(node);
            scene.focus(to, r.below(2) == 0);
            format!("focus {to:?}")
        }
        9 => {
            let claimed = scene.claim(node);
            claims.extend(claimed.iter().map(|&(kind, id)| (node, kind, id)));
            format!("{node:?} claims {claimed:?}")
        }
        10 => {
            let to = Point::new(0.0, r.below(100) as f32);
            scene.scroll_to(node, to);
            format!("scroll {node:?} to {to:?}")
        }
        11 if node != root => {
            let number = r.below(2) as i32;
            scene.set_carry(node, number);
            format!("{node:?} carries {number}")
        }
        _ => String::new(),
    }
}

type Claimed = (NodeId, PointerKind, i32);

/// What a view was told about a pointer that is down.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Told {
    Down,
    /// It is over, unless a gesture claims it in the last moment.
    Lifted,
    /// It is over for all but the gesture that has claimed it.
    Cancelled,
}

/// Follows the events of all views.
#[derive(Default)]
struct Story {
    /// Whether views are disabled in it.
    disabling: bool,
    presses: HashMap<Claimed, Told>,
    /// Pointers that are down.
    down: Vec<(PointerKind, i32)>,
    dragged: Vec<NodeId>,
    hovered: Vec<NodeId>,
    focused: Vec<NodeId>,
}

impl Story {
    fn follow(&mut self, call: &Call, claims: &[Claimed]) -> Result<(), &'static str> {
        let Call::Event(node, event, data) = call else {
            return Ok(());
        };
        let toggle = |list: &mut Vec<NodeId>, on: bool| {
            let is = list.contains(node);
            if on {
                list.push(*node);
            } else {
                list.retain(|n| n != node);
            }
            is != on
        };
        match (event, data) {
            (EventId::Hover, EventData::Hover(on)) => toggle(&mut self.hovered, *on)
                .then_some(())
                .ok_or("hovered twice, or not at all"),
            (EventId::Focus | EventId::Blur, _) => {
                toggle(&mut self.focused, *event == EventId::Focus)
                    .then_some(())
                    .ok_or("focused twice, or not at all")
            }
            (EventId::Drag, EventData::Drag(drag)) => {
                let is = self.dragged.contains(node);
                match drag.phase {
                    DragPhase::Started => self.dragged.push(*node),
                    DragPhase::Moved => {}
                    _ => self.dragged.retain(|n| n != node),
                }
                (is != (drag.phase == DragPhase::Started))
                    .then_some(())
                    .ok_or("a drag that began twice, or never")
            }
            (_, EventData::Pointer(p)) => {
                let key = (*node, p.kind, p.id);
                let told = self.presses.get(&key).copied();
                let claimed = claims.contains(&key);
                let hears = told == Some(Told::Down) || told == Some(Told::Cancelled) && claimed;
                match event {
                    EventId::PointerDown => {
                        self.presses.insert(key, Told::Down);
                        told.is_none().then_some(()).ok_or("pressed twice")
                    }
                    EventId::PointerMove => {
                        let rests = !self.down.contains(&(p.kind, p.id));
                        // Where nobody hears of a press any more, the mouse is on what is under it, also with its button down. It ends for all when one is
                        // disabled.
                        let is_heard = self.presses.iter().any(|((_, kind, id), told)| {
                            (*kind, *id) == (p.kind, p.id) && *told == Told::Down
                        });
                        (hears || rests || (told.is_none() || self.disabling) && !is_heard)
                            .then_some(())
                            .ok_or("moved after the end")
                    }
                    EventId::PointerUp => {
                        self.presses.insert(key, Told::Lifted);
                        hears.then_some(()).ok_or("lifted after the end")
                    }
                    EventId::PointerCancel => {
                        self.presses.insert(key, Told::Cancelled);
                        let mut claims = claims.iter();
                        let late = claims.any(|&(_, kind, id)| (kind, id) == (p.kind, p.id));
                        (hears || told == Some(Told::Lifted) && late)
                            .then_some(())
                            .ok_or("cancelled after the end")
                    }
                    _ => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }
}

const KEYS: [NamedKey; 12] = [
    NamedKey::Tab,
    NamedKey::Tab,
    NamedKey::Tab,
    NamedKey::Enter,
    NamedKey::Space,
    NamedKey::Escape,
    NamedKey::Down,
    NamedKey::Right,
    NamedKey::Home,
    NamedKey::PageDown,
    NamedKey::Menu,
    NamedKey::F1,
];

/// Pointers mostly move a little, and often are lifted where they went down.
fn input(r: &mut Random, now: f64, down: &mut Vec<(PointerKind, i32)>, last: &mut Point) -> Input {
    let position = match r.below(4) {
        0 => Point::new(r.below(400) as f32, r.below(300) as f32),
        1 => Point::new(
            last.x + r.below(40) as f32 - 20.0,
            last.y + r.below(40) as f32 - 20.0,
        ),
        _ => *last,
    };
    *last = position;
    let modifiers = Modifiers {
        shift: r.below(4) == 0,
        ..Modifiers::default()
    };
    let pointers = [
        (PointerKind::Mouse, 0),
        (PointerKind::Mouse, 0),
        (PointerKind::Touch, 1),
        (PointerKind::Touch, 2),
    ];
    let pointer = pick(r, &pointers);
    let mut action = match r.below(20) {
        0..=5 => PointerAction::Down,
        6..=12 => PointerAction::Move,
        13..=16 => PointerAction::Up,
        17 => PointerAction::Cancel,
        18 => {
            return Input::Wheel {
                time: now,
                position,
                delta: Point::new(around_zero(r), around_zero(r)),
                precise: r.below(2) == 0,
                modifiers,
            };
        }
        _ => {
            return match r.below(6) {
                0 => Input::DragOver((r.below(2) == 0).then_some(position)),
                1 => Input::Drop {
                    position,
                    items: Vec::new(),
                },
                2 => Input::Pointer {
                    time: now,
                    action: PointerAction::Leave,
                    position,
                    kind: PointerKind::Mouse,
                    id: 0,
                    button: Button::Primary,
                    pressure: 0.0,
                    modifiers,
                },
                _ => Input::Key {
                    time: now,
                    key: Key {
                        named: pick(r, &KEYS),
                        modifiers,
                        ..Key::default()
                    },
                },
            };
        }
    };
    let is_down = down.contains(&pointer);
    if is_down && action == PointerAction::Down {
        action = PointerAction::Move;
    }
    match action {
        PointerAction::Down => down.push(pointer),
        PointerAction::Up | PointerAction::Cancel => down.retain(|&p| p != pointer),
        _ => {}
    }
    Input::Pointer {
        time: now,
        action,
        position,
        kind: pointer.0,
        id: pointer.1,
        button: Button::Primary,
        pressure: 0.5,
        modifiers,
    }
}

/// `disabling` also disables views. Then not everyone hears the end of what they heard the beginning of.
fn run(seed: u64, disabling: bool) {
    let r = &mut Random::new(seed + 1);
    let mut world = World::new(400.0, 300.0);
    world.scene.set_rtl(r.below(4) == 0);
    for _ in 0..3 {
        let node = make(&mut world.scene, r, 0, disabling);
        let root = world.scene.root();
        world.scene.insert(root, node, None);
    }
    let claims: Rc<RefCell<Vec<Claimed>>> = Rc::default();
    let mut inner = Random::new(seed + 1_000_000);
    let out = claims.clone();
    // Handlers do something every few times.
    world.host.event = Some(Box::new(move |scene, _, _, _| {
        if inner.below(6) == 0 {
            let what = change(scene, &mut inner, disabling, &mut out.borrow_mut());
            if std::env::var_os("MOSAIC_LOG").is_some() {
                eprintln!("handler: {what}");
            }
        }
    }));
    let mut story = Story {
        disabling,
        ..Story::default()
    };
    let mut last = Point::new(50.0, 50.0);
    let mut log: Vec<String> = Vec::new();
    for step in 0..150 {
        world.host.take();
        match r.below(10) {
            0 => {
                let claims = &mut claims.borrow_mut();
                let what = change(&mut world.scene, r, disabling, claims);
                log.push(format!("{step}: {what}"));
            }
            1..=2 => {
                world.now += r.below(500) as f64;
                if std::env::var_os("MOSAIC_LOG").is_some() {
                    eprintln!(
                        "{}\n{}",
                        log.join("\n"),
                        world.scene.dump(world.scene.root())
                    );
                }
                let frame = world.check();
                log.push(format!("{step}: a frame at {}", world.now));
                if frame.next.is_some() {
                    // What began to move is somewhere else than it was laid out, and only the next one looks for the pointer there.
                    world.check();
                }
                check_state(&world, &log, seed);
            }
            _ => {
                let mut down = story.down.clone();
                let next = input(r, world.now, &mut down, &mut last);
                log.push(format!("{step}: {next:?}"));
                if let Input::Pointer {
                    action: PointerAction::Down,
                    ..
                } = next
                {
                    story.down.clone_from(&down);
                }
                world.input(next);
                story.down = down;
            }
        }
        for call in world.host.take() {
            log.push(format!("    {call:?}"));
            if let Err(what) = story.follow(&call, &claims.borrow()) {
                panic!("{what}, seed {seed}\n{}", log.join("\n"));
            }
        }
        // Presses that are over.
        let down = &story.down;
        let over: Vec<Claimed> = story.presses.keys().copied().collect();
        for key @ (node, kind, id) in over {
            if down.contains(&(kind, id)) {
                continue;
            }
            let told = story.presses.remove(&key);
            if told == Some(Told::Down) && !disabling && world.scene.is_alive(node) {
                panic!(
                    "{node:?} never heard the end, seed {seed}\n{}",
                    log.join("\n")
                );
            }
        }
        claims
            .borrow_mut()
            .retain(|&(_, kind, id)| down.contains(&(kind, id)));
    }
}

/// After a frame, what views know about themselves is what one would find by looking.
fn check_state(world: &World, log: &[String], seed: u64) {
    let scene = &world.scene;
    let fail = |what: String| -> ! {
        panic!(
            "{what}, seed {seed}\n{}\n{}",
            log.join("\n"),
            scene.dump(scene.root())
        )
    };
    let mask = [
        Interaction::Hovered,
        Interaction::Pressed,
        Interaction::Focused,
        Interaction::FocusVisible,
        Interaction::Carried,
        Interaction::Targeted,
    ];
    let mask = mask.into_iter().fold(LIFTED, |mask, what| mask | bit(what));
    for ix in scene.nodes.alive() {
        let (is, should) = (scene.nodes[ix].state & mask, scene.expected_state(ix));
        if is != should {
            let id = scene.nodes.id(ix);
            fail(format!("{id:?} is {is:b} instead of {should:b}"));
        }
    }
    let all = all_in(scene, scene.root());
    let hovered: Vec<NodeId> = (all.iter().copied())
        .filter(|&node| scene.is(node, Interaction::Hovered))
        .collect();
    if let Some(fresh) = scene.fresh_hover() {
        let missing = fresh.iter().find(|node| !hovered.contains(node));
        if missing.is_some() || hovered.len() > fresh.len() {
            fail(format!("hovered are {hovered:?} instead of {fresh:?}"));
        }
    }
    if let Some(node) = scene.focused() {
        let mut around = std::iter::successors(Some(node), |&node| scene.parent(node));
        if around.any(|node| scene.prop(node, PropId::Disabled) == Value::Bool(true)) {
            fail(format!("{node:?} has the focus and is disabled"));
        }
    }
}

#[test]
fn stories_make_sense() {
    for seed in 0..u64::from(count(150)) {
        run(seed, seed % 3 == 2);
    }
}

/// Runs one seed again, given as `MOSAIC_SEED`.
#[test]
fn one_seed() {
    let seed = std::env::var("MOSAIC_SEED").ok();
    if let Some(seed) = seed.and_then(|v| v.parse().ok()) {
        run(seed, seed % 3 == 2);
    }
}

// Where Tab goes.

/// A view as the model of the order sees it.
#[derive(Clone, Debug)]
struct Plan {
    /// A `tab_index`, if it can have the focus.
    stop: Option<i32>,
    group: bool,
    disabled: bool,
    inside: Vec<Plan>,
    node: Option<NodeId>,
}

fn plan(r: &mut Random, depth: u32) -> Plan {
    let count = if depth < 4 { r.below(5) } else { 0 };
    Plan {
        stop: (r.below(2) == 0).then(|| [0, 0, 0, 0, 1, 2, -1][r.below(7) as usize]),
        group: r.below(5) == 0,
        disabled: r.below(12) == 0,
        inside: (0..count).map(|_| plan(r, depth + 1)).collect(),
        node: None,
    }
}

fn spec_of(plan: &Plan) -> Spec {
    let mut spec = view(NodeKind::Column).pad(1.0);
    if let Some(index) = plan.stop {
        spec = spec
            .p(PropId::Focusable, Value::Bool(true))
            .p(PropId::TabIndex, Value::I32(index));
    }
    if plan.group {
        spec = spec.p(PropId::FocusGroup, Value::Enum(0));
    }
    if plan.disabled {
        spec = spec.p(PropId::Disabled, Value::Bool(true));
    }
    spec.with(plan.inside.iter().map(spec_of))
}

fn name(plan: &mut Plan, node: NodeId, scene: &Scene) {
    plan.node = Some(node);
    let children: Vec<NodeId> = scene.children(node).collect();
    for (inside, child) in plan.inside.iter_mut().zip(children) {
        name(inside, child, scene);
    }
}

/// All stops as index, view and group.
type Order = Vec<(i32, NodeId, Option<NodeId>)>;

fn collect(plan: &Plan, group: Option<NodeId>, out: &mut Order) {
    if plan.disabled {
        return;
    }
    if let Some(index) = plan.stop.filter(|&index| index >= 0) {
        out.push((index, plan.node.expect("named"), group));
    }
    let group = if plan.group { plan.node } else { group };
    for inside in &plan.inside {
        collect(inside, group, out);
    }
}

/// Each group, and the one around it.
fn collect_groups(plan: &Plan, around: Option<NodeId>, out: &mut Vec<(NodeId, Option<NodeId>)>) {
    let node = plan.node.expect("named");
    if plan.group {
        out.push((node, around));
    }
    let around = if plan.group { Some(node) } else { around };
    for inside in &plan.inside {
        collect_groups(inside, around, out);
    }
}

/// The item that each group had the focus in last. For the group around a row, that is the row.
type Last = HashMap<NodeId, NodeId>;

fn remember(plan: &Plan, mut node: NodeId, last: &mut Last) {
    let mut all = Vec::new();
    collect(plan, None, &mut all);
    while let Some(&(_, _, Some(group))) = all.iter().find(|stop| stop.1 == node) {
        last.insert(group, node);
        node = group;
    }
}

/// Of each group, one item stays: the one with the focus or around it, or the last one that had it, or the first. If something is in an item
/// that is a group itself, that has to be the one of its own group, too.
fn tab_order(plan: &Plan, scene: &Scene, last: &Last) -> Vec<NodeId> {
    let mut all = Vec::new();
    collect(plan, None, &mut all);
    let mut groups = Vec::new();
    collect_groups(plan, None, &mut groups);
    let around: Vec<NodeId> =
        std::iter::successors(scene.focused(), |&node| scene.parent(node)).collect();
    let entry = |group: NodeId| {
        let items = || (all.iter().filter(|stop| stop.2 == Some(group))).map(|stop| stop.1);
        (around.iter().copied())
            .find(|&node| items().any(|item| item == node))
            .or_else(|| last.get(&group).copied())
            .or_else(|| items().next())
    };
    let is_open = |mut group: Option<NodeId>| {
        while let Some(at) = group {
            let is_item = all.iter().any(|stop| stop.1 == at);
            group = groups.iter().find(|one| one.0 == at).and_then(|one| one.1);
            if is_item && group.is_some_and(|around| entry(around) != Some(at)) {
                return false;
            }
        }
        true
    };
    let is_there = |stop: &&(i32, NodeId, Option<NodeId>)| {
        let is_entry = stop.2.is_none_or(|group| entry(group) == Some(stop.1));
        is_entry && is_open(stop.2)
    };
    let all: Order = all.iter().filter(is_there).copied().collect();
    let mut order: Vec<NodeId> = Vec::new();
    for index in [1, 2, 0] {
        let these = all.iter().filter(|(i, ..)| *i == index);
        order.extend(these.map(|(_, node, _)| node));
    }
    order
}

#[test]
fn tab_goes_where_a_simple_model_says() {
    let mut stops = 0;
    for seed in 0..u64::from(count(200)) {
        let r = &mut Random::new(seed + 1);
        let mut plan = plan(r, 0);
        plan.disabled = false;
        let mut world = World::new(400.0, 300.0);
        let node = world.add(spec_of(&plan));
        name(&mut plan, node, &world.scene);
        world.frame();
        let order = tab_order(&plan, &world.scene, &Last::new());
        stops += order.len();
        let press = |world: &mut World, named, shift| {
            let time = world.now;
            let modifiers = Modifiers {
                shift,
                ..Modifiers::default()
            };
            world.input(Input::Key {
                time,
                key: Key {
                    named,
                    modifiers,
                    ..Key::default()
                },
            });
            world.scene.focused()
        };
        if order.is_empty() {
            assert_eq!(press(&mut world, NamedKey::Tab, false), None);
            continue;
        }
        let count = order.len();
        let mut last = Last::new();
        for step in 0..=3 * count {
            let back = step > count;
            // What is a stop can depend on what has the focus.
            let order = tab_order(&plan, &world.scene, &last);
            let from = world.scene.focused();
            let at = from.and_then(|node| order.iter().position(|&stop| stop == node));
            let next = match at {
                Some(at) if back => (at + order.len() - 1) % order.len(),
                Some(at) => (at + 1) % order.len(),
                None => {
                    assert_eq!(from, None, "step {step}, seed {seed}\n{plan:#?}");
                    0
                }
            };
            let to = press(&mut world, NamedKey::Tab, back);
            assert_eq!(to, Some(order[next]), "step {step}, seed {seed}\n{plan:#?}");
            remember(&plan, order[next], &mut last);
        }
        // Inside of a group, arrow keys go to each.
        let mut all = Vec::new();
        collect(&plan, None, &mut all);
        if let Some(&(_, _, group)) = all.iter().find(|(_, _, group)| group.is_some()) {
            let these = all.iter().filter(|(_, _, g)| *g == group);
            let items: Vec<NodeId> = these.map(|(_, node, _)| *node).collect();
            world.scene.focus(Some(items[0]), true);
            for n in 1..=items.len() {
                let to = press(&mut world, NamedKey::Down, false);
                assert_eq!(to, Some(items[n % items.len()]), "seed {seed}\n{plan:#?}");
            }
        }
        // What has the focus is removed: Tab goes to what came after it in the tree.
        let before = all_in(&world.scene, node);
        let gone = order[r.below(count as u32) as usize];
        if gone == node {
            continue;
        }
        world.scene.focus(Some(gone), true);
        fn cut(plan: &mut Plan, gone: NodeId) {
            plan.inside.retain(|inside| inside.node != Some(gone));
            plan.inside.iter_mut().for_each(|inside| cut(inside, gone));
        }
        cut(&mut plan, gone);
        world.scene.remove(gone);
        world.frame();
        assert_eq!(world.scene.focused(), None);
        let rank = |node: NodeId| before.iter().position(|&n| n == node);
        let left = tab_order(&plan, &world.scene, &Last::new());
        let mut all = Vec::new();
        collect(&plan, None, &mut all);
        let is_plain = |node: &NodeId| all.iter().any(|(index, n, _)| n == node && *index == 0);
        let mut later = left.iter().filter(|node| is_plain(node));
        let next = later
            .find(|&&node| rank(node) > rank(gone))
            .or(left.first());
        let to = press(&mut world, NamedKey::Tab, false);
        // The last item that had the focus in a group is remembered, which the model doesn't do.
        if all.iter().all(|(_, _, group)| group.is_none()) {
            assert_eq!(to, next.copied(), "after {gone:?}, seed {seed}\n{plan:#?}");
        }
    }
    assert!(stops > 500, "only {stops} stops");
}
