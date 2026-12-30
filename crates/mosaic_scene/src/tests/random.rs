//! Random edits: after each, the window has to be the same as that of a new scene with the same views.

use std::rc::Rc;

use mosaic_abi::{Align, Anchor, Axis, Blend, Extent, Interaction, NodeKind, PropId, TextAlign};

use super::{Fake, World, difference, difference_beyond, save, string};
use crate::node::{Extra, Flags};
use crate::test_util::Random;
use crate::{
    Cond, NodeId, Paint, Picture, Point, Scene, ShadowLayer, Size, Stop, StyleDef, StyleRule,
    StyleValue, ThemeId, Value,
};

/// Properties that every view gets through slots, so that edits can set them.
const SLOTS: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::MinWidth,
    PropId::MaxHeight,
    PropId::Fill,
    PropId::AlignSelf,
    PropId::OffsetX,
    PropId::OffsetY,
    PropId::OffsetXPart,
    PropId::OffsetYPart,
    PropId::Z,
    PropId::PadTop,
    PropId::PadEnd,
    PropId::PadStart,
    PropId::Gap,
    PropId::Align,
    PropId::Background,
    PropId::BorderTop,
    PropId::BorderEnd,
    PropId::BorderBottom,
    PropId::BorderStart,
    PropId::BorderTopColor,
    PropId::BorderEndColor,
    PropId::BorderBottomColor,
    PropId::BorderStartColor,
    PropId::BorderBottomStyle,
    PropId::RadiusTopStart,
    PropId::RadiusBottomEnd,
    PropId::Shadow,
    PropId::Opacity,
    PropId::Blur,
    PropId::BackdropBlur,
    PropId::Clip,
    PropId::Blend,
    PropId::Scale,
    PropId::Rotate,
    PropId::Color,
    PropId::Font,
    PropId::TextAlign,
    PropId::Direction,
    PropId::FocusRing,
    PropId::Sticky,
    PropId::Disabled,
    PropId::Selected,
    // Only some kinds have these.
    PropId::Text,
    PropId::MaxLines,
    PropId::Wrap,
    PropId::TextDirection,
    PropId::Raise,
    PropId::Mirror,
    PropId::Overflow,
    PropId::Underline,
    PropId::Axis,
    PropId::Anchor,
    PropId::Modal,
    PropId::HoverOnly,
    PropId::Source,
    PropId::Value,
    PropId::Data,
];

const COLORS: [u32; 7] = [
    0xe548_4dff,
    0x30a4_6cff,
    0x0090_ffff,
    0xffc5_3dc0,
    0x8e4e_c680,
    0x0000_00ff,
    0,
];

struct View {
    kind: NodeKind,
    style: usize,
    values: Vec<Value>,
    children: Vec<usize>,
    parent: Option<usize>,
    /// When it came into the tree. Layers are painted in this order.
    since: u32,
    /// Whether someone uses its width, and its height.
    watched: Option<(bool, bool)>,
    extra: Option<Extra>,
    theme: Option<ThemeId>,
    node: NodeId,
}

/// The views as a program would know them.
struct Model {
    views: Vec<Option<View>>,
    root: Vec<usize>,
    styles: Vec<StyleDef>,
    tokens: Vec<Value>,
    dark: bool,
    rtl: bool,
    size: (f32, f32),
    scale: f32,
    pointer: Option<Point>,
    clock: u32,
}

fn font(size: f32) -> Value {
    Value::Font(Rc::new(crate::Font {
        size,
        line: size * 1.4,
        ..crate::Font::default()
    }))
}

fn pick<T: Clone>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize].clone()
}

fn background(random: &mut Random) -> Value {
    let stops = vec![
        Stop {
            color: pick(random, &COLORS),
            at: 0.0,
        },
        Stop {
            color: pick(random, &COLORS),
            at: 1.0,
        },
    ];
    match random.below(12) {
        0 => Value::Paint(Rc::new(Paint::Linear { angle: 30.0, stops })),
        1 => Value::Paint(Rc::new(Paint::Layers(vec![
            Paint::Radial {
                x: 0.5,
                y: 0.2,
                radius: 0.6,
                stops,
            },
            Paint::Solid(0xeeeeeeff),
        ]))),
        2 => Value::Paint(Rc::new(Paint::Picture(crate::ImageRef(1)))),
        _ => Value::Color(pick(random, &COLORS)),
    }
}

