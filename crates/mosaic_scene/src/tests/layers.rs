//! Layers: where they go, what they cover, and in which order.

use std::rc::Rc;

use mosaic_abi::{Anchor, Extent, Interaction, NodeKind, PropId};
use mosaic_paint::{Image, Pixmap};

use super::{Spec, World, block, column, px, row, view};
use crate::test_util::Random;
use crate::{AssistAction, ImageRef, Input, NodeId, Paint, Picture, Point, Size, Value};

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0x00ff_00ff;
const BLUE: u32 = 0x0000_ffff;

fn layer(anchor: Anchor) -> Spec {
    view(NodeKind::Layer).p(PropId::Anchor, Value::Enum(anchor as u8))
}

fn pixel(world: &World, x: i32, y: i32) -> u32 {
    let [r, g, b, _] = world.pixels.get(x, y).to_le_bytes();
    u32::from_be_bytes([0, r, g, b])
}

/// A window of 200 by 100 with a view at 50, 20 that is 40 by 10 and has a layer.
fn beside(layer: Spec) -> (World, NodeId, NodeId) {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(40.0, 10.0, RED)
            .f(PropId::OffsetX, 50.0)
            .f(PropId::OffsetY, 20.0)
            .slot(PropId::OffsetY, 0)
            .with([layer]),
    );
    world.set(node, 0, Value::F32(20.0));
    world.check();
    let layer = world.child(node, 0);
    (world, node, layer)
}

#[test]
fn next_to_a_view() {
    let cases = [
        (Anchor::Below, [50.0, 34.0]),
        (Anchor::BelowEnd, [70.0, 34.0]),
        (Anchor::BelowCenter, [60.0, 34.0]),
        // There is no room above, so it is below too.
        (Anchor::Above, [50.0, 34.0]),
        (Anchor::After, [94.0, 20.0]),
        (Anchor::Before, [26.0, 20.0]),
    ];
    for (anchor, [x, y]) in cases {
        let spec = layer(anchor)
            .f(PropId::Gap, 4.0)
            .with([block(20.0, 30.0, BLUE)]);
        let (mut world, node, layer) = beside(spec);
        assert_eq!(world.at(layer), [x, y, 20.0, 30.0], "{anchor:?}");
        assert_eq!(pixel(&world, x as i32 + 1, y as i32 + 1), 0x0000ff);
        // Near the bottom edge it is the other way around. A layer beside a view stays in the window.
        world.set(node, 0, Value::F32(80.0));
        world.check();
        let y = match anchor {
            Anchor::After | Anchor::Before => 70.0,
            _ => 46.0,
        };
        assert_eq!(world.at(layer), [x, y, 20.0, 30.0], "{anchor:?}");
        // It takes no part in the size of the view it is in.
        assert_eq!(world.at(node), [50.0, 80.0, 40.0, 10.0]);
    }
}

#[test]
fn in_the_window() {
    let cases = [
        (Anchor::Window, [90.0, 35.0]),
        (Anchor::WindowTop, [90.0, 8.0]),
        (Anchor::WindowBottom, [90.0, 62.0]),
        (Anchor::WindowStart, [8.0, 35.0]),
        (Anchor::WindowEnd, [172.0, 35.0]),
        (Anchor::WindowBottomEnd, [172.0, 62.0]),
        (Anchor::WindowTopEnd, [172.0, 8.0]),
        (Anchor::WindowTopStart, [8.0, 8.0]),
        (Anchor::WindowBottomStart, [8.0, 62.0]),
    ];
    for (anchor, [x, y]) in cases {
        let spec = layer(anchor)
            .f(PropId::Gap, 8.0)
            .with([block(20.0, 30.0, BLUE)]);
        let (mut world, _, layer) = beside(spec);
        assert_eq!(world.at(layer), [x, y, 20.0, 30.0], "{anchor:?}");
        // Start and end change sides, and the insets of the window stay free.
        world.scene.set_rtl(true);
        world.check();
        assert_eq!(world.at(layer), [180.0 - x, y, 20.0, 30.0], "{anchor:?}");
        world.scene.set_rtl(false);
        world.input(Input::Resize {
            size: Size::new(230.0, 100.0),
            scale: 1.0,
            insets: [0.0, 0.0, 0.0, 30.0],
        });
        world.check();
        assert_eq!(world.at(layer), [x + 30.0, y, 20.0, 30.0], "{anchor:?}");
    }
}

