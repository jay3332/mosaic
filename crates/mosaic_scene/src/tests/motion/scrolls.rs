//! Scrolls that go on by themselves.

use mosaic_abi::NodeKind;

use super::super::{World, block, column, view};
use super::{BLUE, RED, near};
use crate::test_util::Random;
use crate::{NodeId, Point, System, motion};

/// A scroll, 100 px high, with 1000 px in it.
fn world(system: System) -> (World, NodeId, u32) {
    let mut world = World::new(100.0, 100.0);
    world.scene.set_system(system);
    let lines = (0..20).map(|n| block(100.0, 50.0, if n % 2 == 0 { RED } else { BLUE }));
    let node = view(NodeKind::Scroll).size(100.0, 100.0);
    let node = world.add(node.with([column().with(lines)]));
    world.check();
    let ix = world.scene.nodes.find(node).expect("there");
    (world, node, ix)
}

/// Offset and pull.
fn place(world: &World, ix: u32) -> (f32, f32) {
    let scroll = world.scene.nodes[ix].scroll().expect("a scroll");
    (scroll.offset.y, scroll.pull.y)
}

fn down(v: f32) -> Point {
    Point::new(0.0, v)
}

#[test]
fn slowing_down() {
    let (mut world, _, ix) = world(System::Apple);
    motion::fling(&mut world.scene, ix, down(1000.0));
    let start = world.now;
    // Slower and slower by 0.2 % per ms: what `UIScrollView` does.
    let k = -1000.0 * 0.998f64.ln();
    let goal = 1000.0 / k;
    near(motion::aim(&world.scene, ix).y, goal as f32, 1e-3);
    while world.step().is_some() {
        let t = (world.now - start) / 1000.0;
        near(
            place(&world, ix).0,
            (goal * (1.0 - (-k * t).exp())) as f32,
            1e-3,
        );
        assert_eq!(place(&world, ix).1, 0.0);
    }
    near(place(&world, ix).0, goal as f32, 1e-3);
    assert!(world.scene.is_at_rest());
    let took = world.now - start;
    assert!((3500.0..3600.0).contains(&took), "{took}");
}

/// Input doesn't come with frames, and the last one may be long ago.
#[test]
fn starting_after_a_pause() {
    for system in [System::Apple, System::Other] {
        let (mut world, _, ix) = world(system);
        world.now += 5000.0;
        motion::fling(&mut world.scene, ix, down(1000.0));
        world.step();
        let first = place(&world, ix).0;
        assert!((12.0..17.0).contains(&first), "{first}");
        world.step();
        let second = place(&world, ix).0 - first;
        assert!((12.0..first).contains(&second), "{second}");
        while world.step().is_some() {}
        let before = place(&world, ix).0;
        world.now += 5000.0;
        motion::glide(&mut world.scene, ix, down(before + 100.0));
        world.step();
        let after = place(&world, ix).0 - before;
        assert!((1.0..20.0).contains(&after), "{after}");
    }
}

#[test]
fn slowing_down_elsewhere() {
    let (mut world, _, ix) = world(System::Other);
    motion::fling(&mut world.scene, ix, down(1000.0));
    let start = world.now;
    // What Flutter's `ClampingScrollSimulation` says for the same speed.
    let power = 0.78f64.ln() / 0.9f64.ln();
    let reference: f64 = 0.015 * 9.80665 * 39.37 * 160.0 * 0.84 / 0.35;
    let seconds = (1000.0 / reference).powf(1.0 / (power - 1.0)) * power * 0.35;
    let far = 1000.0 * seconds / power;
    near(motion::aim(&world.scene, ix).y, far as f32, 0.01);
    while world.step().is_some() {
        let t = (world.now - start) / 1000.0 / seconds;
        let at = far * (1.0 - (1.0 - t.min(1.0)).powf(power));
        near(place(&world, ix).0, at as f32, 0.01);
    }
    assert!(world.now - start <= seconds * 1000.0 + 16.0);
    near(place(&world, ix).0, far as f32, 0.01);
}