/// A value for a property. Often its default.
fn value(random: &mut Random, prop: PropId, kind: NodeKind) -> Value {
    if random.below(3) == 0 {
        return Value::Unset;
    }
    let r = random;
    let f = |v: f32| Value::F32(v);
    match prop {
        PropId::Width | PropId::Height => Value::Extent(match r.below(9) {
            0 => Extent::Fill(1.0 + r.below(2) as f32),
            1 => Extent::Ratio(0.25 * r.below(5) as f32),
            2 => Extent::Hug,
            _ => Extent::Px(r.below(800) as f32 / 7.0),
        }),
        PropId::MinWidth | PropId::MaxHeight => f(20.0 + r.below(100) as f32),
        PropId::Fill => f(r.below(3) as f32),
        PropId::AlignSelf | PropId::Align => Value::Enum(r.below(Align::ALL.len() as u32) as u8),
        PropId::OffsetX | PropId::OffsetY => f(r.below(80) as f32 / 3.0 - 13.0),
        PropId::OffsetXPart | PropId::OffsetYPart => f(r.below(5) as f32 / 4.0 - 0.5),
        PropId::Z => Value::I32(r.below(4) as i32 - 1),
        PropId::PadTop | PropId::PadEnd | PropId::PadStart | PropId::Gap => {
            f(r.below(40) as f32 / 3.0)
        }
        PropId::Background => background(r),
        PropId::BorderTop | PropId::BorderEnd | PropId::BorderBottom | PropId::BorderStart => {
            f(r.below(4) as f32)
        }
        PropId::BorderTopColor
        | PropId::BorderEndColor
        | PropId::BorderBottomColor
        | PropId::BorderStartColor
        | PropId::Color
        | PropId::FocusRing => Value::Color(pick(r, &COLORS)),
        PropId::BorderBottomStyle => Value::Enum(r.below(3) as u8),
        PropId::RadiusTopStart | PropId::RadiusBottomEnd => f(r.below(20) as f32),
        PropId::Shadow => Value::Shadow(
            vec![ShadowLayer {
                x: r.below(10) as f32 - 5.0,
                y: r.below(10) as f32,
                blur: r.below(20) as f32,
                spread: r.below(6) as f32 - 3.0,
                color: 0x00000060,
                inset: r.below(4) == 0,
            }]
            .into(),
        ),
        PropId::Opacity => f(r.below(5) as f32 / 4.0),
        PropId::Blur if r.below(4) == 0 => f(r.below(4) as f32),
        PropId::BackdropBlur if r.below(3) == 0 => f(r.below(8) as f32),
        PropId::Clip | PropId::Underline | PropId::Disabled | PropId::Selected | PropId::Modal => {
            Value::Bool(r.below(3) == 0)
        }
        PropId::HoverOnly => Value::Bool(r.below(3) == 0),
        PropId::Blend if r.below(5) == 0 => Value::Enum(Blend::Multiply as u8),
        PropId::Scale if r.below(3) == 0 => f(0.5 + r.below(5) as f32 / 4.0),
        PropId::Rotate if r.below(3) == 0 => f(r.below(360) as f32),
        PropId::Font => font(10.0 + r.below(8) as f32 * 1.5),
        PropId::TextAlign => Value::Enum(r.below(TextAlign::ALL.len() as u32) as u8),
        PropId::Sticky => Value::Enum(r.below(mosaic_abi::Sticky::ALL.len() as u32) as u8),
        PropId::Text if matches!(kind, NodeKind::Text | NodeKind::Span) => string(pick(
            r,
            &[
                "Hello",
                "A longer text that has to wrap",
                "שלום עולם",
                "",
                "g",
                "Tiny\nlines",
            ],
        )),
        PropId::MaxLines if kind == NodeKind::Text => Value::I32(r.below(3) as i32),
        PropId::Overflow if kind == NodeKind::Text => Value::Enum(r.below(3) as u8),
        PropId::Wrap => Value::Enum(r.below(3) as u8),
        PropId::TextDirection | PropId::Direction => Value::Enum(r.below(2) as u8),
        PropId::Raise => f(r.below(12) as f32 - 4.0),
        PropId::Mirror => Value::Bool(r.below(2) == 0),
        PropId::Axis if kind == NodeKind::Scroll => {
            Value::Enum(r.below(Axis::ALL.len() as u32) as u8)
        }
        PropId::Anchor if kind == NodeKind::Layer => loop {
            let anchor = pick(r, Anchor::ALL);
            // Where the pointer was is history.
            if anchor != Anchor::Pointer {
                break Value::Enum(anchor as u8);
            }
        },
        PropId::Source if kind == NodeKind::Image => Value::Image(crate::ImageRef(r.below(3))),
        PropId::Value if kind == NodeKind::TextInput => string(pick(r, &["", "typed"])),
        PropId::Data if kind == NodeKind::Icon => Value::Icon(Rc::new(crate::Icon {
            name: "check".into(),
            size: 24.0,
            path: pick(r, &["M4 12l5 5L20 6", "M3 3h18v18h-18zM8 8h8v8h-8z"]).into(),
            stroke: [2.0, 0.0][r.below(2) as usize],
            fill_rule: [crate::FillRule::NonZero, crate::FillRule::EvenOdd][r.below(2) as usize],
            mirrored: r.below(2) == 0,
        })),
        _ => Value::Unset,
    }
}