/// Under the clock of a phone is the background of the window, and nothing of the program.
#[test]
fn covered_edges_stay_free() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(block(40.0, 10.0, RED).fill(RED));
    world.check();
    let covered = |world: &mut World, insets| {
        let size = Size::new(200.0, 100.0);
        world.input(Input::Resize {
            size,
            scale: 1.0,
            insets,
        });
        world.check();
        world.at(node)
    };
    let free = covered(&mut world, [0.0; 4]);
    let [x, y, width, height] = covered(&mut world, [30.0, 5.0, 20.0, 10.0]);
    assert_eq!([x, y], [free[0] + 10.0, free[1] + 30.0]);
    assert!(width <= 185.0 && height <= 50.0, "{width} {height}");
    world.scene.set_rtl(true);
    let [x, _, width, _] = covered(&mut world, [30.0, 5.0, 20.0, 10.0]);
    assert!((x + width - 195.0).abs() < 0.01, "{x} {width}");
    world.scene.set_rtl(false);
    assert_eq!(covered(&mut world, [0.0; 4]), free);
}

#[test]
fn at_the_pointer_where_it_was() {
    let mut world = World::new(200.0, 100.0);
    world.point_at(120.0, 10.0);
    let node = world.add(layer(Anchor::Pointer).with([block(20.0, 30.0, BLUE)]));
    world.check();
    let [x, y, ..] = world.at(node);
    assert!(
        (120.0..130.0).contains(&x) && (10.0..20.0).contains(&y),
        "{x} {y}"
    );
    world.point_at(10.0, 10.0);
    world.check();
    assert_eq!(world.at(node)[..2], [x, y]);
}

#[test]
fn percentages_are_of_the_parent_or_the_window() {
    let half = |spec: Spec| spec.p(PropId::Width, Value::Extent(Extent::Ratio(0.5)));
    let (mut world, node, popup) = beside(
        half(layer(Anchor::Below))
            .fill(BLUE)
            .with([block(5.0, 5.0, RED)]),
    );
    assert_eq!(world.at(popup)[2], 20.0);
    // Its size follows the view it is in.
    let wide = world.scene.define_style(block(90.0, 10.0, RED).style);
    world.scene.add_layer(node, wide);
    world.check();
    assert_eq!(world.at(popup)[2], 45.0);
    let (mut world, _, popup) = beside(half(layer(Anchor::Window)).f(PropId::Gap, 10.0).fill(BLUE));
    assert_eq!(world.at(popup)[2], 90.0);
    world.resize(100.0, 100.0, 1.0);
    world.check();
    assert_eq!(world.at(popup)[2], 40.0);
}

#[test]
fn larger_than_the_window() {
    // A dialog gets no larger than the window without its gaps; what is inside can scroll.
    let spec = layer(Anchor::Window)
        .f(PropId::Gap, 10.0)
        .with([view(NodeKind::Scroll)
            .f(PropId::MinHeight, 0.0)
            .with([block(30.0, 500.0, BLUE)])]);
    let (mut world, _, layer) = beside(spec);
    assert_eq!(world.at(layer), [85.0, 10.0, 30.0, 80.0]);
    world.resize(200.0, 300.0, 1.0);
    world.check();
    assert_eq!(world.at(layer), [85.0, 10.0, 30.0, 280.0]);
}