/// Beyond the end and back, as fast as it was when it came there.
#[test]
fn bouncing() {
    let (mut world, _, ix) = world(System::Apple);
    motion::fling(&mut world.scene, ix, down(4000.0));
    let start = world.now;
    let k = -1000.0 * 0.998f64.ln();
    let goal = 4000.0 / k;
    let hit = -(1.0 - 900.0 / goal).ln() / k;
    let speed = 4000.0 * (-k * hit).exp();
    let w = 2.0 * std::f64::consts::PI / 0.575;
    let mut most = 0.0f32;
    while world.step().is_some() {
        let t = (world.now - start) / 1000.0 - hit;
        let (offset, pull) = place(&world, ix);
        if t < 0.0 {
            assert_eq!(pull, 0.0);
        } else {
            // A critically damped spring that starts at its place.
            assert_eq!(offset, 900.0);
            near(pull, (speed * t * (-w * t).exp()) as f32, 0.01);
        }
        most = most.max(pull);
    }
    assert!(most > 30.0, "{most}");
    assert_eq!(place(&world, ix), (900.0, 0.0));
    assert!(world.scene.is_at_rest());
}

/// Whoever takes hold of it when hardly anything is left of the way back doesn't let it go again.
#[test]
fn held_when_it_is_almost_back() {
    let (mut world, _, ix) = world(System::Apple);
    motion::fling(&mut world.scene, ix, down(4000.0));
    let mut most = 0.0f32;
    loop {
        world.step().expect("it is still on its way");
        let (_, pull) = place(&world, ix);
        most = most.max(pull);
        if most > 30.0 && pull < 1.0 {
            assert!(pull > 0.1, "{pull}");
            break;
        }
    }
    assert!(!motion::hold(&mut world.scene, ix));
    assert_eq!(place(&world, ix), (900.0, 0.0));
    world.check();
    assert!(world.scene.is_at_rest());
}

#[test]
fn stopping_at_the_end() {
    let (mut world, _, ix) = world(System::Other);
    motion::fling(&mut world.scene, ix, down(9000.0));
    let mut before = 0.0;
    while world.step().is_some() {
        let (offset, pull) = place(&world, ix);
        assert_eq!(pull, 0.0);
        assert!(offset >= before);
        before = offset;
    }
    assert_eq!(place(&world, ix), (900.0, 0.0));
    // There is nothing further.
    motion::fling(&mut world.scene, ix, down(500.0));
    world.check();
    assert_eq!(world.step(), None);
    assert_eq!(place(&world, ix), (900.0, 0.0));
}

#[test]
fn letting_go_beyond_the_end() {
    for system in [System::Apple, System::Other] {
        let (mut world, _, ix) = world(system);
        world.scene.set_pull(ix, down(-40.0));
        motion::fling(&mut world.scene, ix, down(0.0));
        let start = world.now;
        let w = 2.0 * std::f64::consts::PI / 0.575;
        while world.step().is_some() {
            let t = (world.now - start) / 1000.0;
            let (offset, pull) = place(&world, ix);
            assert_eq!(offset, 0.0);
            near(pull, (-40.0 * (1.0 + w * t) * (-w * t).exp()) as f32, 0.01);
        }
        assert_eq!(place(&world, ix), (0.0, 0.0));
        // Thrown back into the content, it goes on there.
        world.scene.set_pull(ix, down(-20.0));
        motion::fling(&mut world.scene, ix, down(2000.0));
        while world.step().is_some() {}
        let (offset, pull) = place(&world, ix);
        assert!(offset > 100.0 && pull == 0.0, "{offset}");
    }
}

#[test]
fn going_somewhere() {
    let (mut world, _, ix) = world(System::Other);
    motion::glide(&mut world.scene, ix, down(300.0));
    assert_eq!(motion::aim(&world.scene, ix), down(300.0));
    let mut before = 0.0;
    for _ in 0..5 {
        world.check();
        let now = place(&world, ix).0;
        assert!(now > before && now < 300.0);
        before = now;
    }
    // Further, without stopping in between.
    let speed = before;
    motion::glide(&mut world.scene, ix, down(500.0));
    world.check();
    let now = place(&world, ix).0;
    assert!(now - before > speed / 10.0, "{before} {now}");
    while world.step().is_some() {}
    assert_eq!(place(&world, ix), (500.0, 0.0));
    // To where it is.
    motion::glide(&mut world.scene, ix, down(500.0));
    assert_eq!(world.step(), None);
}

#[test]
fn taking_hold() {
    let (mut world, node, ix) = world(System::Apple);
    assert!(!motion::hold(&mut world.scene, ix));
    motion::fling(&mut world.scene, ix, down(1000.0));
    world.check();
    world.check();
    let at = place(&world, ix);
    assert!(motion::hold(&mut world.scene, ix));
    assert_eq!(world.step(), None);
    assert_eq!(place(&world, ix), at);
    // The program's own scrolling stops it too.
    motion::fling(&mut world.scene, ix, down(1000.0));
    world.check();
    world.scene.scroll_to(node, down(10.0));
    assert_eq!(world.step(), None);
    assert_eq!(place(&world, ix), (10.0, 0.0));
}

