//! Views that are carried without a button that is held: by keys, clicks on grips and assistive technology. And scrolling at
//! edges.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};

use super::super::{Spec, block, column, row, view};
use super::{Stage, yes};
use crate::{
    AssistAction, EventData, Input, Key, Modifiers, NamedKey, NodeId, PointerAction, Scene, Takes,
    Value,
};

const RED: u32 = 0xff00_00ff;
const TASK: i32 = 1;

fn task() -> Spec {
    block(100.0, 20.0, RED).carry(TASK)
}

fn put_down(scene: &mut Scene, node: NodeId, _: EventId, data: &EventData) {
    if let EventData::Carried(carried) = data {
        scene.insert(node, carried.from, carried.before);
    }
}

/// `b` has the items `c`, `d` and `e`, and `f` beside it has `g` and `h`.
fn board() -> Stage {
    let list = |rows: usize| {
        let column = column().size(100.0, 120.0).takes(TASK, TASK);
        column.with((0..rows).map(|_| task()))
    };
    let mut stage = Stage::new(row().with([list(3), list(2)]));
    stage.on_event(put_down);
    stage
}

fn alt(stage: &mut Stage, named: NamedKey) -> bool {
    stage.press_key(Key {
        named,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        ..Key::default()
    })
}

fn assist(stage: &mut Stage, name: &str, action: AssistAction) {
    let node = stage.node(name).to_u64();
    stage.input(Input::Assist { node, action });
}

fn rest(stage: &mut Stage) {
    for _ in 0..3 {
        stage.check();
        stage.wait(2000.0);
    }
    stage.check();
}

fn state(stage: &Stage) -> (String, String) {
    let those = |what| stage.those(what);
    (those(Interaction::Carried), those(Interaction::Targeted))
}

fn said(stage: &Stage) -> String {
    let last = stage.scene.announced().last();
    last.map_or(String::new(), ToString::to_string)
}

#[test]
fn keys_go_from_place_to_place() {
    let mut stage = board();
    assist(&mut stage, "c", AssistAction::Focus);
    assert_eq!(stage.focused(), "c");
    // The first key takes it one step on.
    assert!(alt(&mut stage, NamedKey::Down));
    assert_eq!(state(&stage), ("c".into(), "b".into()));
    assert_eq!(said(&stage), "2/3");
    rest(&mut stage);
    let places = ["c", "d", "e"].map(|name| stage.at(stage.node(name))[1]);
    assert_eq!(places, [20.0, 0.0, 40.0]);
    // Beside it is the other list.
    assert!(stage.key(NamedKey::Right));
    assert_eq!(state(&stage), ("c".into(), "f".into()));
    assert_eq!(said(&stage), "2/3");
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("c")), [100.0, 20.0, 100.0, 20.0]);
    // Nothing is further to the right.
    stage.key(NamedKey::Right);
    stage.key(NamedKey::End);
    assert_eq!(said(&stage), "3/3");
    stage.key(NamedKey::Down);
    assert_eq!(said(&stage), "3/3");
    assert_eq!(stage.log(), [""; 0]);
    stage.key(NamedKey::Enter);
    assert_eq!(stage.log(), ["f drop c before the end"]);
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("c")), [100.0, 40.0, 100.0, 20.0]);
    assert_eq!(stage.focused(), "c");
}

#[test]
fn escape_and_the_old_place_drop_nothing() {
    for last in [NamedKey::Escape, NamedKey::Enter] {
        let mut stage = board();
        assist(&mut stage, "d", AssistAction::Focus);
        alt(&mut stage, NamedKey::Up);
        rest(&mut stage);
        if last == NamedKey::Enter {
            alt(&mut stage, NamedKey::Down);
        }
        stage.key(last);
        rest(&mut stage);
        assert_eq!(stage.log(), [""; 0]);
        assert_eq!(state(&stage), (String::new(), String::new()));
        assert_eq!(stage.at(stage.node("d"))[1], 20.0);
    }
}

#[test]
fn tab_goes_to_other_targets() {
    let mut stage = board();
    assist(&mut stage, "d", AssistAction::Move);
    assert_eq!(said(&stage), "2/3");
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "b");
    stage.shift(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
    // Its focus hasn't moved, and other keys do nothing.
    stage.key(NamedKey::PageDown);
    assert_eq!(state(&stage).0, "d");
    // One that refuses is left out.
    stage.host.refuses = vec![stage.node("b")];
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
    stage.key(NamedKey::Space);
    assert_eq!(stage.log(), ["f drop d before h"]);
    rest(&mut stage);
}

