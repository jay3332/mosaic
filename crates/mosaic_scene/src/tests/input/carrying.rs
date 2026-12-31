//! Views that are carried to a place.

use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};

use super::super::{Spec, World, block, column, row, view};
use super::{Stage, yes};
use crate::test_util::Random;
use crate::{
    Button, EventData, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind,
    Scene, Tracks, Value,
};

const RED: u32 = 0xff00_00ff;
const TASK: i32 = 1;
const SONG: i32 = 2;

/// A list of rows of 100 by 20, each of which carries a task.
fn list(rows: usize) -> Spec {
    let row = |_| block(100.0, 20.0, RED).carry(TASK);
    let column = column().size(100.0, 120.0).takes(TASK, TASK);
    column.with((0..rows).map(row))
}

/// The program puts what is let go where it belongs.
fn put_down(scene: &mut Scene, node: NodeId, _: EventId, data: &EventData) {
    if let EventData::Carried(carried) = data {
        scene.insert(node, carried.from, carried.before);
    }
}

/// `b` has the items `c`, `d` and `e`, and `f` beside it has `g` and `h`.
fn board() -> Stage {
    let mut stage = Stage::new(row().with([list(3), list(2)]));
    stage.on_event(put_down);
    stage
}

fn inside(stage: &Stage, name: &str) -> String {
    let children = stage.scene.children(stage.node(name));
    children.map(|node| stage.name(node)).collect()
}

/// Lets all that moves come to its end.
fn rest(stage: &mut Stage) {
    for _ in 0..3 {
        stage.check();
        stage.wait(2000.0);
    }
    stage.check();
}

fn carried(stage: &Stage) -> String {
    stage.those(Interaction::Carried)
}

fn targeted(stage: &Stage) -> String {
    stage.those(Interaction::Targeted)
}

#[test]
fn to_another_place_in_the_list() {
    let mut stage = board();
    stage.down(10.0, 10.0);
    stage.moved(12.0, 10.0);
    assert_eq!(
        (carried(&stage), targeted(&stage)),
        (String::new(), String::new())
    );
    stage.moved(10.0, 30.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "b"));
    rest(&mut stage);
    // It is under the pointer, and the next one has made room.
    let places = ["c", "d", "e"].map(|name| stage.at(stage.node(name))[1]);
    assert_eq!(places, [20.0, 0.0, 40.0]);
    assert_eq!(stage.log(), [""; 0]);
    stage.up(10.0, 30.0);
    assert_eq!(stage.log(), ["b drop c before e"]);
    assert_eq!(
        (inside(&stage, "b"), carried(&stage)),
        ("dce".into(), String::new())
    );
    rest(&mut stage);
    let places = ["c", "d", "e"].map(|name| stage.at(stage.node(name)));
    assert_eq!(places.map(|at| at[1]), [20.0, 0.0, 40.0]);
    assert_eq!(targeted(&stage), "");
}

#[test]
fn what_is_around_it_moves_in_the_tree() {
    let mut stage = board();
    stage.down(10.0, 10.0);
    stage.moved(10.0, 30.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "b"));
    // It is behind the other list then, in a view that wasn't around it.
    let (list, other) = (stage.node("b"), stage.put_in("a", column()));
    stage.scene.insert(other, list, None);
    stage.moved(110.0, 30.0);
    rest(&mut stage);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "b"));
    stage.up(110.0, 30.0);
    rest(&mut stage);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("", ""));
}

#[test]
fn to_the_end_and_to_another_list() {
    let mut stage = board();
    stage.down(10.0, 30.0);
    stage.moved(110.0, 32.0);
    assert_eq!(targeted(&stage), "f");
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("h"))[1], 40.0);
    assert_eq!(stage.at(stage.node("e"))[1], 20.0);
    stage.up(110.0, 32.0);
    assert_eq!(stage.log(), ["f drop d before h"]);
    rest(&mut stage);
    assert_eq!(
        (&*inside(&stage, "b"), &*inside(&stage, "f")),
        ("ce", "gdh")
    );
    assert_eq!(stage.at(stage.node("d")), [100.0, 20.0, 100.0, 20.0]);
    stage.down(10.0, 10.0);
    stage.moved(110.0, 110.0);
    stage.up(110.0, 110.0);
    assert_eq!(stage.log(), ["f drop c before the end"]);
    assert_eq!(
        (&*inside(&stage, "b"), &*inside(&stage, "f")),
        ("e", "gdhc")
    );
    rest(&mut stage);
}

