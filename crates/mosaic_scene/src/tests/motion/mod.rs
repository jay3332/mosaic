//! Tests of `motion`, in windows whose pixels are checked in every frame.

mod changes;
mod comings;
mod layers;
mod lists;
mod moments;
mod parts;
mod places;
mod random;
mod scrolls;

use std::rc::Rc;

use mosaic_abi::{PropId, Repeat};

use super::{Spec, World};
use crate::node::Node;
use crate::test_util::Random;
use crate::{Motion, Motions, NodeId, Transition, Value};

const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0x0000_ffff;
const GREEN: u32 = 0x00a0_00ff;

/// The same speed all the time.
fn linear(duration: f32) -> Motion {
    Motion::Curve {
        duration,
        points: [0.0, 0.0, 1.0, 1.0],
        delay: 0.0,
    }
}

fn spring(stiffness: f32, damping: f32) -> Motion {
    Motion::Spring {
        stiffness,
        damping,
        mass: 1.0,
        delay: 0.0,
    }
}

fn motion(motion: Motion) -> Value {
    Value::Motion(Rc::new(motion))
}

/// One motion for every part, or one for each.
fn some_motions(r: &mut Random, some: fn(&mut Random) -> Motion) -> Motions {
    match r.below(3) {
        0 => Motions {
            place: some(r),
            size: some(r),
            color: some(r),
            opacity: some(r),
        },
        _ => some(r).into(),
    }
}

/// Differs in nothing from the normal look yet.
fn way(motion: Motion) -> Transition {
    Transition {
        opacity: 1.0,
        offset_x: 0.0,
        offset_y: 0.0,
        offset_x_part: 0.0,
        offset_y_part: 0.0,
        scale: 1.0,
        rotate: 0.0,
        collapse: false,
        motion: motion.into(),
        delay: 0.0,
        repeats: Repeat::Once,
        with_parent: false,
    }
}

/// Transparent at its far end.
fn fade(duration: f32) -> Transition {
    Transition {
        opacity: 0.0,
        ..way(linear(duration))
    }
}

impl Spec {
    fn animate(self, by: Motion) -> Self {
        self.p(PropId::Animate, motion(by))
    }

    fn enter(self, way: Transition) -> Self {
        self.p(PropId::Enter, Value::Transition(Rc::new(way)))
    }

    fn exit(self, way: Transition) -> Self {
        self.p(PropId::Exit, Value::Transition(Rc::new(way)))
    }

    fn shared(self, name: &str) -> Self {
        self.p(PropId::Shared, super::string(name))
    }
}

impl World {
    /// The node of an id, also if it is leaving.
    fn node(&self, id: NodeId) -> &Node {
        let ix = self.scene.nodes.find_any(id).expect("it is gone");
        &self.scene.nodes[ix]
    }

    /// Its opacity on the screen, by itself.
    fn opacity(&self, id: NodeId) -> f32 {
        let ix = self.scene.nodes.find_any(id).expect("it is gone");
        let geometry = self.scene.geometry();
        geometry.pose(ix, crate::geometry::When::Now).opacity
    }

    /// Its box in the window, also if it is leaving.
    fn seen(&self, id: NodeId) -> [f32; 4] {
        let ix = self.scene.nodes.find_any(id).expect("it is gone");
        let geometry = self.scene.geometry();
        let r = geometry.window_rect(ix, crate::geometry::When::Now);
        [r.x, r.y, r.width, r.height]
    }

    /// A frame, and when `motion` needs the next one. Scroll bars, for example, need some too.
    fn step(&mut self) -> Option<f64> {
        self.check();
        crate::motion::next(&self.scene)
    }

    /// Goes on for as long as the scene asks for frames, and says how long that was.
    fn rest(&mut self) -> f64 {
        let start = self.now;
        for _ in 0..2000 {
            let frame = self.check();
            match frame.next {
                Some(at) => self.now = self.now.max(at - 16.0),
                None => {
                    assert!(self.scene.is_at_rest(), "it forgot something");
                    return self.now - start;
                }
            }
        }
        panic!("it never comes to rest");
    }
}

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

fn boxes(a: [f32; 4], b: [f32; 4], by: f32) {
    let same = a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by);
    assert!(same, "{a:?} is not {b:?}");
}
