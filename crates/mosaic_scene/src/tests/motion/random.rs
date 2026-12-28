//! Random programs whose views move, next to the same ones without motion. Every frame has to paint exactly what
//! changed, and once everything rests, both have to look the same.

use mosaic_abi::{Extent, NodeKind, PropId, Repeat};

use super::super::{World, difference, px, save, view};
use super::{BLUE, GREEN, RED, some_motions};
use crate::test_util::Random;
use crate::{Motion, NodeId, Point, Scene, Shown, System, Transition, Value};

/// Properties that change, with the number of their slot.
const SLOTS: [PropId; 16] = [
    PropId::Width,
    PropId::Height,
    PropId::Background,
    PropId::Opacity,
    PropId::OffsetX,
    PropId::OffsetY,
    PropId::OffsetXPart,
    PropId::OffsetYPart,
    PropId::Scale,
    PropId::PadTop,
    PropId::PadStart,
    PropId::Gap,
    PropId::RadiusTopStart,
    PropId::Color,
    PropId::Animate,
    PropId::Text,
];

fn pick<T: Clone>(r: &mut Random, from: &[T]) -> T {
    from[r.below(from.len() as u32) as usize].clone()
}

fn some_motion(r: &mut Random) -> Motion {
    let delay = if r.below(4) == 0 { 50.0 } else { 0.0 };
    match r.below(6) {
        0 => Motion::Instant,
        5 => Motion::Steps {
            count: r.below(8),
            duration: 40.0 + r.below(200) as f32,
            delay,
        },
        1 | 2 => Motion::Curve {
            duration: 40.0 + r.below(200) as f32,
            points: pick(
                r,
                &[
                    [0.0, 0.0, 1.0, 1.0],
                    [0.4, 0.0, 0.2, 1.0],
                    [0.3, -0.4, 0.5, 1.6],
                ],
            ),
            delay,
        },
        _ => Motion::Spring {
            stiffness: 100.0 + r.below(800) as f32,
            damping: 10.0 + r.below(50) as f32,
            mass: 1.0,
            delay,
        },
    }
}

fn some_transition(r: &mut Random, enter: bool) -> Transition {
    let mut some = |usual: f32, other: &[f32]| {
        if r.below(2) == 0 {
            usual
        } else {
            pick(r, other)
        }
    };
    let opacity = some(1.0, &[0.0, 0.5]);
    let offset_x = some(0.0, &[20.0, -13.5]);
    let offset_y = some(0.0, &[20.0, -13.5]);
    let offset_x_part = some(0.0, &[1.0, -0.5]);
    let offset_y_part = some(0.0, &[-1.0, 0.25]);
    let scale = if r.below(4) == 0 { 0.5 } else { 1.0 };
    Transition {
        opacity,
        offset_x,
        offset_y,
        offset_x_part,
        offset_y_part,
        scale,
        rotate: if r.below(6) == 0 { 30.0 } else { 0.0 },
        collapse: r.below(3) == 0,
        motion: some_motions(r, some_motion),
        delay: if r.below(5) == 0 { 30.0 } else { 0.0 },
        repeats: match r.below(12) {
            0 if enter => Repeat::Forever,
            1 if enter => Repeat::BackAndForth,
            _ => Repeat::Once,
        },
        with_parent: r.below(4) == 0,
    }
}

fn some_value(r: &mut Random, prop: PropId) -> Value {
    if r.below(6) == 0 {
        return Value::Unset;
    }
    match prop {
        PropId::Width | PropId::Height => match r.below(6) {
            0 => Value::Extent(Extent::Fill(1.0)),
            1 => Value::Extent(Extent::Ratio(0.5)),
            2 => Value::Extent(Extent::Auto),
            _ => px(5.0 + r.below(70) as f32),
        },
        PropId::Background => Value::Color(pick(r, &[RED, BLUE, GREEN, 0x00ff_0080, 0])),
        PropId::Color => Value::Color(pick(r, &[RED, BLUE, 0xff])),
        PropId::Opacity => Value::F32(pick(r, &[0.0, 0.25, 0.5, 1.0])),
        PropId::Scale => Value::F32(pick(r, &[1.0, 1.0, 1.5])),
        PropId::OffsetX | PropId::OffsetY => Value::F32(r.below(40) as f32 - 20.0),
        PropId::OffsetXPart | PropId::OffsetYPart => Value::F32(pick(r, &[0.0, 0.0, 0.5, -1.0])),
        PropId::Animate => Value::Motions(some_motions(r, some_motion).into()),
        PropId::Text => super::super::string(pick(r, &["Some words", "x", "Other and more words"])),
        _ => Value::F32(r.below(12) as f32),
    }
}

