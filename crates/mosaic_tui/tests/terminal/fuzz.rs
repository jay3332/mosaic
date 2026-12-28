//! Any program, any change: what a terminal shows after many small updates is what it would show if everything had been
//! sent at once.
//!
//! `MOSAIC_SEEDS=from..to` tries others.

use std::ops::Range;

use mosaic_abi::{
    Align, Anchor, Axis, EventId, Extent, Fit, Interaction, Justify, LineStyle, NodeKind, Overflow,
    PropId, TextAlign,
};
use mosaic_scene::{
    Cap, ImageRef, Input, Join, NamedKey, NodeId, Paint, Point, Rect, Size, Stroke, Value,
};
use mosaic_tui::{Depth, Graphics};

use super::emulator::Abilities;
use super::kit::{View, gradient, icon, string, view};
use super::looks::photo;
use super::random::Random;
use super::world::{World, capabilities};

const COLORS: &[u32] = &[
    0x1212_12ff,
    0x1b1b_1bff,
    0xeeee_eeff,
    0x1f6c_e0ff,
    0xcf2a_2aff,
    0x2f9e_44ff,
    0x7676_76ff,
    0xf1b1_2e80,
    0x5ea8_ff40,
    0,
    0xffff_ffff,
    0x0000_00ff,
    0x162c_4cff,
    0x0000_0099,
];

const WORDS: &[&str] = &[
    "",
    "a",
    "Save",
    "Two words",
    "One\ntwo\nthree",
    "A longer text that has to be broken into lines somewhere",
    "漢字とかな",
    "e\u{301}clair",
    "👍🏽👩‍🚀",
    "❤️ 1️⃣",
    "مرحبا abc",
    "tab\there",
    "────",
    "x漢y漢z",
    "aaaaaaaaaaaaaaaaaaaaaaaaa",
    "  spaces  ",
    "🇳🇱🇳🇱",
    "=========",
    "ｶﾅ",
    "\u{301}marks\u{200B} \u{200D}\u{FE0F}first",
    "soft\u{AD}hy\u{AD}phens and\u{A0}more",
    "\x1b[2J\x1b]2;x\x07",
    "\u{202E}back\u{2066}wards",
    "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}👩‍👩‍👧‍👦",
    "漢漢漢漢漢漢漢漢漢漢漢漢",
    "▏▌▐▕ ● ◉",
];

/// Values that can change, by their slots.
const SLOTS: &[(u8, PropId)] = &[
    (1, PropId::Background),
    (2, PropId::Color),
    (3, PropId::Width),
    (4, PropId::Height),
    (5, PropId::PadStart),
    (6, PropId::Opacity),
    (7, PropId::PadTop),
    (8, PropId::BorderTop),
    (9, PropId::BorderEnd),
    (10, PropId::BorderBottom),
    (11, PropId::BorderStart),
    (12, PropId::BorderTopColor),
    (13, PropId::OffsetX),
    (14, PropId::OffsetY),
    (15, PropId::Gap),
    (16, PropId::RadiusTopStart),
    (17, PropId::Underline),
    (18, PropId::Fill),
    (19, PropId::BorderTopStyle),
    (20, PropId::Z),
    (21, PropId::Clip),
    (22, PropId::BackdropBlur),
    (23, PropId::TextAlign),
    (24, PropId::Strikethrough),
    (25, PropId::BorderEndColor),
    (26, PropId::BorderBottomColor),
    (27, PropId::BorderStartColor),
    (28, PropId::BorderEndStyle),
    (29, PropId::BorderBottomStyle),
    (30, PropId::BorderStartStyle),
];