#[test]
fn follows_what_it_is_attached_to() {
    let mut world = World::new(200.0, 100.0);
    let scroll = world.add(view(NodeKind::Scroll).size(100.0, 50.0).with([
        block(20.0, 30.0, RED),
        block(20.0, 10.0, GREEN).with([layer(Anchor::Below).with([block(30.0, 10.0, BLUE)])]),
        block(20.0, 100.0, RED),
    ]));
    let layer = world.child(world.child(scroll, 1), 0);
    world.check();
    assert_eq!(world.at(layer)[..2], [0.0, 40.0]);
    world.scene.scroll_to(scroll, Point::new(0.0, 25.0));
    world.check();
    assert_eq!(world.at(layer)[..2], [0.0, 15.0]);
    // A view with an exact place moves it when something around it moves, too.
    let moved = world
        .scene
        .define_style(column().f(PropId::OffsetX, 13.0).style);
    world.scene.add_layer(scroll, moved);
    world.check();
    assert_eq!(world.at(layer)[..2], [13.0, 15.0]);
    assert_eq!(pixel(&world, 15, 17), 0x0000ff);
}

#[test]
fn above_everything_in_the_order_they_came() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(column().with([
        view(NodeKind::Layer).with([block(60.0, 60.0, BLUE)]),
        block(200.0, 100.0, RED).p(PropId::Z, Value::I32(100)),
    ]));
    world.check();
    assert_eq!(pixel(&world, 100, 50), 0x0000ff);
    // Later layers cover earlier ones, wherever they are in the tree.
    let second = world.scene.nodes.len();
    let green = layer(Anchor::Window)
        .with([block(40.0, 40.0, GREEN)])
        .build(&mut world.scene);
    world.scene.insert(node, green, Some(world.child(node, 0)));
    assert!(world.scene.nodes.len() > second);
    world.check();
    assert_eq!(
        [pixel(&world, 100, 50), pixel(&world, 75, 50)],
        [0x00ff00, 0x0000ff]
    );
    // Moving a view with a layer doesn't bring the layer to the front.
    let blue = world.child(node, 1);
    world.scene.insert(world.scene.root(), blue, None);
    world.check();
    assert_eq!(pixel(&world, 100, 50), 0x00ff00);
    // Unless it is inside the other now.
    world.scene.insert(green, blue, None);
    world.check();
    assert_eq!(pixel(&world, 100, 50), 0x0000ff);
}

/// A layer as the test below knows it.
struct Known {
    node: NodeId,
    z: i32,
    around: Option<usize>,
    /// When it came into its parent.
    put: u32,
    /// Larger for those that came later into the window.
    came: u32,
}

/// One that is behind the layer around it counts as new, and so do those inside.
fn bring_forward(all: &mut [Known], at: usize, last: &mut u32) {
    if all[at].around.is_some_and(|a| all[a].came > all[at].came) {
        *last += 1;
        all[at].came = *last;
    }
    let inside = |&i: &usize| all[i].around == Some(at);
    let mut inside: Vec<usize> = (0..all.len()).filter(inside).collect();
    inside.sort_by_key(|&i| all[i].put);
    for at in inside {
        bring_forward(all, at, last);
    }
}