/// A wheel that moves back while a scroll is on its way back from beyond the end.
#[test]
fn pushing() {
    let (mut world, _, ix) = world(System::Apple);
    world.scene.set_pull(ix, down(-40.0));
    motion::fling(&mut world.scene, ix, down(0.0));
    world.check();
    let pull = place(&world, ix).1;
    motion::push(&mut world.scene, ix, down(5.0));
    near(place(&world, ix).1, pull + 5.0, 1e-3);
    motion::push(&mut world.scene, ix, down(100.0));
    assert_eq!(place(&world, ix), (100.0 + pull + 5.0, 0.0));
    assert_eq!(world.step(), None);
}

/// Content that gets longer or shorter while a scroll moves never makes it jump.
#[test]
fn moving_ends() {
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let r = &mut random;
        let system = [System::Apple, System::Other][seed as usize % 2];
        let (mut world, node, ix) = world(system);
        let list = world.child(node, 0);
        let mut added = Vec::new();
        for _ in 0..8 {
            let kind = r.below(4);
            match kind {
                0 => motion::glide(&mut world.scene, ix, down(r.below(1200) as f32)),
                1 => {
                    motion::hold(&mut world.scene, ix);
                }
                _ => {
                    let speed = r.below(8000) as f32 - 4000.0;
                    motion::fling(&mut world.scene, ix, down(speed));
                }
            }
            for _ in 0..r.below(60) {
                if r.below(20) == 0 {
                    match added.pop() {
                        Some(last) if r.below(2) == 0 => world.scene.remove(last),
                        _ => added.push(world.add_to(list, block(100.0, 30.0, BLUE))),
                    }
                }
                let before = place(&world, ix);
                let end = |world: &World| {
                    let scroll = world.scene.nodes[ix].scroll().expect("a scroll");
                    scroll.content.height - scroll.viewport.height
                };
                let old_end = end(&world);
                world.frame();
                let shorter = (old_end - end(&world)).max(0.0);
                let after = place(&world, ix);
                let by = (after.0 + after.1) - (before.0 + before.1);
                let fastest = 16.0 * 30.0;
                assert!(
                    by.abs() < fastest + shorter,
                    "seed {seed}: {before:?} to {after:?}"
                );
                assert!(after.0 >= 0.0 && after.0 <= end(&world) + 1e-3);
                // What was added just now is behind it for one more frame, or for as long as someone holds it.
                let last = end(&world).min(old_end);
                assert!(kind == 1 || after.1 <= 0.0 || after.0 >= last - 1e-2);
            }
        }
        // Someone may still hold it.
        let before = place(&world, ix);
        motion::fling(&mut world.scene, ix, down(0.0));
        world.frame();
        let after = place(&world, ix);
        assert!(((after.0 + after.1) - (before.0 + before.1)).abs() < 30.0);
        while world.step().is_some() {}
        assert_eq!(world.step(), None, "seed {seed}");
        assert_eq!(place(&world, ix).1, 0.0, "seed {seed}");
        assert!(world.scene.is_at_rest(), "seed {seed}");
    }
}

#[test]
fn reduced_motion() {
    let (mut world, _, ix) = world(System::Apple);
    motion::fling(&mut world.scene, ix, down(1000.0));
    world.check();
    world.scene.set_reduced_motion(true);
    assert_eq!(world.step(), None);
    let at = place(&world, ix).0;
    near(at, 499.5, 0.1);
    motion::glide(&mut world.scene, ix, down(20.0));
    assert_eq!(place(&world, ix), (20.0, 0.0));
    motion::fling(&mut world.scene, ix, down(1000.0));
    assert_eq!(world.step(), None);
    assert_eq!(place(&world, ix), (20.0, 0.0));
}

/// What moves when motion stops taking time is where it was going at once.
#[test]
fn nothing_moves_from_now_on() {
    let (mut world, _, ix) = world(System::Other);
    motion::fling(&mut world.scene, ix, down(1000.0));
    world.check();
    let goal = motion::aim(&world.scene, ix).y;
    assert!(place(&world, ix).0 < goal);
    world.scene.set_still(true);
    world.check();
    near(place(&world, ix).0, goal, 0.01);
    assert!(world.scene.kept_motions().is_empty());
}