fn value(random: &mut Random, prop: PropId) -> Value {
    let length =
        |random: &mut Random| *random.pick(&[0.0, 1.0, 4.0, 8.0, 12.0, 16.0, 20.0, 40.0, 100.0]);
    match prop {
        PropId::Background if random.one_in(8) => gradient(
            *random.pick(&[0.0, 45.0, 90.0, 180.0]),
            &[*random.pick(COLORS), *random.pick(COLORS)],
        ),
        PropId::Background
        | PropId::Color
        | PropId::BorderTopColor
        | PropId::BorderEndColor
        | PropId::BorderBottomColor
        | PropId::BorderStartColor => Value::Color(*random.pick(COLORS)),
        PropId::Width | PropId::Height => Value::Extent(match random.below(6) {
            0..=2 => Extent::Auto,
            3 => Extent::Fill(1.0),
            4 => Extent::Ratio(random.part()),
            _ => Extent::Px(length(random) * (1.0 + 2.0 * random.part())),
        }),
        PropId::PadStart | PropId::PadTop | PropId::Gap => Value::F32(match random.below(3) {
            0 => length(random) / 2.0,
            _ => 0.0,
        }),
        PropId::BorderTop | PropId::BorderEnd | PropId::BorderBottom | PropId::BorderStart => {
            Value::F32(*random.pick(&[
                0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 3.0, 6.0, 8.0, 12.0, 20.0, 40.0,
            ]))
        }
        PropId::OffsetX | PropId::OffsetY => Value::F32(match random.below(8) {
            0 => length(random) - 20.0,
            _ => 0.0,
        }),
        PropId::Opacity => Value::F32(if random.one_in(6) { random.part() } else { 1.0 }),
        PropId::RadiusTopStart => Value::F32(*random.pick(&[0.0, 8.0, 999.0])),
        PropId::Fill => Value::F32(*random.pick(&[0.0, 0.0, 1.0, 0.3])),
        PropId::BorderTopStyle
        | PropId::BorderEndStyle
        | PropId::BorderBottomStyle
        | PropId::BorderStartStyle => Value::Enum(random.below(LineStyle::ALL.len()) as u8),
        PropId::Z => Value::I32(random.below(3) as i32),
        PropId::BackdropBlur => Value::F32(if random.one_in(12) { 4.0 } else { 0.0 }),
        PropId::TextAlign => Value::Enum(random.below(TextAlign::ALL.len()) as u8),
        PropId::Underline | PropId::Strikethrough | PropId::Clip => Value::Bool(random.one_in(8)),
        _ => unreachable!("{prop:?}"),
    }
}

fn words(random: &mut Random) -> Value {
    string(random.pick(WORDS))
}

/// Something with something in it.
fn any(random: &mut Random, depth: usize) -> View {
    let kind = match random.below(if depth == 0 { 12 } else { 24 }) {
        0..=6 => NodeKind::Text,
        7 => NodeKind::TextInput,
        8 => NodeKind::Icon,
        9 => NodeKind::Canvas,
        10 => NodeKind::Image,
        11 => NodeKind::Box,
        12..=14 => NodeKind::Row,
        15..=18 => NodeKind::Column,
        19 => NodeKind::Box,
        20 => NodeKind::Flow,
        21 | 22 => NodeKind::Scroll,
        _ => NodeKind::Layer,
    };
    let mut it = match kind {
        NodeKind::Icon => icon(
            random.pick(&["check", "x", "nothing", "panel-left", "chart-bar"]),
            16.0,
        ),
        _ => view(kind),
    };
    for (slot, prop) in SLOTS {
        let is_size = matches!(prop, PropId::Width | PropId::Height);
        let is_leaf = matches!(kind, NodeKind::Canvas | NodeKind::Image | NodeKind::Box);
        if random.one_in(4) || is_size && is_leaf {
            let value = match (is_size && is_leaf, value(random, *prop)) {
                (true, Value::Extent(Extent::Auto)) => {
                    Value::Extent(Extent::Px(8.0 * random.below(12) as f32))
                }
                (_, value) => value,
            };
            it = it.set(*prop, *slot, value);
        }
    }
    match kind {
        NodeKind::Text => {
            it = it.set(PropId::Text, 0, words(random));
            if random.one_in(4) {
                it = it.p(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8));
            }
            if random.one_in(5) {
                it = it.font(700);
            }
            if random.one_in(6) {
                let span = view(NodeKind::Span)
                    .set(PropId::Text, 0, words(random))
                    .p(PropId::Href, string("https://example.com/"));
                it = it.with([span]);
            }
        }
        NodeKind::TextInput => {
            it = it
                .set(PropId::Value, 0, words(random))
                .p(PropId::Placeholder, string("Type here"))
                .on(EventId::Change);
            if random.one_in(2) {
                it = it.yes(PropId::Multiline);
            }
        }
        NodeKind::Image => {
            it = it.p(PropId::Source, Value::Image(ImageRef(1)));
            it = it.p(PropId::Fit, Value::Enum(random.below(Fit::ALL.len()) as u8));
        }
        NodeKind::Scroll if random.one_in(3) => {
            it = it.p(PropId::Axis, Value::Enum(Axis::Horizontal as u8))
        }
        NodeKind::Layer => {
            it = it.p(
                PropId::Anchor,
                Value::Enum(random.below(Anchor::ALL.len()) as u8),
            );
            if random.one_in(3) {
                it = it.yes(PropId::Modal).p(
                    PropId::Scrim,
                    Value::Paint(Paint::Solid(0x0000_0080).into()),
                );
            }
        }
        _ => {}
    }
    if random.one_in(2) {
        it = it.align(*random.pick(&[Align::Start, Align::Center, Align::End, Align::Stretch]));
        it = it.justify(*random.pick(&[
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::Between,
        ]));
    }
    if random.one_in(3) {
        it = it.yes(PropId::Focusable).on(EventId::Click);
        it = it.when(
            Interaction::Hovered,
            &[(PropId::Background, Value::Color(*random.pick(COLORS)))],
        );
    }
    if kind >= NodeKind::Text && kind != NodeKind::Layer {
        return it;
    }
    let count = match kind {
        NodeKind::Scroll => 1,
        _ if depth == 0 => 0,
        _ => random.below(5),
    };
    let children: Vec<View> = (0..count)
        .map(|_| any(random, depth.saturating_sub(1)))
        .collect();
    it.with(children)
}