/// One of two scenes that are told the same things.
struct Twin {
    world: World,
    nodes: Vec<Option<NodeId>>,
}

/// A view in both. Its number in `Twin::nodes` is that of its place here.
struct Kept {
    kind: NodeKind,
    children: Vec<usize>,
    parent: Option<usize>,
    alive: bool,
}

struct Program {
    /// The one that moves, and the one that doesn't.
    twins: [Twin; 2],
    views: Vec<Kept>,
    root: Vec<usize>,
    /// Some views repeat their `enter`.
    repeats: bool,
}

impl Program {
    /// Two windows of the same kind, each prepared by its own function.
    fn new(seed: u64, r: &mut Random, prepare: [fn(&mut Scene); 2]) -> Self {
        let scale = pick(r, &[1.0, 1.0, 1.5]);
        let twins = prepare.map(|prepare| {
            let mut world = World::new(200.0, 200.0);
            world.resize(200.0, 200.0, scale);
            world.scene.set_rtl(seed % 5 == 4);
            world
                .scene
                .set_system([System::Apple, System::Other][seed as usize % 2]);
            prepare(&mut world.scene);
            Twin {
                world,
                nodes: Vec::new(),
            }
        });
        Self {
            twins,
            views: Vec::new(),
            root: Vec::new(),
            repeats: true,
        }
    }

    /// Whether how far something is scrolled decides where a view is.
    fn is_in_scroll(&self, at: usize) -> bool {
        let mut around = std::iter::successors(self.views[at].parent, |at| self.views[*at].parent);
        around.any(|at| self.views[at].kind == NodeKind::Scroll)
    }

    /// In the first window, where a view is without motion has to be where it is in the second one, which has none.
    fn compare_rest(&mut self) -> Result<(), String> {
        // Only with motion can a view go on from another one that was leaving, and then it doesn't repeat its `enter`.
        let repeats = |twin: &Twin, at: usize| {
            let scene = &twin.world.scene;
            let ix = scene.nodes.find(twin.nodes[at].expect("alive"));
            scene.is_repeating(ix.expect("alive"))
        };
        let [moves, still] = &self.twins;
        if (self.alive().into_iter()).any(|at| repeats(moves, at) != repeats(still, at)) {
            return Ok(());
        }
        for at in self.alive() {
            let in_scroll = self.is_in_scroll(at);
            let [moves, still] = &mut self.twins;
            let [node, twin] = [&*moves, &*still].map(|of| of.nodes[at].expect("alive"));
            let world = &mut moves.world;
            let rest = world
                .scene
                .at_rest(&mut world.host, |scene| scene.rect(node));
            let right = still.world.scene.rect(twin);
            let same = match (rest, right) {
                (Some((a, size)), Some((b, of))) => {
                    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
                    let same_place = near(a.x, b.x) && near(a.y, b.y);
                    (in_scroll || same_place)
                        && near(size.width, of.width)
                        && near(size.height, of.height)
                }
                (rest, right) => rest.is_none() == right.is_none(),
            };
            if !same {
                return Err(format!("{at} rests at {rest:?}, not at {right:?}"));
            }
        }
        Ok(())
    }