#[test]
fn a_view_that_takes_something_again_is_one_target() {
    let mut stage = board();
    let list = stage.node("b");
    let takes = Takes {
        what: TASK,
        before: TASK,
        is_asked: true,
    };
    for drops in [vec![], vec![], vec![takes], vec![], vec![takes]] {
        stage.scene.set_drops(list, drops);
    }
    stage.check();
    assist(&mut stage, "c", AssistAction::Move);
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "b");
    // One that takes nothing any more is none.
    stage.scene.set_drops(list, Vec::new());
    stage.check();
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
    stage.key(NamedKey::Tab);
    assert_eq!(state(&stage).1, "f");
}

/// `a` has `b` with the grip `c`, and `d`.
fn with_grip() -> Stage {
    let grip = block(20.0, 20.0, RED).p(PropId::Grip, yes());
    let item = row().size(100.0, 20.0).carry(TASK).with([grip]);
    let list = column().size(100.0, 100.0).takes(TASK, TASK);
    let mut stage = Stage::new(list.with([item, task()]));
    stage.on_event(put_down);
    stage
}

#[test]
fn a_click_on_a_grip_keeps_it() {
    let mut stage = with_grip();
    stage.click(10.0, 10.0);
    assert_eq!(state(&stage), ("b".into(), "a".into()));
    // The mouse moves it, without a button.
    stage.moved(10.0, 32.0);
    assert_eq!(state(&stage), ("b".into(), "a".into()));
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("d"))[1], 0.0);
    assert_eq!(stage.log(), [""; 0]);
    stage.down(10.0, 32.0);
    assert_eq!(stage.log(), ["a drop b before the end"]);
    assert_eq!(state(&stage).0, "");
    stage.up(10.0, 32.0);
    rest(&mut stage);
    // Where nothing is, a press takes it back.
    stage.click(10.0, 30.0);
    assert_eq!(state(&stage).0, "b");
    stage.moved(300.0, 200.0);
    stage.click(300.0, 200.0);
    assert_eq!(state(&stage).0, "");
    assert_eq!(stage.log(), [""; 0]);
    rest(&mut stage);
}

#[test]
fn a_grip_has_the_focus_for_its_view() {
    let mut stage = with_grip();
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "d");
    stage.shift(NamedKey::Tab);
    assert!(stage.key(NamedKey::Enter));
    assert_eq!(state(&stage).0, "b");
    // The same key, still held.
    stage.press_key(Key {
        named: NamedKey::Enter,
        repeated: true,
        ..Key::default()
    });
    assert_eq!(state(&stage).0, "b");
    stage.key(NamedKey::Down);
    stage.key(NamedKey::Enter);
    assert_eq!(stage.log(), ["a drop b before the end"]);
    rest(&mut stage);
    assert_eq!(stage.focused(), "c");
}

#[test]
fn a_tap_puts_down_and_a_finger_scrolls() {
    let list = column().size(100.0, 600.0).takes(TASK, TASK);
    let rows = (0..10).map(|_| task());
    let scroll = view(NodeKind::Scroll).size(100.0, 100.0);
    let mut stage = Stage::new(scroll.with([list.with(rows)]));
    stage.on_event(put_down);
    assist(&mut stage, "c", AssistAction::Move);
    stage.finger(1, PointerAction::Down, 50.0, 80.0);
    stage.finger(1, PointerAction::Move, 50.0, 60.0);
    stage.finger(1, PointerAction::Move, 50.0, 40.0);
    assert!(stage.offset("a").y > 0.0);
    stage.finger(1, PointerAction::Up, 50.0, 40.0);
    assert_eq!(state(&stage).0, "c");
    assert_eq!(stage.log(), [""; 0]);
    rest(&mut stage);
    stage.tap(50.0, 70.0);
    assert_eq!(state(&stage).0, "");
    assert_eq!(stage.log().len(), 1);
    rest(&mut stage);
}