fn nodes(world: &World) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut work = vec![world.scene.root()];
    while let Some(node) = work.pop() {
        out.extend((node != world.scene.root()).then_some(node));
        work.extend(world.scene.children(node));
    }
    out
}

fn change(world: &mut World, random: &mut Random) -> String {
    let all = nodes(world);
    let (columns, rows) = world.screen.size();
    let any_point = |random: &mut Random| {
        (
            random.below(columns as usize) as i32,
            random.below(rows as usize) as i32,
        )
    };
    let Some(&node) = all.get(random.below(all.len())) else {
        let more = any(random, 2);
        world.add(&more);
        return "something new".into();
    };
    match random.below(16) {
        0..=6 => {
            let (slot, prop) = *random.pick(SLOTS);
            let value = value(random, prop);
            world.scene.set(node, 0, slot, value.clone());
            format!("{node:?} {prop:?} = {value:?}")
        }
        7 => {
            let words = words(random);
            world.scene.set(node, 0, 0, words.clone());
            format!("{node:?} says {words:?}")
        }
        8 => {
            if all.len() > 3 {
                world.scene.remove(node);
            }
            format!("{node:?} is gone")
        }
        9 => {
            let more = any(random, 1);
            let parent = world.scene.parent(node).unwrap_or(world.scene.root());
            let new = match world.scene.kind(parent) {
                Some(NodeKind::Text | NodeKind::Scroll) => return "nothing".into(),
                _ => {
                    let (new, _) = more.build(&mut world.scene);
                    world.scene.insert(parent, new, Some(node));
                    new
                }
            };
            format!("{new:?} is before {node:?}")
        }
        10 | 11 => {
            let (x, y) = any_point(random);
            let delta = Point::new(
                if random.one_in(4) {
                    random.below(80) as f32 - 40.0
                } else {
                    0.0
                },
                random.below(160) as f32 - 80.0,
            );
            let position = Point::new(x as f32 * 8.0 + 3.0, y as f32 * 16.0 + 7.0);
            let (time, modifiers) = (world.now, Default::default());
            world.input(Input::Wheel {
                time,
                position,
                delta,
                precise: true,
                modifiers,
            });
            format!("the wheel at {x}, {y} by {delta:?}")
        }
        12 => {
            let (x, y) = any_point(random);
            world.point_at(x, y);
            format!("the mouse at {x}, {y}")
        }
        13 => {
            let node = random.one_in(4).then_some(node).or(Some(node));
            world.scene.focus(node, true);
            format!("the focus on {node:?}")
        }
        14 => {
            let key = *random.pick(&[
                NamedKey::Tab,
                NamedKey::Down,
                NamedKey::End,
                NamedKey::Right,
                NamedKey::Backspace,
            ]);
            world.key(key);
            world.input(Input::Text("w漢".into()));
            format!("{key:?} and something typed")
        }
        _ => {
            if random.one_in(2) && !world.is_fixed {
                let (columns, rows) = (1 + random.below(50) as i32, 1 + random.below(20) as i32);
                world.resize(columns, rows);
                return format!("{columns} by {rows}");
            }
            if random.one_in(2) {
                world.screen.forget();
                world.terminal.spoil();
            }
            if random.one_in(3) {
                let surface = *random.pick(&[None, Some(0xf8f8_f8ff), Some(0x1212_12ff)]);
                world.put_surface(surface);
                return format!("{surface:?} behind everything");
            }
            "seen afresh".into()
        }
    }
}