    fn list(&mut self, of: Option<usize>) -> &mut Vec<usize> {
        match of {
            Some(at) => &mut self.views[at].children,
            None => &mut self.root,
        }
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.views.len())
            .filter(|&n| self.views[n].alive)
            .collect()
    }

    fn add(&mut self, r: &mut Random, parent: Option<usize>, depth: u32) -> usize {
        let kind = pick(
            r,
            &[
                NodeKind::Box,
                NodeKind::Row,
                NodeKind::Column,
                NodeKind::Column,
                NodeKind::Flow,
                NodeKind::Scroll,
                NodeKind::Text,
                NodeKind::Text,
            ],
        );
        let mut spec = SLOTS
            .iter()
            .enumerate()
            .fold(view(kind), |spec, (n, &prop)| spec.slot(prop, n as u8));
        if r.below(2) == 0 {
            let repeats = self.repeats;
            spec = spec.enter(some_transition(r, repeats));
        }
        if r.below(2) == 0 {
            spec = spec.exit(some_transition(r, false));
        }
        if r.below(5) == 0 {
            spec = spec.shared(pick(r, &["a", "b"]));
        }
        if r.below(4) == 0 {
            spec = spec.p(PropId::Clip, Value::Bool(true));
        }
        if r.below(6) == 0 {
            spec = spec.p(PropId::Z, Value::I32(1));
        }
        let values: Vec<Value> = SLOTS.iter().map(|&prop| some_value(r, prop)).collect();
        let at = self.views.len();
        for twin in &mut self.twins {
            let node = spec.build(&mut twin.world.scene);
            for (n, value) in values.iter().enumerate() {
                twin.world.set(node, n as u8, value.clone());
            }
            twin.nodes.push(Some(node));
        }
        self.views.push(Kept {
            kind,
            children: Vec::new(),
            parent,
            alive: true,
        });
        let count = self.list(parent).len() as u32;
        self.put(at, parent, r.below(count + 1) as usize);
        if kind != NodeKind::Text && depth < 2 {
            for _ in 0..r.below(4) {
                self.add(r, Some(at), depth + 1);
            }
        }
        at
    }

    fn put(&mut self, at: usize, parent: Option<usize>, place: usize) {
        let before = self.list(parent).get(place).copied();
        self.list(parent).insert(place, at);
        for twin in &mut self.twins {
            let id = |at: usize| twin.nodes[at].expect("alive");
            let around = parent.map_or(twin.world.scene.root(), id);
            twin.world.scene.insert(around, id(at), before.map(id));
        }
    }

    fn remove(&mut self, at: usize) {
        let parent = self.views[at].parent;
        self.list(parent).retain(|&n| n != at);
        for twin in &mut self.twins {
            twin.world.scene.remove(twin.nodes[at].expect("alive"));
        }
        let mut work = vec![at];
        while let Some(at) = work.pop() {
            self.views[at].alive = false;
            work.extend(self.views[at].children.iter().copied());
        }
    }

    fn change(&mut self, r: &mut Random, log: &mut Vec<String>) {
        let alive = self.alive();
        let at = (!alive.is_empty()).then(|| pick(r, &alive));
        match (r.below(12), at) {
            (0..=1, _) | (_, None) => {
                let parent = at.filter(|&at| self.views[at].kind != NodeKind::Text);
                let at = self.add(r, parent, 0);
                log.push(format!("add {at} to {parent:?}"));
            }
            (2..=3, Some(at)) => {
                self.remove(at);
                log.push(format!("remove {at}"));
                // Something like it may come at once.
                if r.below(2) == 0 {
                    let parent = self.views[at].parent;
                    let new = self.add(r, parent, 1);
                    if r.below(2) == 0 {
                        for twin in &mut self.twins {
                            let ids = [new, at].map(|at| twin.nodes[at].expect("made"));
                            twin.world.scene.continue_from(ids[0], ids[1]);
                        }
                    }
                    log.push(format!("and {new} in its place"));
                }
            }
            (4..=5, Some(at)) => {
                let parent = self.views[at].parent;
                self.list(parent).retain(|&n| n != at);
                let count = self.list(parent).len() as u32;
                let place = r.below(count + 1) as usize;
                self.put(at, parent, place);
                log.push(format!("move {at} to {place}"));
            }
            (6, Some(at)) if self.views[at].kind == NodeKind::Scroll => {
                let to = Point::new(0.0, r.below(100) as f32);
                for twin in &mut self.twins {
                    twin.world
                        .scene
                        .scroll_to(twin.nodes[at].expect("alive"), to);
                }
            }
            (7, _) => {
                let p = (r.below(200) as f32, r.below(200) as f32);
                for twin in &mut self.twins {
                    twin.world.point_at(p.0, p.1);
                }
            }
            (_, Some(at)) => {
                let slot = r.below(SLOTS.len() as u32) as usize;
                let value = some_value(r, SLOTS[slot]);
                log.push(format!("set {at} {:?} {value:?}", SLOTS[slot]));
                for twin in &mut self.twins {
                    let node = twin.nodes[at].expect("alive");
                    twin.world.set(node, slot as u8, value.clone());
                }
            }
        }
    }
}