#[test]
fn it_scrolls_at_edges() {
    let list = column().size(100.0, 600.0).takes(TASK, TASK);
    let rows = (0..10).map(|_| task());
    let scroll = view(NodeKind::Scroll).size(100.0, 100.0);
    let mut stage = Stage::new(scroll.with([list.with(rows)]));
    stage.on_event(put_down);
    stage.down(50.0, 10.0);
    stage.moved(50.0, 50.0);
    stage.check();
    stage.wait(500.0);
    stage.check();
    assert_eq!(stage.offset("a").y, 0.0);
    // A fifth of what is seen is 20px.
    stage.moved(50.0, 90.0);
    stage.check();
    assert!(stage.scene.is_moving());
    stage.wait(100.0);
    stage.check();
    let y = stage.offset("a").y;
    assert!((y - 60.0).abs() < 0.01, "{y}");
    // It goes on until the end.
    for _ in 0..20 {
        stage.wait(100.0);
        stage.check();
    }
    assert_eq!(stage.offset("a").y, 500.0);
    assert!(!stage.scene.scrolls_at_edge());
    stage.up(50.0, 90.0);
    rest(&mut stage);
    assert_eq!(stage.log(), ["b drop c before the end"]);
    // Files do the same.
    stage.input(Input::DragOver(Some(crate::Point::new(50.0, 0.0))));
    stage.check();
    stage.wait(100.0);
    stage.check();
    let y = stage.offset("a").y;
    assert!((y - 380.0).abs() < 0.01, "{y}");
    stage.input(Input::DragOver(None));
    stage.wait(100.0);
    stage.check();
    assert_eq!(stage.offset("a").y, y);
}

/// Items of 20px in a lazy column, by what they are called. The program gives those that it is asked for.
struct Lazy {
    stage: Stage,
    list: NodeId,
    order: Rc<RefCell<Vec<u32>>>,
    made: Rc<RefCell<Vec<(u32, NodeId)>>>,
}

fn lazy(count: u32) -> Lazy {
    let list = column().wide().p(PropId::Lazy, Value::Bool(true));
    let scroll = view(NodeKind::Scroll).size(100.0, 100.0);
    let mut stage = Stage::new(scroll.with([list.takes(TASK, TASK)]));
    let list = stage.node("b");
    let order: Rc<RefCell<Vec<u32>>> = Rc::new(RefCell::new((0..count).collect()));
    let made: Rc<RefCell<Vec<(u32, NodeId)>>> = Rc::default();
    let (items, known) = (order.clone(), made.clone());
    stage.host.items = Some(Box::new(move |scene, node, ranges: &[Range<u32>]| {
        let items = items.borrow();
        let wanted: Vec<u32> = (ranges.iter().cloned().flatten())
            .map(|item| items[item as usize])
            .collect();
        let mut made = known.borrow_mut();
        made.retain(|&(name, child)| {
            let stays = wanted.contains(&name);
            if !stays {
                scene.remove(child);
            }
            stays
        });
        for name in wanted {
            let old = made.iter().find(|(known, _)| *known == name).copied();
            let child = old.map_or_else(|| task().build(scene), |(_, child)| child);
            if old.is_none() {
                made.push((name, child));
            }
            scene.insert(node, child, None);
        }
    }));
    let (items, known) = (order.clone(), made.clone());
    stage.on_event(move |scene, list, _, data| {
        let EventData::Carried(carried) = data else {
            return;
        };
        let known = known.borrow();
        let name_of = |node| {
            known
                .iter()
                .find(|(_, n)| *n == node)
                .map(|(name, _)| *name)
        };
        let name = name_of(carried.from).expect("it is one of them");
        let before = carried.before.and_then(name_of);
        let mut items = items.borrow_mut();
        let from = items.iter().position(|&other| other == name);
        let from = from.expect("it is one of them");
        items.remove(from);
        let at = items.iter().position(|&other| Some(other) == before);
        let at = at.unwrap_or(items.len());
        items.insert(at, name);
        // Those in between have other numbers now.
        let changed = from.abs_diff(at) as u32 + 1;
        scene.splice_items(list, from.min(at) as u32, changed, changed);
        let place = |name: u32| items.iter().position(|&other| other == name);
        let mut there: Vec<(u32, NodeId)> = (known.iter())
            .filter_map(|&(name, node)| Some((place(name)? as u32, node)))
            .collect();
        there.sort_by_key(|(at, _)| *at);
        for (_, node) in &there {
            scene.insert(list, *node, None);
        }
        scene.name_items(list, there.iter().map(|(at, _)| *at));
    });
    stage.scene.set_items(list, count);
    stage.check();
    Lazy {
        stage,
        list,
        order,
        made,
    }
}