/// Plays a random program. With `real`, it is one for a terminal that can do this and keeps its size.
pub fn play(seed: u64, real: Option<Abilities>) -> World {
    let random = &mut Random::new(seed);
    let mut yes = || random.below(4) > 0;
    let mut any_can = Abilities {
        joins: yes(),
        erases_in_color: yes(),
        repeats: yes(),
        margins: yes(),
        slips: false,
    };
    any_can.slips = !any_can.joins && seed.is_multiple_of(2);
    let can = real.unwrap_or(any_can);
    let depth = *random.pick(&[
        Depth::True,
        Depth::True,
        Depth::Indexed,
        Depth::Ansi,
        Depth::None,
    ]);
    let graphics = *random.pick(&[Graphics::None, Graphics::None, Graphics::Kitty]);
    let (columns, rows) = (10 + random.below(40) as i32, 4 + random.below(16) as i32);
    let mut capabilities = capabilities(can);
    capabilities.colors = depth;
    capabilities.graphics = if real.is_some() {
        Graphics::None
    } else {
        graphics
    };
    let in_lines = random.one_in(6) && real.is_none();
    let mut world = World::make(columns, rows, can, capabilities, in_lines);
    world.is_fixed |= real.is_some();
    world.host.image = Some(photo());
    world.host.draw = Some(Box::new(|node, canvas, size: Size| {
        let color = COLORS[3 + format!("{node:?}").len() % 3];
        canvas.fill_rect(
            Rect::new(0.0, 0.0, size.width / 2.0, size.height / 2.0),
            &Paint::Solid(color),
            0.0,
        );
        let stroke = Stroke {
            width: 1.0,
            color: 0xeeee_eeff,
            cap: Cap::Round,
            join: Join::Miter,
            dash: Vec::new(),
            dash_offset: 0.0,
        };
        canvas.line(
            Point::new(0.0, 0.0),
            Point::new(size.width, size.height),
            stroke,
        );
    }));
    if random.one_in(6) {
        world.scene.set_rtl(true);
    }
    let depth = 1 + random.below(4);
    let page = any(random, depth).full_width();
    world.add(&page);
    if random.one_in(2) {
        let more = any(random, 2);
        world.add(&more);
    }
    let mut done = vec!["the first frame".to_owned()];
    let steps = 1 + random.below(12);
    for step in 0..=steps {
        let frame = world.frame();
        let whole = world.afresh();
        if let Some(what) = world.terminal.difference(&whole) {
            super::picture::save("wrong", &world.terminal, &super::picture::DARK);
            super::picture::save("right", &whole, &super::picture::DARK);
            let sent = String::from_utf8_lossy(&world.sent).replace('\x1b', "\n\u{241B}");
            let dump = world.scene.dump(world.scene.root());
            panic!(
                "seed {seed}, step {step}: {what}\nafter {}\n{frame:?}\n{can:?} {depth:?}\n{sent}\n{dump}",
                done.join("\n")
            );
        }
        if step == steps {
            break;
        }
        let changes = 1 + random.below(3);
        for _ in 0..changes {
            done.push(format!("{step}: {}", change(&mut world, random)));
        }
    }
    world
}

/// `MOSAIC_SEEDS`, or those that are usual.
pub fn seeds(usual: Range<u64>) -> Range<u64> {
    let seeds = std::env::var("MOSAIC_SEEDS").ok().and_then(|s| {
        let (from, to) = s.split_once("..")?;
        Some(from.parse().ok()?..to.parse().ok()?)
    });
    seeds.unwrap_or(usual)
}

#[test]
fn small_updates_are_the_same_as_everything() {
    for seed in seeds(0..1500) {
        play(seed, None);
    }
}