#[test]
fn where_nothing_happens() {
    let mut stage = board();
    // Nearer to its old place than to the next one.
    stage.down(10.0, 30.0);
    stage.moved(10.0, 36.0);
    assert_eq!(targeted(&stage), "b");
    stage.up(10.0, 36.0);
    rest(&mut stage);
    // Nothing is there.
    stage.down(10.0, 30.0);
    stage.moved(300.0, 200.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("d", ""));
    stage.up(300.0, 200.0);
    rest(&mut stage);
    // The condition doesn't hold.
    stage.host.refuses = vec![stage.node("f")];
    stage.down(10.0, 30.0);
    stage.moved(110.0, 30.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("d", ""));
    stage.up(110.0, 30.0);
    assert_eq!(stage.log(), [""; 0]);
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("d")), [0.0, 20.0, 100.0, 20.0]);
    assert_eq!(inside(&stage, "b"), "cde");
}

#[test]
fn escape_and_what_else_cancels() {
    let cancels: [fn(&mut Stage); 6] = [
        |stage| assert!(stage.key(NamedKey::Escape)),
        |stage| stage.mouse(PointerAction::Cancel, 10.0, 30.0),
        |stage| stage.input(Input::WindowShown(false)),
        |stage| stage.input(Input::WindowFocus(false)),
        |stage| {
            let node = stage.node("c");
            stage.scene.set_carry(node, 0);
            stage.check();
        },
        |stage| {
            stage.remove("c");
            stage.check();
        },
    ];
    for (at, cancel) in cancels.into_iter().enumerate() {
        let mut stage = board();
        stage.input(Input::WindowFocus(true));
        stage.down(10.0, 10.0);
        stage.moved(10.0, 30.0);
        assert_eq!(carried(&stage), "c", "{at}");
        stage.host.take();
        cancel(&mut stage);
        assert_eq!(
            (carried(&stage), targeted(&stage)),
            (String::new(), String::new()),
            "{at}"
        );
        stage.up(10.0, 30.0);
        rest(&mut stage);
        let drops = stage.log().into_iter().filter(|line| line.contains("drop"));
        assert_eq!(drops.count(), 0, "{at}");
        let d = stage.at(stage.node("d"))[1];
        assert_eq!(d, if at == 5 { 0.0 } else { 20.0 }, "{at}");
    }
}

#[test]
fn only_what_takes_it() {
    let song = block(100.0, 20.0, RED).carry(SONG);
    let deck = block(100.0, 100.0, RED).takes(SONG, 0);
    let inner = deck.with([block(50.0, 50.0, RED).takes(TASK, 0)]);
    let from = column().size(100.0, 100.0).with([song]);
    let mut stage = Stage::new(row().with([from, inner]));
    stage.on_event(|_, _, _, _| {});
    // The innermost one takes something else, so the one around it gets it.
    stage.down(10.0, 10.0);
    stage.moved(110.0, 10.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "d"));
    // A picture of it stays in its place.
    rest(&mut stage);
    stage.up(110.0, 10.0);
    assert_eq!(stage.log(), ["d drop c before the end"]);
    rest(&mut stage);
    assert_eq!(stage.at(stage.node("c")), [0.0, 0.0, 100.0, 20.0]);
}

#[test]
fn the_pointer_is_on_what_has_arrived() {
    let mut stage = board();
    stage.down(10.0, 10.0);
    stage.moved(10.0, 30.0);
    stage.up(10.0, 30.0);
    rest(&mut stage);
    assert_eq!(inside(&stage, "b"), "dce");
    let hovered = stage.those(Interaction::Hovered);
    assert!(hovered.contains('c'), "{hovered}");
}

#[test]
fn a_picture_beside_its_container() {
    let song = block(50.0, 20.0, RED).carry(SONG);
    let from = column()
        .size(50.0, 50.0)
        .with([song.f(PropId::OffsetX, 100.0)]);
    let mut stage = Stage::new(row().with([from]));
    stage.on_event(|_, _, _, _| {});
    stage.down(110.0, 10.0);
    stage.moved(110.0, 100.0);
    assert_eq!(carried(&stage), "c");
    stage.check();
    stage.moved(110.0, 25.0);
    stage.check();
    stage.up(110.0, 25.0);
    rest(&mut stage);
}