fn run(seed: u64) {
    let mut random = Random::new(seed);
    let r = &mut random;
    let mut program = Program::new(seed, r, [|_| {}, |scene| scene.set_still(true)]);
    let mut log = Vec::new();
    for _ in 0..4 {
        program.add(r, None, 0);
    }
    for step in 0..60 {
        for _ in 0..r.below(3) {
            program.change(r, &mut log);
        }
        log.push(format!("frame {step}"));
        let [moves, still] = &mut program.twins;
        let world = &mut moves.world;
        world.now += [0.0, 0.0, 3.0, 100.0][r.below(4) as usize];
        let frame = world.frame();
        // Edges of what is turned or scaled are rounded in other ways when only a part is painted.
        let whole = world.whole();
        if let Some(what) = super::super::difference_beyond(&world.pixels, &whole, 2) {
            save("wrong", &world.pixels);
            save("right", &whole);
            panic!(
                "seed {seed}: {what} after {frame:?}\n{}\n{}",
                log.join("\n"),
                world.scene.dump(world.scene.root())
            );
        }
        still.world.now = moves.world.now;
        still.world.frame();
        // The next frame shows whether this leaves something behind.
        if let Err(what) = program.compare_rest() {
            panic!("seed {seed}: {what}\n{}", log.join("\n"));
        }
    }
    // Without what moves forever.
    for at in program.alive() {
        for twin in &mut program.twins {
            let node = twin.nodes[at].expect("alive");
            let ix = twin.world.scene.nodes.find(node).expect("alive");
            let enter = twin.world.scene.value(ix, PropId::Enter);
            if matches!(&enter, Value::Transition(t) if t.repeats != Repeat::Once) {
                twin.world.scene.stop_repeating(ix);
            }
            // The end of a scroll was at other places on the way.
            twin.world.scene.scroll_to(node, Point::default());
        }
    }
    let [moves, still] = &mut program.twins;
    for left in (0..1500).rev() {
        let frame = moves.world.frame();
        match frame.next {
            None => break,
            Some(at) => moves.world.now = moves.world.now.max(at - 16.0),
        }
        assert!(left > 0, "seed {seed}: never rests\n{}", log.join("\n"));
    }
    assert!(moves.world.scene.is_at_rest(), "seed {seed}");
    let counts = (
        moves.world.scene.node_count(),
        still.world.scene.node_count(),
    );
    assert_eq!(counts.0, counts.1, "seed {seed}");
    // What is under the pointer may have changed on the way, and scroll bars may still be there.
    for world in [&mut moves.world, &mut still.world] {
        world.point_at(-10.0, -10.0);
        world.frame();
        world.now += 5000.0;
        world.frame();
        // Now nothing is left to do.
        for _ in 0..2 {
            world.now += 500.0;
            let frame = world.frame();
            assert!(
                frame.is_unchanged() && frame.next.is_none(),
                "seed {seed}: no rest, but {frame:?}\n{}",
                log.join("\n")
            );
        }
    }
    let pictures = [moves.world.whole(), still.world.whole()];
    if let Some(what) = difference(&pictures[0], &pictures[1]) {
        save("moved", &pictures[0]);
        save("still", &pictures[1]);
        panic!(
            "seed {seed}: {what}\n{}\n{}\n{}",
            log.join("\n"),
            moves.world.scene.dump(moves.world.scene.root()),
            still.world.scene.dump(still.world.scene.root()),
        );
    }
}

/// Runs one seed again, given as `MOSAIC_SEED`.
#[test]
fn one_seed() {
    let seed = std::env::var("MOSAIC_SEED").ok();
    if let Some(seed) = seed.and_then(|v| v.parse().ok()) {
        run(seed);
    }
}

/// With less motion, only opacities are on their way. Everything else is where it is without any.
fn run_with_less(seed: u64) {
    let mut random = Random::new(seed);
    let r = &mut random;
    let prepare: [fn(&mut Scene); 2] = [
        |scene| scene.set_reduced_motion(true),
        |scene| scene.set_still(true),
    ];
    let mut program = Program::new(seed, r, prepare);
    // Those stay at the start of their way in a window without motion.
    program.repeats = false;
    let mut log = Vec::new();
    for _ in 0..4 {
        program.add(r, None, 0);
    }
    for step in 0..60 {
        for _ in 0..r.below(3) {
            program.change(r, &mut log);
        }
        log.push(format!("frame {step}"));
        let by = [0.0, 3.0, 100.0][r.below(3) as usize];
        for twin in &mut program.twins {
            twin.world.now += by;
            twin.world.frame();
        }
        for at in program.alive() {
            let [less, still] = program.twins.each_ref().map(|twin| {
                let shown = twin.world.scene.shown(twin.nodes[at].expect("alive"));
                shown.map(|shown| Shown {
                    opacity: 1.0,
                    ..shown
                })
            });
            assert_eq!(less, still, "seed {seed}: {at}\n{}", log.join("\n"));
        }
    }
}

#[test]
fn less_motion_leaves_only_opacities() {
    for seed in 0..40 {
        run_with_less(seed);
    }
}

#[test]
fn everything_ends_where_it_would_be_without_motion() {
    let times = std::env::var("MOSAIC_THOROUGH").ok();
    let times = times.and_then(|v| v.parse().ok()).unwrap_or(1);
    for seed in 0..60 * times {
        run(seed);
    }
}