fn kind(random: &mut Random) -> NodeKind {
    pick(
        random,
        &[
            NodeKind::Box,
            NodeKind::Row,
            NodeKind::Row,
            NodeKind::Column,
            NodeKind::Column,
            NodeKind::Column,
            NodeKind::Flow,
            NodeKind::Grid,
            NodeKind::Text,
            NodeKind::Text,
            NodeKind::Text,
            NodeKind::Image,
            NodeKind::Icon,
            NodeKind::Scroll,
            NodeKind::Scroll,
            NodeKind::Layer,
            NodeKind::Custom,
            NodeKind::Canvas,
            NodeKind::TextInput,
        ],
    )
}

fn styles(random: &mut Random) -> Vec<StyleDef> {
    let mut all = Vec::new();
    for n in 0..10 {
        let entries = |count: u32, random: &mut Random| {
            let mut values: Vec<(PropId, StyleValue)> = Vec::new();
            for _ in 0..random.below(count) {
                let prop = pick(random, &SLOTS[..37]);
                if values.iter().any(|(p, _)| *p == prop) {
                    continue;
                }
                let value = if prop == PropId::Background && random.below(2) == 0 {
                    StyleValue::Token(random.below(3))
                } else {
                    StyleValue::Const(value(random, prop, NodeKind::Box))
                };
                values.push((prop, value));
            }
            values.sort_by_key(|(p, _)| *p);
            values
        };
        let base = entries(6, random);
        let conds = [
            Cond::Interaction(Interaction::Hovered),
            Cond::Interaction(Interaction::Disabled),
            Cond::Interaction(Interaction::Selected),
            Cond::Interaction(Interaction::FocusVisible),
            Cond::Dark,
            Cond::WindowWidth(0.0, 300.0),
            Cond::Not(Box::new(Cond::Interaction(Interaction::Hovered))),
        ];
        let rules = (0..n % 4)
            .map(|_| StyleRule {
                cond: pick(random, &conds),
                values: entries(4, random),
            })
            .collect();
        all.push(StyleDef { base, rules });
    }
    all.push(StyleDef {
        base: SLOTS
            .iter()
            .enumerate()
            .map(|(n, &prop)| (prop, StyleValue::Slot(n as u8)))
            .chain([(PropId::Focusable, StyleValue::Const(Value::Bool(true)))])
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_iter()
            .collect(),
        rules: Vec::new(),
    });
    all
}

fn picture() -> Picture {
    let pixels = (0..64u32)
        .map(|n| {
            if (n / 8 + n) % 2 == 0 {
                0xff30_60ff
            } else {
                0xff10_2010
            }
        })
        .collect();
    let image = mosaic_paint::Image::new(
        mosaic_paint::Pixmap::from_pixels(8, 8, pixels).expect("a picture"),
    );
    Picture {
        size: Size::new(40.0, 40.0),
        ..Picture::new(image)
    }
}