#[test]
fn a_layer_goes_with_the_pointer() {
    let half = 0xff00_0080;
    let layer = view(NodeKind::Layer).size(60.0, 40.0).fill(half);
    let mut stage = Stage::new(column().with([layer.carry(SONG)]));
    let layer = stage.node("b");
    let [x, y, ..] = stage.at(layer);
    let at = |stage: &Stage, y: f32| stage.pixels.get(x as i32 + 25, y as i32);
    let color = at(&stage, y + 5.0);
    stage.down(x + 5.0, y + 5.0);
    stage.moved(x + 25.0, y - 95.0);
    stage.check();
    assert_eq!(carried(&stage), "b");
    assert_eq!(stage.at(layer)[..2], [x + 20.0, y - 100.0]);
    // It is there once, and not where it was.
    assert_eq!(at(&stage, y - 95.0), color);
    assert_ne!(at(&stage, y + 5.0), color);
    stage.up(x + 25.0, y - 95.0);
    rest(&mut stage);
    assert_eq!(stage.at(layer)[..2], [x, y]);
}

#[test]
fn what_is_around_it_goes_away() {
    let mut stage = board();
    stage.down(10.0, 10.0);
    stage.moved(210.0, 210.0);
    stage.check();
    let list = stage.node("b");
    stage.scene.remove(list);
    rest(&mut stage);
}

/// What changes in it by itself can be seen in the picture, also while the view itself is outside of the window.
#[test]
fn a_picture_with_a_caret_and_bars() {
    let rows = column().with((0..9).map(|_| block(80.0, 20.0, RED)));
    let scroll = view(NodeKind::Scroll).size(100.0, 60.0).with([rows]);
    let field = view(NodeKind::TextInput).p(PropId::Value, super::super::string("typed"));
    for inside in [field.size(100.0, 60.0), scroll] {
        let from = column().with([inside.carry(SONG)]);
        let mut stage = Stage::new(row().with([from]));
        let node = stage.node("c");
        if stage.scene.kind(node) == Some(NodeKind::TextInput) {
            stage.scene.focus(Some(node), true);
        } else {
            stage.scene.scroll_to(node, Point::new(0.0, 30.0));
        }
        stage.check();
        stage.scene.set_carry(node, SONG);
        stage.finger(1, PointerAction::Down, 50.0, 50.0);
        for _ in 0..4 {
            stage.wait(200.0);
            stage.check();
        }
        stage.finger(1, PointerAction::Move, 1000.0, 1000.0);
        assert_eq!(carried(&stage), "c");
        for _ in 0..30 {
            stage.wait(100.0);
            stage.check();
        }
    }
}

#[test]
fn one_thing_at_a_time() {
    let mut stage = board();
    stage.down(10.0, 10.0);
    stage.moved(10.0, 30.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "b"));
    // A finger rests on another one, and moves.
    stage.finger(1, PointerAction::Down, 110.0, 10.0);
    stage.wait(1000.0);
    stage.check();
    stage.finger(1, PointerAction::Move, 110.0, 40.0);
    assert_eq!((&*carried(&stage), &*targeted(&stage)), ("c", "b"));
    stage.up(10.0, 30.0);
    rest(&mut stage);
    assert_eq!(
        (inside(&stage, "b"), inside(&stage, "f")),
        ("dce".into(), "gh".into())
    );
    assert_eq!(
        (carried(&stage), targeted(&stage)),
        (String::new(), String::new())
    );
}

#[test]
fn fingers_wait_or_use_a_grip() {
    let grip = block(20.0, 20.0, RED).p(PropId::Grip, yes());
    let item = row().size(100.0, 20.0).carry(TASK).on(EventId::LongPress);
    let list = column().size(100.0, 100.0).takes(TASK, TASK);
    let mut stage = Stage::new(list.with([item.with([grip]), block(100.0, 20.0, RED).carry(TASK)]));
    stage.on_event(put_down);
    // Not without one.
    stage.finger(1, PointerAction::Down, 60.0, 10.0);
    stage.finger(1, PointerAction::Move, 60.0, 40.0);
    assert_eq!(carried(&stage), "");
    stage.finger(1, PointerAction::Up, 60.0, 40.0);
    stage.wait(1000.0);
    stage.finger(1, PointerAction::Down, 10.0, 10.0);
    stage.finger(1, PointerAction::Move, 10.0, 30.0);
    assert_eq!(carried(&stage), "b");
    stage.finger(1, PointerAction::Up, 10.0, 30.0);
    assert_eq!(stage.log(), ["a drop b before the end"]);
    assert_eq!(stage.host.loose, 0);
    rest(&mut stage);
    // One that rests picks it up. If it doesn't move then, it was a long press.
    stage.finger(1, PointerAction::Down, 60.0, 30.0);
    stage.wait(600.0);
    stage.check();
    assert_eq!(carried(&stage), "b");
    // It feels that once.
    assert_eq!(stage.host.loose, 1);
    assert_eq!(stage.log(), [""; 0]);
    stage.finger(1, PointerAction::Up, 60.0, 30.0);
    assert_eq!(stage.log(), ["b long_press #1"]);
    rest(&mut stage);
    stage.finger(1, PointerAction::Down, 60.0, 30.0);
    stage.wait(600.0);
    stage.check();
    stage.finger(1, PointerAction::Move, 60.0, 5.0);
    stage.finger(1, PointerAction::Up, 60.0, 5.0);
    assert_eq!(stage.log(), ["a drop b before d"]);
}