/// By `z`, one inside of another at least with the `z` of that, and equal ones as they came.
#[test]
fn many_layers_are_in_order() {
    let mut world = World::new(200.0, 100.0);
    let root = world.scene.root();
    let mut random = Random::new(7);
    let mut all: Vec<Known> = Vec::new();
    let mut last = 0;
    for turn in 0..500 {
        let z = random.below(5) as i32 - 2;
        let count = all.len() as u32;
        let around = random.below(2 * count + 1).checked_sub(count + 1);
        let around = around.map(|at| at as usize);
        let into = around.map_or(root, |at| all[at].node);
        let at = random.below(30) as usize;
        let mut inside_of = around;
        while let Some(outer) = inside_of.filter(|&outer| outer != at) {
            inside_of = all[outer].around;
        }
        if at >= all.len() {
            let color = random.next() | 0xff;
            let size = 10.0 + random.below(80) as f32;
            let node = layer(Anchor::Window)
                .slot(PropId::Z, 0)
                .with([block(100.0 - size, size, color)])
                .build(&mut world.scene);
            world.set(node, 0, Value::I32(z));
            world.scene.insert(into, node, None);
            last += 1;
            all.push(Known {
                node,
                z,
                around,
                put: turn,
                came: last,
            });
        } else if random.below(2) == 0 {
            world.set(all[at].node, 0, Value::I32(z));
            all[at].z = z;
        } else if inside_of.is_none() && all[at].around != around {
            world.scene.insert(into, all[at].node, None);
            all[at].around = around;
            all[at].put = turn;
            bring_forward(&mut all, at, &mut last);
        }
        if random.below(2) == 0 {
            continue;
        }
        world.check();
        let place = |known: &Known| {
            let mut z = known.z;
            let mut around = known.around;
            while let Some(at) = around {
                z = z.max(all[at].z);
                around = all[at].around;
            }
            (z, known.came)
        };
        let mut wanted: Vec<&Known> = all.iter().collect();
        wanted.sort_by_key(|known| place(known));
        let wanted: Vec<NodeId> = wanted.iter().map(|known| known.node).collect();
        assert_eq!(world.scene.open_layers().collect::<Vec<_>>(), wanted);
    }
    assert!(last > 40, "only {last} times something came");
}

#[test]
fn modal_layers_keep_the_pointer_from_what_is_behind() {
    let mut world = World::new(200.0, 100.0);
    let behind = world.add(block(200.0, 40.0, RED));
    let node = world.add(
        layer(Anchor::Window)
            .slot(PropId::Modal, 0)
            .p(PropId::Scrim, Value::Color(0x0000_0080))
            .with([block(20.0, 20.0, BLUE)]),
    );
    world.check();
    // The scrim is only for modal layers.
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
    world.point_at(5.0, 5.0);
    assert!(world.scene.is(behind, Interaction::Hovered));
    world.set(node, 0, Value::Bool(true));
    world.check();
    assert_eq!(pixel(&world, 5, 90), 0x7f7f7f);
    assert_eq!(pixel(&world, 100, 50), 0x0000ff);
    assert!(!world.scene.is(behind, Interaction::Hovered));
    assert!(world.scene.is(node, Interaction::Hovered));
    world.scene.remove(node);
    world.check();
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
    assert!(world.scene.is(behind, Interaction::Hovered));
}

#[test]
fn a_picture_in_front_of_the_window_changes() {
    let mut world = World::new(200.0, 100.0);
    let scrim = Paint::Picture(ImageRef(7));
    world.add(
        layer(Anchor::Window)
            .p(PropId::Modal, Value::Bool(true))
            .p(PropId::Scrim, Value::Paint(Rc::new(scrim)))
            .with([block(20.0, 20.0, BLUE)]),
    );
    world.check();
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
    let mut red = Pixmap::new(2, 2);
    red.pixels_mut().fill(u32::from_ne_bytes([255, 0, 0, 255]));
    let picture = Picture::new(Image::new(red));
    world.scene.set_image(ImageRef(7), Some(picture));
    world.check();
    assert_eq!(pixel(&world, 5, 90), 0xff0000);
    world.scene.set_image(ImageRef(7), None);
    world.check();
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
}