fn world(size: (f32, f32), scale: f32) -> World {
    let mut world = World::new(size.0, size.1);
    world.resize(size.0, size.1, scale);
    world.host = Fake {
        draw: Some(Box::new(|_, canvas, size| {
            let area = crate::Rect::new(2.0, 2.0, size.width - 4.0, size.height / 2.0);
            canvas.fill_rect(area, &Paint::Solid(0x0090ffff), 4.0);
            let font = Rc::new(crate::Font::default());
            let at = Point::new(3.0, 20.0);
            canvas.text(&"Drawn".into(), at, &font, 0x000000ff, TextAlign::Start);
        })),
        ..Fake::default()
    };
    world.host.images.insert(1, picture());
    // The window's own values, some of which are tokens.
    let own = world.scene.define_style(StyleDef {
        base: vec![
            (PropId::Color, StyleValue::Token(3)),
            (PropId::Font, StyleValue::Const(font(13.0))),
        ],
        rules: vec![StyleRule {
            cond: Cond::Dark,
            values: vec![(PropId::Font, StyleValue::Const(font(17.0)))],
        }],
    });
    world.scene.add_layer(world.scene.root(), own);
    world
}

/// Themes for parts of the window. They are the same in every scene.
fn themes(scene: &mut Scene) -> [ThemeId; 2] {
    let tokens = |from: usize| COLORS.iter().rev().skip(from).map(|&c| Value::Color(c));
    let light = scene.define_theme(tokens(0).collect(), false);
    [light, scene.define_theme(tokens(2).collect(), true)]
}