#[test]
fn another_view_takes_over() {
    let mut stage = board();
    stage.down(10.0, 30.0);
    stage.moved(110.0, 16.0);
    // The program removes one and makes another.
    let shows = stage.host.shows.clone();
    let style = block(100.0, 20.0, RED);
    stage.on_event(move |scene, node, _, data| {
        if let EventData::Carried(carried) = data {
            scene.remove(carried.from);
            let new = style.build(scene);
            scene.insert(node, new, carried.before);
            shows.set(Some(new));
        }
    });
    rest(&mut stage);
    stage.up(110.0, 16.0);
    let all: Vec<NodeId> = stage.scene.children(stage.node("f")).collect();
    assert_eq!(all.len(), 3);
    // It goes on from where the other one was let go.
    stage.check();
    let [x, y, ..] = stage.at(all[0]);
    assert!((x - 100.0).abs() < 1.0 && y > 1.0, "{x}, {y}");
    rest(&mut stage);
    assert_eq!(stage.at(all[0]), [100.0, 0.0, 100.0, 20.0]);
}

// Random lists.

/// How large an item is, and its color.
type Item = (f32, f32, u32);

struct Kind {
    node: NodeKind,
    gap: f32,
    pad: f32,
}

/// Two lists beside each other, with their nodes and those of their items.
struct Lists {
    world: World,
    lists: Vec<NodeId>,
    items: Vec<Vec<NodeId>>,
}

fn build(kinds: &[Kind], items: &[Vec<Item>], rtl: bool) -> Lists {
    let mut world = World::new(400.0, 300.0);
    world.scene.set_rtl(rtl);
    let around = world.add(row());
    let mut lists = Vec::new();
    let mut made = Vec::new();
    for (kind, items) in kinds.iter().zip(items) {
        let mut spec = view(kind.node).size(200.0, 300.0).takes(TASK, TASK);
        spec = spec
            .f(PropId::Gap, kind.gap)
            .pad(kind.pad)
            .fill(0x2020_20ff);
        if kind.node == NodeKind::Grid {
            let columns = Value::Tracks(Rc::new(Tracks::Count(3)));
            spec = spec.p(PropId::Columns, columns);
        }
        let list = world.add_to(around, spec);
        let item = |(width, height, color): &Item| block(*width, *height, *color).carry(TASK);
        made.push(
            items
                .iter()
                .map(|own| world.add_to(list, item(own)))
                .collect(),
        );
        lists.push(list);
    }
    world.host.event = Some(Box::new(put_down));
    world.check();
    Lists {
        world,
        lists,
        items: made,
    }
}