#[test]
fn hints_show_for_the_innermost_view_at_the_pointer() {
    let hint = |c: u32| {
        layer(Anchor::Below)
            .p(PropId::HoverOnly, Value::Bool(true))
            .with([block(10.0, 10.0, c)])
    };
    let mut world = World::new(200.0, 100.0);
    let outer = world.add(
        column().size(100.0, 50.0).with([
            hint(RED),
            block(20.0, 20.0, 0xff)
                .p(PropId::Focusable, Value::Bool(true))
                .with([hint(BLUE)]),
        ]),
    );
    // They come after a while.
    let rest = |world: &mut World| {
        world.check();
        world.now += 400.0;
        world.check();
    };
    world.check();
    let first = world.child(outer, 0);
    let second = world.child(world.child(outer, 1), 0);
    let shown = |world: &World| [first, second].map(|n| world.scene.rect(n).is_some());
    assert_eq!(shown(&world), [false, false]);
    world.point_at(50.0, 10.0);
    rest(&mut world);
    assert_eq!(shown(&world), [true, false]);
    assert_eq!(pixel(&world, 5, 55), 0xff0000);
    world.point_at(5.0, 5.0);
    rest(&mut world);
    assert_eq!(shown(&world), [false, true]);
    // The pointer can go onto it, and what is behind it hears of the pointer all the same.
    world.point_at(5.0, 25.0);
    rest(&mut world);
    assert_eq!(shown(&world), [false, true]);
    assert!(world.scene.is(outer, Interaction::Hovered));
    assert!(!world.scene.is(world.child(outer, 1), Interaction::Hovered));
    world.point_at(15.0, 25.0);
    rest(&mut world);
    assert_eq!(shown(&world), [true, false]);
    world.point_at(150.0, 5.0);
    world.check();
    assert_eq!(shown(&world), [false, false]);
    let focus = Input::Assist {
        node: world.child(outer, 1).to_u64(),
        action: AssistAction::Focus,
    };
    world.input(focus);
    world.check();
    assert_eq!(shown(&world), [false, true]);
}

#[test]
fn takes_no_place_among_its_siblings() {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        row()
            .p(PropId::Width, Value::Extent(Extent::Hug))
            .f(PropId::Gap, 10.0)
            .with([
                block(20.0, 20.0, RED),
                layer(Anchor::Window).with([block(50.0, 50.0, BLUE)]),
                block(20.0, 20.0, RED).p(PropId::Width, px(30.0)),
            ]),
    );
    world.check();
    assert_eq!(world.at(node)[2..], [60.0, 20.0]);
    assert_eq!(world.at(world.child(node, 2))[0], 30.0);
}

/// A layer in something that isn't shown isn't shown either, and doesn't keep the pointer.
#[test]
fn nothing_is_open_inside_what_is_closed() {
    let mut world = World::new(200.0, 100.0);
    let inner = layer(Anchor::Window)
        .p(PropId::Modal, Value::Bool(true))
        .p(PropId::Scrim, Value::Color(0x0000_0080))
        .with([block(20.0, 20.0, BLUE)]);
    let hint = layer(Anchor::Below)
        .p(PropId::HoverOnly, Value::Bool(true))
        .with([block(10.0, 10.0, GREEN).with([inner])]);
    let focusable = block(50.0, 20.0, RED).p(PropId::Focusable, Value::Bool(true));
    let views = [focusable.with([hint]), block(50.0, 20.0, RED)];
    let row = world.add(row().with(views));
    let [with_hint, other] = [0, 1].map(|n| world.child(row, n));
    let hint = world.child(with_hint, 0);
    let inner = world.child(world.child(hint, 0), 0);
    world.point_at(75.0, 10.0);
    world.check();
    assert!(world.scene.is(other, Interaction::Hovered));
    assert_eq!(world.scene.rect(inner), None);
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
    // It opens and closes with what is around it.
    let focus = Input::Assist {
        node: with_hint.to_u64(),
        action: AssistAction::Focus,
    };
    world.input(focus);
    world.check();
    assert_eq!(world.at(inner), [90.0, 40.0, 20.0, 20.0]);
    assert_eq!(pixel(&world, 5, 90), 0x7f7f7f);
    // It would close itself if the pointer could be on it.
    world.point_at(100.0, 50.0);
    world.check();
    assert!(world.scene.is(world.scene.root(), Interaction::Hovered));
    world.scene.focus(None, false);
    world.check();
    assert_eq!(world.scene.rect(inner), None);
    assert_eq!(pixel(&world, 5, 90), 0xffffff);
}