impl Model {
    fn view(&self, at: usize) -> &View {
        self.views[at].as_ref().expect("a view that is there")
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.views.len())
            .filter(|&n| self.views[n].is_some())
            .collect()
    }

    fn list(&mut self, parent: Option<usize>) -> &mut Vec<usize> {
        match parent {
            Some(at) => &mut self.views[at].as_mut().expect("a parent").children,
            None => &mut self.root,
        }
    }

    fn make(&self, scene: &mut Scene, view: &View) -> NodeId {
        let style = scene.define_style(self.styles[view.style].clone());
        let slots = scene.define_style(self.styles.last().expect("slots").clone());
        let node = scene.create(view.kind, style);
        let layer = scene.add_layer(node, slots);
        for (n, value) in view.values.iter().enumerate() {
            scene.set(node, layer, n as u8, value.clone());
        }
        if let Some((width, height)) = view.watched {
            scene.watch_size(node, width, height);
        }
        scene.use_theme(node, view.theme);
        node
    }

    /// Notes when layers in a view came into the tree, as [`Scene`] finds them. Those that moved within the tree keep their
    /// place if they can.
    fn came(&mut self, at: usize, moved: bool) {
        let mut work = vec![at];
        while let Some(at) = work.pop() {
            let mut around = self.view(at).parent;
            while let Some(n) = around.filter(|&n| self.view(n).kind != NodeKind::Layer) {
                around = self.view(n).parent;
            }
            let above = |n: usize| self.view(n).since < self.view(at).since;
            let stays = moved && around.is_none_or(above);
            self.clock += 1;
            let clock = self.clock;
            let view = self.views[at].as_mut().expect("a view");
            if !stays {
                view.since = clock;
            }
            work.extend(view.children.iter().rev());
        }
    }

    /// Makes the same views in a new scene, and says which nodes they are.
    fn fresh(&self, from: &Scene) -> Result<(World, Vec<Option<NodeId>>), String> {
        let mut world = world(self.size, self.scale);
        let scene = &mut world.scene;
        themes(scene);
        scene.set_theme(self.tokens.clone(), self.dark);
        scene.set_rtl(self.rtl);
        let mut nodes: Vec<Option<NodeId>> = vec![None; self.views.len()];
        for at in self.alive() {
            nodes[at] = Some(self.make(scene, self.view(at)));
        }
        let root = scene.root();
        let id = |at: usize| nodes[at].expect("made");
        // Layers last, in the order in which they came.
        let mut layers: Vec<usize> = Vec::new();
        let put = |scene: &mut Scene, parent: NodeId, list: &[usize], layers: &mut Vec<usize>| {
            for &at in list {
                if self.view(at).kind == NodeKind::Layer {
                    layers.push(at);
                } else {
                    scene.insert(parent, id(at), None);
                }
            }
        };
        put(scene, root, &self.root, &mut layers);
        for at in self.alive() {
            put(scene, id(at), &self.view(at).children, &mut layers);
        }
        layers.sort_by_key(|&at| self.view(at).since);
        for at in layers {
            let (list, parent) = match self.view(at).parent {
                Some(parent) => (&self.view(parent).children, id(parent)),
                None => (&self.root, root),
            };
            let place = list.iter().position(|&n| n == at).expect("in its parent");
            let there: Vec<NodeId> = scene.children(parent).collect();
            let next = list[place + 1..].iter().map(|&n| id(n));
            let before = next.into_iter().find(|n| there.contains(n));
            scene.insert(parent, id(at), before);
        }
        for at in self.alive() {
            let ix = scene.nodes.find(id(at)).expect("made");
            scene.set_extra(ix, self.view(at).extra);
        }
        if let Some(p) = self.pointer {
            world.point_at(p.x, p.y);
        }
        world.frame();
        // Hints are shown after a while.
        world.now += 400.0;
        // New modal layers have taken the focus.
        let focused = from.focused();
        let at = focused.and_then(|node| {
            let mut alive = self.alive().into_iter();
            alive.find(|&at| self.view(at).node == node)
        });
        let visible = focused.is_some_and(|node| from.is(node, Interaction::FocusVisible));
        world.scene.focus(at.map(id), visible);
        for _ in 0..3 {
            for at in self.alive() {
                if let Some((offset, _, _)) = from.scroll_state(self.view(at).node) {
                    world.scene.scroll_to(id(at), offset);
                }
            }
            world.frame();
        }
        // Without scroll bars that were only shown because something moved.
        world.now += 2000.0;
        world.frame();
        for at in self.alive() {
            let (box_there, box_here) = (from.rect(self.view(at).node), world.scene.rect(id(at)));
            if box_there != box_here {
                let about = |scene: &Scene, node: NodeId| {
                    let mut out = String::new();
                    let mut ix = scene.nodes.find(node);
                    while let Some(at) = ix {
                        let node = &scene.nodes[at];
                        let (rect, stuck, scroll) = (node.rect(), node.stuck(), node.scroll());
                        out += &format!("{:?} {rect:?} {stuck:?} {scroll:?}\n", node.kind);
                        ix = scene.nodes.parent(at);
                    }
                    out
                };
                return Err(format!(
                    "box of {at} is {box_there:?} and not {box_here:?}\n{}\n{}\n{}\n{}",
                    about(from, self.view(at).node),
                    about(&world.scene, id(at)),
                    from.dump(from.root()),
                    world.scene.dump(world.scene.root()),
                ));
            }
        }
        Ok((world, nodes))
    }
}

/// How everything looks, for finding out what went wrong.
fn looks(model: &Model, scene: &Scene, node_of: impl Fn(usize) -> NodeId) -> String {
    let mut out = scene.dump(scene.root());
    for at in model.alive() {
        let view = model.view(at);
        let ix = scene.nodes.find(node_of(at)).expect("alive");
        let node = &scene.nodes[ix];
        let look = format!("{:?}", node.look).replace(' ', "");
        out += &format!(
            "{at} {:?} ix {ix} {:?} over {:?} {look} extra {:?} border {:?}\n",
            view.kind,
            node.rect(),
            node.over,
            node.extra(),
            node.layout.border,
        );
    }
    out
}

