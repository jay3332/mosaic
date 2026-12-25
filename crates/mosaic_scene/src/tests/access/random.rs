//! Random changes: updates have to lead to the same tree as making it from scratch.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Role};

use super::super::{World, px, row, string, view};
use super::{Mirror, role};
use crate::test_util::Random;
use crate::{Cond, NodeId, Point, Value};

const ROLES: [Role; 16] = [
    Role::None,
    Role::Button,
    Role::Checkbox,
    Role::Text,
    Role::List,
    Role::ListItem,
    Role::ListBox,
    Role::Option,
    Role::Tree,
    Role::TreeItem,
    Role::Dialog,
    Role::Slider,
    Role::Alert,
    Role::Status,
    Role::Group,
    Role::TextField,
];

/// Properties that [`Program`] changes: their numbers are those of slots.
const PROPS: [PropId; 26] = [
    PropId::Role,
    PropId::Label,
    PropId::Hint,
    PropId::Hidden,
    PropId::Level,
    PropId::Checked,
    PropId::Expanded,
    PropId::Selected,
    PropId::Disabled,
    PropId::Live,
    PropId::Href,
    PropId::Focusable,
    PropId::ValueNow,
    PropId::ValueText,
    PropId::Selectable,
    PropId::Input,
    PropId::Text,
    PropId::Value,
    PropId::Placeholder,
    PropId::Secure,
    PropId::Multiline,
    PropId::Modal,
    PropId::Width,
    PropId::OffsetX,
    PropId::Clip,
    PropId::Rotate,
];

/// Changes views at random.
struct Program {
    world: World,
    random: Random,
    nodes: Vec<NodeId>,
}

impl Program {
    fn new(seed: u64) -> Self {
        let mut world = World::new(300.0, 200.0);
        world.host.items = Some(Box::new(|scene, node, ranges| {
            for old in scene.children(node).collect::<Vec<_>>() {
                scene.remove(old);
            }
            for _ in ranges.iter().cloned().flatten() {
                let item = row().size(50.0, 20.0).role(Role::ListItem).build(scene);
                scene.insert(node, item, None);
            }
        }));
        Self {
            nodes: vec![world.scene.root()],
            world,
            random: Random::new(seed),
        }
    }

    fn any(&mut self) -> NodeId {
        self.nodes[self.random.below(self.nodes.len() as u32) as usize]
    }

    fn value(&mut self, prop: PropId) -> Value {
        let r = &mut self.random;
        let words = [
            "",
            "",
            "a",
            "Name",
            "two words",
            "ab\ncd",
            "e\u{301}",
            "שלום",
            "•",
        ];
        let mut word = || string(words[r.below(words.len() as u32) as usize]);
        match prop {
            PropId::Role => role(ROLES[r.below(ROLES.len() as u32) as usize]),
            PropId::Label
            | PropId::Hint
            | PropId::Text
            | PropId::Value
            | PropId::ValueText
            | PropId::Placeholder => word(),
            PropId::Href => string(["", "", "", "/"][r.below(4) as usize]),
            PropId::Level => Value::I32(r.below(3) as i32),
            PropId::Checked | PropId::Expanded => Value::Enum(r.below(4) as u8),
            PropId::Live => Value::Enum(r.below(3) as u8),
            PropId::Input => Value::Enum(r.below(9) as u8),
            PropId::ValueNow | PropId::Rotate => Value::F32(r.below(3) as f32),
            PropId::OffsetX => Value::F32(r.below(30) as f32),
            PropId::Width => px(r.below(120) as f32),
            // Rarely, or there would be nothing left to see.
            PropId::Hidden | PropId::Modal => Value::Bool(r.below(5) == 0),
            _ => Value::Bool(r.below(2) == 0),
        }
    }