impl Lists {
    fn mouse(&mut self, action: PointerAction, position: Point) {
        self.world.input(Input::Pointer {
            time: self.world.now,
            action,
            position,
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
    }

    fn rest(&mut self) {
        for _ in 0..3 {
            self.world.now += 2000.0;
            self.world.check();
        }
    }

    fn corner(&self, node: NodeId, rtl: bool) -> Point {
        let [x, y, width, _] = self.world.at(node);
        Point::new(if rtl { x + width } else { x }, y)
    }

    fn drops(&mut self) -> usize {
        let calls = self.world.host.take();
        let drops = calls
            .iter()
            .filter(|call| matches!(call, super::Call::Event(_, EventId::Drop, _)));
        drops.count()
    }

    /// Where all items are painted.
    fn shown(&self, nodes: &[Vec<NodeId>]) -> Vec<Point> {
        let shown = |node: &NodeId| self.world.scene.shown(*node).expect("it is shown").at;
        nodes.iter().flatten().map(shown).collect()
    }
}

fn away(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn carry_one(seed: u64) {
    let r = &mut Random::new(seed + 1);
    let nodes = [
        NodeKind::Column,
        NodeKind::Row,
        NodeKind::Flow,
        NodeKind::Grid,
    ];
    let kinds: Vec<Kind> = (0..2)
        .map(|_| Kind {
            node: nodes[r.below(4) as usize],
            gap: r.below(5) as f32,
            pad: r.below(9) as f32,
        })
        .collect();
    let rtl = r.below(3) == 0;
    let mut color = 0;
    let mut items: Vec<Vec<Item>> = Vec::new();
    for least in [1, 0] {
        let count = least + r.below(5);
        let list = (0..count).map(|_| {
            color += 1;
            let side = |r: &mut Random| 10.0 + r.below(16) as f32;
            (side(r), side(r), 0x4010_20ff_u32.wrapping_mul(color) | 0xff)
        });
        items.push(list.collect());
    }
    let mut lists = build(&kinds, &items, rtl);
    let nodes = lists.items.clone();
    let at = r.below(items[0].len() as u32) as usize;
    let target = r.below(2) as usize;
    let node = nodes[0][at];

    // Where the places are: the corners without it, with one more box at the end.
    let mut others = items.clone();
    let own = others[0].remove(at);
    others[target].push(own);
    let places = build(&kinds, &others, rtl);
    let corners: Vec<Point> = (places.items[target].iter())
        .map(|item| places.corner(*item, rtl))
        .collect();
    let from = lists.corner(node, rtl);
    let [x, y, width, height] = lists.world.at(node);
    let start = Point::new(x + width / 2.0, y + height / 2.0);
    // Exactly to one of them, or anywhere.
    let to = match r.below(2) {
        0 => {
            let corner = corners[r.below(corners.len() as u32) as usize];
            Point::new(start.x + corner.x - from.x, start.y + corner.y - from.y)
        }
        _ => {
            let [x, y, ..] = lists.world.at(lists.lists[target]);
            Point::new(x + r.below(200) as f32 + 0.5, y + r.below(300) as f32 + 0.5)
        }
    };
    let [x, y, width, height] = lists.world.at(lists.lists[target]);
    let is_inside = to.x >= x && to.x < x + width && to.y >= y && to.y < y + height;
    if !is_inside || away(to, start) <= 3.0 {
        return;
    }
    let corner = Point::new(from.x + to.x - start.x, from.y + to.y - start.y);
    let nearest = (0..corners.len())
        .min_by(|a, b| away(corners[*a], corner).total_cmp(&away(corners[*b], corner)));
    let place = nearest.expect("there is one at the end");
    let is_home = target == 0 && place == at;

    lists.mouse(PointerAction::Down, start);
    lists.mouse(PointerAction::Move, to);
    let what = format!("seed {seed}: item {at} to place {place} of list {target}");
    assert_eq!(lists.world.scene.carried(), Some(node), "{what}");
    for _ in 0..3 {
        lists.world.check();
    }
    lists.rest();
    let cancels = r.below(4) == 0;

    // How it has to be when the program has done it.
    let mut last = others;
    last[target].pop();
    last[target].insert(place, own);
    let mut order = nodes.clone();
    order[0].remove(at);
    order[target].insert(place, node);
    let wanted = build(&kinds, &last, rtl);
    let goals = wanted.shown(&wanted.items);
    let held = lists.shown(&order);
    for (item, (is, goal)) in order.iter().flatten().zip(held.iter().zip(&goals)) {
        if *item != node {
            assert!(
                away(*is, *goal) < 0.01,
                "{what}: {is:?} makes room, not {goal:?}"
            );
        }
    }

    let (order, goals) = match cancels {
        true => {
            let key = Key {
                named: NamedKey::Escape,
                ..Key::default()
            };
            let time = lists.world.now;
            lists.world.input(Input::Key { time, key });
            let back = build(&kinds, &items, rtl);
            (nodes, back.shown(&back.items))
        }
        false => (order, goals),
    };
    let before = lists.shown(&order);
    lists.mouse(PointerAction::Up, to);
    assert_eq!(lists.drops(), usize::from(!cancels && !is_home), "{what}");
    for (list, wanted) in lists.lists.iter().zip(&order) {
        let children: Vec<NodeId> = lists.world.scene.children(*list).collect();
        assert_eq!(&children, wanted, "{what}");
    }
    // Nothing jumps: all go on from where they were.
    lists.world.check();
    let after = lists.shown(&order);
    for ((was, is), goal) in before.iter().zip(&after).zip(&goals) {
        let most = away(*was, *goal) * 0.5 + 1.0;
        assert!(away(*was, *is) <= most, "{what}: from {was:?} to {is:?}");
    }
    lists.rest();
    for (is, goal) in lists.shown(&order).iter().zip(&goals) {
        assert!(
            away(*is, *goal) < 0.01,
            "{what}: {is:?} at the end, not {goal:?}"
        );
    }
    assert_eq!(lists.world.scene.carried(), None, "{what}");
}

#[test]
fn every_place_can_be_reached() {
    for seed in 0..u64::from(super::random::count(300)) {
        carry_one(seed);
    }
}