/// Starts with a few views and changes them many times.
fn run(seed: u64, edits: usize, gentle: bool) {
    let mut random = Random::new(seed);
    let r = &mut random;
    let size = (260.0 + r.below(100) as f32, 200.0 + r.below(100) as f32);
    let scale = pick(r, &[1.0, 1.0, 1.5, 2.0]);
    let mut world = world(size, scale);
    let mut model = Model {
        views: Vec::new(),
        root: Vec::new(),
        styles: styles(r),
        tokens: COLORS[..4].iter().map(|&c| Value::Color(c)).collect(),
        dark: false,
        rtl: false,
        size,
        scale,
        pointer: None,
        clock: 0,
    };
    world.scene.set_theme(model.tokens.clone(), false);
    let themes = themes(&mut world.scene);
    let mut log: Vec<String> = Vec::new();
    for step in 0..edits {
        for _ in 0..1 + r.below(3) {
            let alive = model.alive();
            let some = (!alive.is_empty()).then(|| pick(r, &alive));
            let what = if model.views.len() < 25 {
                0
            } else {
                r.below(24)
            };
            match (what, some) {
                (0..=4, _) => {
                    let parent = some.filter(|_| r.below(5) != 0).filter(|&at| {
                        !matches!(
                            model.view(at).kind,
                            NodeKind::Image
                                | NodeKind::Icon
                                | NodeKind::Canvas
                                | NodeKind::TextInput
                        )
                    });
                    let around = parent.map(|at| model.view(at).kind);
                    if around == Some(NodeKind::Span) {
                        continue;
                    }
                    let kind = match around {
                        Some(NodeKind::Text) => NodeKind::Span,
                        _ => kind(r),
                    };
                    let values = SLOTS
                        .iter()
                        .map(|&prop| match prop {
                            PropId::Text
                            | PropId::Data
                            | PropId::Source
                            | PropId::Anchor
                            | PropId::Width
                            | PropId::Height
                            | PropId::Background => value(r, prop, kind),
                            _ if r.below(8) == 0 => value(r, prop, kind),
                            _ => Value::Unset,
                        })
                        .collect();
                    let mut view = View {
                        kind,
                        style: r.below(10) as usize,
                        values,
                        children: Vec::new(),
                        parent,
                        since: 0,
                        watched: match r.below(12) {
                            0 => Some((true, true)),
                            1 => Some((true, false)),
                            2 => Some((false, true)),
                            _ => None,
                        },
                        extra: None,
                        theme: (r.below(12) == 0).then(|| pick(r, &themes)),
                        node: world.scene.root(),
                    };
                    let node = model.make(&mut world.scene, &view);
                    view.node = node;
                    let at = model.views.len();
                    model.views.push(Some(view));
                    let count = model.list(parent).len() as u32;
                    let place = r.below(count + 1) as usize;
                    let before = model.list(parent).get(place).copied();
                    model.list(parent).insert(place, at);
                    model.came(at, false);
                    let before = before.map(|b| model.view(b).node);
                    let parent = parent.map_or(world.scene.root(), |p| model.view(p).node);
                    world.scene.insert(parent, node, before);
                    log.push(format!("{step}: add {at} {kind:?}"));
                }
                (5..=6, Some(at)) => {
                    let parent = model.view(at).parent;
                    world.scene.remove(model.view(at).node);
                    model.list(parent).retain(|&n| n != at);
                    let mut work = vec![at];
                    while let Some(at) = work.pop() {
                        let view = model.views[at].take().expect("a view");
                        work.extend(view.children);
                        assert!(!world.scene.is_alive(view.node));
                    }
                    log.push(format!("{step}: remove {at}"));
                }
                (7..=8, Some(at)) => {
                    if model.view(at).kind == NodeKind::Span {
                        continue;
                    }
                    // Into another view, or to another place in its own.
                    let to = pick(r, &alive);
                    let own = model.view(at).parent;
                    let to = if r.below(2) == 0 { own } else { Some(to) };
                    let mut inside = to;
                    while let Some(n) = inside.filter(|&n| n != at) {
                        inside = model.view(n).parent;
                    }
                    let takes = |to: usize| {
                        matches!(
                            model.view(to).kind,
                            NodeKind::Box
                                | NodeKind::Row
                                | NodeKind::Column
                                | NodeKind::Scroll
                                | NodeKind::Custom
                                | NodeKind::Layer
                        )
                    };
                    if inside.is_some() || !to.is_none_or(takes) {
                        continue;
                    }
                    model.list(own).retain(|&n| n != at);
                    let count = model.list(to).len() as u32;
                    let place = r.below(count + 1) as usize;
                    let before = model.list(to).get(place).copied();
                    model.list(to).insert(place, at);
                    model.views[at].as_mut().expect("a view").parent = to;
                    if own != to {
                        model.came(at, true);
                    }
                    let before = before.map(|b| model.view(b).node);
                    let parent = to.map_or(world.scene.root(), |p| model.view(p).node);
                    let node = model.view(at).node;
                    world.scene.insert(parent, node, before);
                    log.push(format!("{step}: move {at} to {to:?} at {place}"));
                }
                (9..=15, Some(at)) => {
                    let slot = r.below(SLOTS.len() as u32) as usize;
                    let value = value(r, SLOTS[slot], model.view(at).kind);
                    log.push(format!("{step}: set {at} {:?} {value:?}", SLOTS[slot]));
                    let view = model.views[at].as_mut().expect("a view");
                    view.values[slot] = value.clone();
                    world.scene.set(view.node, 1, slot as u8, value);
                }
                (16, _) => {
                    if let Some(at) = some.filter(|_| r.below(2) == 0) {
                        let theme = (r.below(3) != 0).then(|| pick(r, &themes));
                        log.push(format!("{step}: {theme:?} for {at}"));
                        let view = model.views[at].as_mut().expect("a view");
                        view.theme = theme;
                        world.scene.use_theme(view.node, theme);
                        continue;
                    }
                    let token = if r.below(2) == 0 { 0 } else { 3 };
                    model.tokens[token] = Value::Color(pick(r, &COLORS));
                    if !gentle {
                        model.dark = r.below(2) == 0;
                    }
                    world.scene.set_theme(model.tokens.clone(), model.dark);
                    log.push(format!("{step}: theme"));
                }
                (17..=19, Some(_)) => {
                    let scrolls: Vec<usize> = alive
                        .into_iter()
                        .filter(|&n| model.view(n).kind == NodeKind::Scroll)
                        .collect();
                    if !scrolls.is_empty() {
                        let at = pick(r, &scrolls);
                        let mut to = Point::new(r.below(60) as f32, r.below(400) as f32 / 3.0);
                        if model.rtl {
                            to.x = -to.x;
                        }
                        world.scene.scroll_to(model.view(at).node, to);
                        log.push(format!("{step}: scroll {at} to {to:?}"));
                    }
                }
                (20, Some(at)) => {
                    let new = (r.below(3) != 0).then_some((at, r.below(3) != 0));
                    let node = new.map(|(at, _)| model.view(at).node);
                    world
                        .scene
                        .focus(node, new.is_some_and(|(_, visible)| visible));
                    log.push(format!("{step}: focus {new:?}"));
                }
                (21, Some(at)) => {
                    let extra = (r.below(3) != 0).then(|| Extra {
                        opacity: r.below(5) as f32 / 4.0,
                        offset: Point::new(r.below(30) as f32 - 15.0, 0.0),
                        offset_part: match r.below(4) {
                            0 => Point::new(0.5, -1.0),
                            _ => Point::default(),
                        },
                        scale: 0.75 + r.below(3) as f32 / 4.0,
                        rotate: 0.0,
                        room: pick(r, &[1.0, 1.0, 0.5, 0.0, 1.25]),
                        stretch: pick(r, &[(1.0, 1.0), (1.0, 1.0), (0.5, 1.25)]),
                    });
                    log.push(format!("{step}: extra {at} {extra:?}"));
                    let view = model.views[at].as_mut().expect("a view");
                    view.extra = extra;
                    let ix = world.scene.nodes.find(view.node).expect("alive");
                    world.scene.set_extra(ix, extra);
                }
                (22, _) => {
                    let p = Point::new(
                        r.below(model.size.0 as u32) as f32 + 0.5,
                        r.below(model.size.1 as u32) as f32 + 0.5,
                    );
                    world.point_at(p.x, p.y);
                    model.pointer = Some(p);
                    log.push(format!("{step}: point at {p:?}"));
                }
                (23, _) if !gentle => match r.below(3) {
                    0 => {
                        model.size.0 = 250.0 + r.below(100) as f32;
                        world.resize(model.size.0, model.size.1, model.scale);
                        log.push(format!("{step}: resize {:?}", model.size));
                    }
                    1 => {
                        model.scale = pick(r, &[1.0, 1.25, 1.5, 2.0]);
                        world.resize(model.size.0, model.size.1, model.scale);
                        log.push(format!("{step}: scale {}", model.scale));
                    }
                    _ => {
                        model.rtl = !model.rtl;
                        world.scene.set_rtl(model.rtl);
                        log.push(format!("{step}: rtl {}", model.rtl));
                    }
                },
                _ => {}
            }
        }
        // Scroll bars go away a while after something moved, and hints come.
        let mut frame = world.frame();
        let focused = world
            .scene
            .focused()
            .and_then(|node| world.scene.kind(node));
        if focused == Some(NodeKind::TextInput) {
            // Its caret blinks.
            world.scene.focus(None, false);
            frame = world.frame();
        }
        let mut whole;
        let mut frames = 1;
        loop {
            let flags = Flags::STYLE_QUEUED
                .and(Flags::LAYOUT_QUEUED)
                .and(Flags::PAINT_QUEUED);
            assert!(
                world
                    .scene
                    .nodes
                    .alive()
                    .all(|ix| !world.scene.nodes[ix].any(flags))
            );
            let turned = |ix| {
                let node = &world.scene.nodes[ix];
                let more = node
                    .extra()
                    .is_some_and(|e| (e.scale, e.stretch) != (1.0, (1.0, 1.0)));
                node.look.transforms() || more
            };
            // Those of large blurs lie on a grid that is fixed to the window, and what is moved comes from another place on it.
            let is_soft = |ix| world.scene.nodes[ix].look.blur * model.scale >= 6.0;
            // An edge that is turned can cover so little of a pixel next to it that nobody sees it, but it may change by one.
            let about = |ix| turned(ix) || !frame.moves.is_empty() && is_soft(ix);
            if world.scene.nodes.alive().any(about) {
                world.allowed = 1;
            }
            whole = world.whole();
            let wrong = difference_beyond(&world.pixels, &whole, world.allowed);
            if let Some(what) = wrong {
                save(&format!("wrong-{seed}"), &world.pixels);
                save(&format!("right-{seed}"), &whole);
                panic!(
                    "damage: {what} at step {step}, seed {seed}\n{frame:?}\n{}\n{}",
                    log.join("\n"),
                    looks(&model, &world.scene, |at| model.view(at).node)
                );
            }
            if frame.next.is_none() {
                break;
            }
            assert!(
                frames < 6,
                "never settles at {step}, seed {seed}\n{}",
                log.join("\n")
            );
            frames += 1;
            world.now += 1000.0;
            frame = world.frame();
        }
        if step == edits - 1 && seed % 10 < 3 {
            save(&format!("random-{seed}"), &whole);
        }
        // A new scene doesn't know what was there before: a picture that stays until the next one is there, or a hint that the pointer is
        // on by now.
        let knows_more = world.scene.pictures.some_stay() || world.scene.hint_stays();
        if step % 5 == 4 && !knows_more {
            let (mut fresh, made) = match model.fresh(&world.scene) {
                Ok(fresh) => fresh,
                Err(what) => panic!(
                    "{what}\nhovered {:?}\nat step {step}, seed {seed}\n{}",
                    world.scene.fresh_hover(),
                    log.join("\n")
                ),
            };
            let expected = fresh.whole();
            if let Some(what) = difference(&whole, &expected) {
                save(&format!("wrong-{seed}"), &whole);
                save(&format!("right-{seed}"), &expected);
                panic!(
                    "from scratch: {what} at step {step}, seed {seed}\n{}\n{}\n\nfrom scratch:\n{}",
                    log.join("\n"),
                    looks(&model, &world.scene, |at| model.view(at).node),
                    looks(&model, &fresh.scene, |at| made[at].expect("made")),
                );
            }
        }
    }
}

/// Runs one seed again, given as `MOSAIC_SEED`.
#[test]
fn one_seed() {
    if let Some(seed) = std::env::var("MOSAIC_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        run(seed, if seed < 1000 { 40 } else { 60 }, seed < 1000);
    }
}

#[test]
fn small_edits_end_in_the_same_picture() {
    for seed in 0..count(40) {
        run(seed, 40, true);
    }
}

#[test]
fn all_edits_end_in_the_same_picture() {
    for seed in 1000..1000 + count(40) {
        run(seed, 60, false);
    }
}

/// How many times to try something, more if `MOSAIC_THOROUGH` says so.
fn count(normal: u64) -> u64 {
    let times = std::env::var("MOSAIC_THOROUGH").ok();
    normal * times.and_then(|v| v.parse().ok()).unwrap_or(1)
}