impl Lazy {
    fn node(&self, name: u32) -> NodeId {
        let made = self.made.borrow();
        let found = made.iter().find(|(known, _)| *known == name);
        found.expect("it doesn't exist").1
    }

    fn assist(&mut self, name: u32, action: AssistAction) {
        let node = self.node(name).to_u64();
        self.stage.input(Input::Assist { node, action });
    }

    fn key(&mut self, named: NamedKey) {
        self.stage.key(named);
        rest(&mut self.stage);
    }

    /// Where it is on the screen.
    fn top(&self, name: u32) -> f32 {
        self.stage.at(self.node(name))[1]
    }
}

#[test]
fn keys_go_through_lazy_columns() {
    let mut lazy = lazy(1000);
    lazy.assist(1, AssistAction::Move);
    rest(&mut lazy.stage);
    assert_eq!(said(&lazy.stage), "2/1000");
    for _ in 0..12 {
        lazy.key(NamedKey::Down);
    }
    assert_eq!(said(&lazy.stage), "14/1000");
    // Its place was scrolled into sight.
    assert_eq!(lazy.top(1), 80.0);
    assert_eq!(lazy.top(13), 60.0);
    lazy.key(NamedKey::End);
    assert_eq!(said(&lazy.stage), "1000/1000");
    assert_eq!(lazy.top(1), 80.0);
    lazy.key(NamedKey::Up);
    assert_eq!(said(&lazy.stage), "999/1000");
    lazy.key(NamedKey::Enter);
    let order = lazy.order.borrow().clone();
    assert_eq!(order[996..], [997, 998, 1, 999]);
    // Nothing jumps, although all numbers in between have changed.
    assert_eq!([999, 1].map(|name| lazy.top(name)), [80.0, 60.0]);
    let scene = &lazy.stage.scene;
    assert_eq!(
        scene.held(lazy.list).last().map(|range| range.end),
        Some(1000)
    );
}

#[test]
fn the_mouse_puts_things_into_lazy_columns() {
    let mut lazy = lazy(1000);
    lazy.stage.down(10.0, 30.0);
    lazy.stage.moved(10.0, 50.0);
    rest(&mut lazy.stage);
    assert_eq!(
        [0, 2, 1, 3].map(|name| lazy.top(name)),
        [0.0, 20.0, 40.0, 60.0]
    );
    lazy.stage.up(10.0, 50.0);
    rest(&mut lazy.stage);
    assert_eq!(lazy.order.borrow()[..4], [0, 2, 1, 3]);
    assert_eq!(
        [0, 2, 1, 3].map(|name| lazy.top(name)),
        [0.0, 20.0, 40.0, 60.0]
    );
    // It stays while its old place is far away.
    lazy.stage.down(10.0, 30.0);
    lazy.stage.moved(10.0, 50.0);
    lazy.stage.moved(10.0, 95.0);
    for _ in 0..10 {
        lazy.stage.wait(100.0);
        lazy.stage.check();
    }
    assert!(lazy.stage.offset("a").y > 400.0);
    lazy.stage.moved(10.0, 50.0);
    rest(&mut lazy.stage);
    lazy.stage.up(10.0, 50.0);
    rest(&mut lazy.stage);
    let at = lazy.order.borrow().iter().position(|&name| name == 2);
    assert!(at.is_some_and(|at| at > 20));
    assert!((0.0..100.0).contains(&lazy.top(2)));
}

/// While it is carried, the pointer is on nothing new. No list has room for it here, so nothing else changes when it is gone.
#[test]
fn the_pointer_is_free_once_the_carried_view_is_gone() {
    let grip = block(20.0, 20.0, RED).p(PropId::Grip, yes());
    let item = row().size(100.0, 20.0).carry(TASK).with([grip]);
    let around = column().size(100.0, 20.0);
    let mut stage = Stage::new(row().with([around.with([item]), block(100.0, 20.0, RED)]));
    stage.click(10.0, 10.0);
    rest(&mut stage);
    assert_eq!(state(&stage).0, "c");
    stage.moved(110.0, 10.0);
    rest(&mut stage);
    assert_ne!(stage.those(Interaction::Hovered), "ae");
    stage.remove("c");
    stage.check();
    assert_eq!(stage.those(Interaction::Hovered), "ae");
}