    fn add(&mut self) {
        const KINDS: [NodeKind; 12] = [
            NodeKind::Row,
            NodeKind::Column,
            NodeKind::Column,
            NodeKind::Box,
            NodeKind::Text,
            NodeKind::Text,
            NodeKind::TextInput,
            NodeKind::Icon,
            NodeKind::Scroll,
            NodeKind::Layer,
            NodeKind::Custom,
            NodeKind::Grid,
        ];
        let parent = self.any();
        let kind = match self.world.scene.kind(parent) {
            Some(NodeKind::Text) => NodeKind::Span,
            _ => KINDS[self.random.below(KINDS.len() as u32) as usize],
        };
        let mut spec = view(kind);
        for (slot, prop) in PROPS.into_iter().enumerate() {
            spec = spec.slot(prop, slot as u8);
        }
        if kind == NodeKind::Scroll {
            spec = spec.p(PropId::Height, px(40.0));
        }
        // Styles can say something else while it has the focus.
        if self.random.below(4) == 0 {
            spec = spec.when(
                Cond::Interaction(Interaction::Focused),
                &[(PropId::Label, string("focused"))],
            );
        }
        for event in [EventId::Click, EventId::Key] {
            if self.random.below(6) == 0 {
                spec = spec.on(event);
            }
        }
        let node = spec.build(&mut self.world.scene);
        let before = self.world.scene.children(parent).next();
        let before = before.filter(|_| self.random.below(2) == 0);
        self.world.scene.insert(parent, node, before);
        self.nodes.push(node);
        for _ in 0..3 {
            self.change(node);
        }
    }

    fn change(&mut self, node: NodeId) {
        let slot = self.random.below(PROPS.len() as u32) as usize;
        let value = self.value(PROPS[slot]);
        if node != self.world.scene.root() {
            self.world.set(node, slot as u8, value);
        }
    }

    fn step(&mut self) {
        let node = self.any();
        let scene = &mut self.world.scene;
        match self.random.below(24) {
            0..=5 => self.add(),
            6 if self.nodes.len() > 20 => scene.remove(node),
            7 | 8 => {
                let to = self.any();
                let scene = &mut self.world.scene;
                // Only views that can be in each other.
                let is_span = |n| scene.kind(n) == Some(NodeKind::Span);
                let is_text = |n| scene.kind(n) == Some(NodeKind::Text);
                if !is_span(node) && !is_text(to) && !is_span(to) {
                    let before = scene.children(to).nth(1);
                    scene.insert(to, node, before);
                }
            }
            9 => scene.focus(Some(node), true),
            10 => scene.focus(None, false),
            11 => scene.scroll_to(node, Point::new(0.0, self.random.below(100) as f32)),
            12 => {
                let events = [EventId::Click, EventId::Increment, EventId::Key];
                scene.listen(node, events[self.random.below(3) as usize]);
            }
            13 => {
                let size = 100.0 + self.random.below(200) as f32;
                let scale = [1.0, 1.0, 1.5][self.random.below(3) as usize];
                self.world.resize(size, 200.0, scale);
            }
            14 if scene.kind(node) == Some(NodeKind::Column) && node != scene.root() => {
                if scene.children(node).next().is_none() {
                    scene.set_items(node, self.random.below(30));
                }
            }
            15 => {
                let (from, to) = (self.random.below(4), self.random.below(4));
                scene.select(node, from as usize, to as usize);
            }
            16 if self.random.below(4) == 0 => scene.set_rtl(!scene.is_rtl()),
            _ => self.change(node),
        }
        let scene = &self.world.scene;
        self.nodes.retain(|&node| scene.is_alive(node));
    }
}

/// After any changes, the updates say the same as a tree made from scratch.
#[test]
fn updates_lead_to_the_same_tree() {
    let times = std::env::var("MOSAIC_THOROUGH").ok();
    let times: u64 = times.and_then(|n| n.parse().ok()).unwrap_or(1);
    let mut quiet = 0;
    for seed in 0..40 * times {
        let mut program = Program::new(seed);
        let mut mirror = Mirror::default();
        for step in 0..150 {
            for _ in 0..1 + step % 3 {
                program.step();
            }
            let is_done = program.random.below(8) != 0;
            if is_done {
                program.world.frame();
            }
            let world = &mut program.world;
            match world.scene.access_update() {
                Some(update) => mirror.apply(update),
                None => quiet += 1,
            }
            if !is_done {
                // It is about the time after a frame.
                continue;
            }
            let tree = world.scene.access_tree();
            let same = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mirror.check(&tree);
            }));
            assert!(same.is_ok(), "seed {seed} step {step}");
        }
    }
    assert!(quiet > 100, "{quiet}");
}
