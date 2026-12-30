//! Random values for every property, and styles made of them.

use std::rc::Rc;

use mosaic_abi::{Anchor, Extent, Interaction, NodeKind, PropId, Repeat, ValueKind};

use super::super::string;
use crate::test_util::Random;
use crate::{
    Cond, Font, Icon, ImageRef, Motion, Motions, Paint, ShadowLayer, Stop, StyleDef, StyleRule,
    StyleValue, Tracks, Transition, Value,
};

pub(super) const COLORS: [u32; 8] = [
    0xe548_4dff,
    0x30a4_6cff,
    0x0090_ffff,
    0xffc5_3dc0,
    0x8e4e_c680,
    0x0000_00ff,
    0xffff_ffff,
    0,
];

const TEXTS: [&str; 9] = [
    "",
    "g",
    "Hello",
    "A longer text that has to wrap",
    "שלום עולם",
    "Tiny\nlines",
    "mixed שלום text",
    "👩‍👩‍👧 e\u{301}",
    " \t ",
];

/// Numbers that no program should come up with, and that nothing may break on.
const WILD: [f32; 12] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    f32::MIN_POSITIVE,
    -1.0,
    0.0,
    -0.0,
    1e9,
    -1e9,
    1e-9,
];

pub(super) fn pick<T: Clone>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize].clone()
}

/// True in one of `n` cases.
pub(super) fn one_in(random: &mut Random, n: u32) -> bool {
    random.below(n) == 0
}

pub(super) fn text(random: &mut Random) -> Value {
    string(pick(random, &TEXTS))
}

pub(super) fn wild(random: &mut Random) -> f32 {
    pick(random, &WILD)
}

/// Something of a motion that makes no sense, but isn't only very slow: such a one never comes to rest while anybody waits for it.
fn wild_time(random: &mut Random) -> f32 {
    match wild(random) {
        v if (1e4..=f32::MAX).contains(&v) => 1e4,
        v => v,
    }
}

pub(super) fn motion(random: &mut Random, any: bool) -> Motion {
    let r = random;
    let delay = pick(r, &[0.0, 0.0, 0.0, 50.0, 300.0]);
    match r.below(8) {
        0 => Motion::Instant,
        7 => Motion::Steps {
            count: pick(r, &[0, 1, 4, u32::MAX]),
            duration: if any { wild_time(r) } else { 200.0 },
            delay,
        },
        1..=3 => Motion::Curve {
            duration: pick(r, &[0.0, 16.0, 100.0, 300.0, 1000.0]),
            points: pick(
                r,
                &[
                    [0.0, 0.0, 1.0, 1.0],
                    [0.2, 0.0, 0.0, 1.0],
                    [0.3, 1.6, 0.6, 1.0],
                ],
            ),
            delay,
        },
        4..=5 => Motion::Spring {
            stiffness: pick(r, &[100.0, 300.0]),
            damping: pick(r, &[10.0, 30.0, 60.0]),
            mass: 1.0,
            delay,
        },
        _ if any => match r.below(2) {
            0 => Motion::Curve {
                duration: wild_time(r),
                points: [wild(r), wild(r), wild(r), wild(r)],
                delay: wild_time(r),
            },
            _ => Motion::Spring {
                stiffness: wild_time(r),
                damping: wild_time(r),
                mass: wild_time(r),
                delay: wild_time(r),
            },
        },
        _ => Motion::Instant,
    }
}

fn motions(random: &mut Random, any: bool) -> Motions {
    let r = random;
    if one_in(r, 2) {
        return motion(r, any).into();
    }
    Motions {
        place: motion(r, any),
        size: motion(r, any),
        color: motion(r, any),
        opacity: motion(r, any),
    }
}

fn transition(random: &mut Random, any: bool) -> Transition {
    let r = random;
    let mut made = Transition {
        opacity: pick(r, &[0.0, 0.0, 0.5, 1.0]),
        offset_x: pick(r, &[0.0, 0.0, 12.0, -30.0]),
        offset_y: pick(r, &[0.0, 0.0, 8.0, -20.0]),
        offset_x_part: pick(r, &[0.0, 0.0, 0.0, 1.0]),
        offset_y_part: pick(r, &[0.0, 0.0, 0.0, -0.5]),
        scale: pick(r, &[1.0, 1.0, 0.5, 0.0]),
        rotate: pick(r, &[0.0, 0.0, 0.0, 45.0]),
        collapse: one_in(r, 3),
        motion: motions(r, any),
        delay: pick(r, &[0.0, 0.0, 30.0]),
        repeats: match r.below(12) {
            0 => Repeat::Forever,
            1 => Repeat::BackAndForth,
            _ => Repeat::Once,
        },
        with_parent: one_in(r, 3),
    };
    if any && one_in(r, 4) {
        let odd = wild(r);
        match r.below(6) {
            0 => made.opacity = odd,
            1 => made.offset_x = odd,
            2 => made.offset_y = odd,
            3 => made.scale = odd,
            4 => made.rotate = odd,
            _ => made.delay = wild_time(r),
        }
    }
    made
}

fn paint(random: &mut Random, any: bool) -> Value {
    let r = random;
    let at = |r: &mut Random| {
        if any && one_in(r, 6) {
            wild(r)
        } else {
            r.below(5) as f32 / 4.0
        }
    };
    let stops: Vec<Stop> = (0..r.below(4))
        .map(|_| Stop {
            color: pick(r, &COLORS),
            at: at(r),
        })
        .collect();
    let made = match r.below(16) {
        0 => Paint::Linear {
            angle: r.below(360) as f32,
            stops,
        },
        1 => Paint::Layers(vec![
            Paint::Radial {
                x: at(r),
                y: at(r),
                radius: at(r),
                stops,
            },
            Paint::Solid(pick(r, &COLORS)),
        ]),
        2 => Paint::Conic {
            x: at(r),
            y: at(r),
            angle: 20.0,
            stops,
        },
        3 => Paint::Picture(ImageRef(r.below(4))),
        _ => return Value::Color(pick(r, &COLORS)),
    };
    Value::Paint(Rc::new(made))
}

/// A value for a property of a view of some kind, `Unset` if it means nothing there. With `any`, also what makes no
/// sense.
pub(super) fn value(random: &mut Random, prop: PropId, kind: NodeKind, any: bool) -> Value {
    use PropId as P;
    let r = random;
    if one_in(r, 4) {
        return Value::Unset;
    }
    let f = Value::F32;
    if any && one_in(r, 8) {
        match prop.kind() {
            ValueKind::F32 => return f(wild(r)),
            ValueKind::I32 => return Value::I32(pick(r, &[i32::MIN, i32::MAX, -1, 0, 1, 70_000])),
            ValueKind::Enum => return Value::Enum(r.below(256) as u8),
            ValueKind::Extent => {
                let v = wild(r);
                return Value::Extent(pick(r, &[Extent::Px(v), Extent::Fill(v), Extent::Ratio(v)]));
            }
            // Something of another kind.
            _ if one_in(r, 6) => return Value::I32(7),
            _ => {}
        }
    }
    let texts = matches!(kind, NodeKind::Text | NodeKind::Span);
    match prop {
        P::Width | P::Height => Value::Extent(match r.below(10) {
            0..=1 => Extent::Fill(1.0 + r.below(2) as f32),
            2 => Extent::Ratio(0.25 * r.below(6) as f32),
            3 => Extent::Hug,
            4 => Extent::Px(0.0),
            _ => Extent::Px(r.below(900) as f32 / 7.0),
        }),
        // The second line is the same limit where it isn't a length.
        P::MinWidth | P::MaxWidth | P::MinHeight | P::MaxHeight if one_in(r, 3) => f(f32::NAN),
        P::MinWidth | P::MaxWidth | P::MinHeight | P::MaxHeight => f(r.below(120) as f32),
        P::MinWidthSize | P::MaxWidthSize | P::MinHeightSize | P::MaxHeightSize => {
            Value::Extent(match r.below(4) {
                0 => Extent::Hug,
                1 => Extent::Auto,
                _ => Extent::Ratio(0.25 * r.below(6) as f32),
            })
        }
        P::Fill => f(r.below(3) as f32),
        P::Aspect => f(0.5 + r.below(4) as f32 / 2.0),
        P::OffsetX | P::OffsetY => f(r.below(80) as f32 / 3.0 - 13.0),
        P::OffsetXPart | P::OffsetYPart => f(r.below(5) as f32 / 4.0 - 0.5),
        P::Z => Value::I32(r.below(4) as i32 - 1),
        P::ColumnSpan if one_in(r, 5) => Value::I32(i32::MAX),
        P::ColumnSpan | P::RowSpan => Value::I32(1 + r.below(3) as i32),
        P::PadTop | P::PadEnd | P::PadBottom | P::PadStart | P::Gap | P::LineGap => {
            f(r.below(40) as f32 / 3.0)
        }
        P::BorderTop | P::BorderEnd | P::BorderBottom | P::BorderStart => f(r.below(4) as f32),
        P::Background | P::Scrim => paint(r, any),
        P::RadiusTopStart | P::RadiusTopEnd | P::RadiusBottomEnd | P::RadiusBottomStart => {
            f(r.below(20) as f32)
        }
        P::Opacity => f(r.below(5) as f32 / 4.0),
        P::Blur if one_in(r, 5) => f(r.below(4) as f32),
        P::BackdropBlur if one_in(r, 3) => f(r.below(8) as f32),
        P::Scale if one_in(r, 3) => f(r.below(7) as f32 / 4.0),
        P::Rotate if one_in(r, 3) => f(r.below(360) as f32),
        P::Blur | P::BackdropBlur | P::Scale | P::Rotate => Value::Unset,
        P::ValueNow | P::ValueMin | P::ValueMax => f(r.below(10) as f32),
        P::StrokeWidth => f(r.below(4) as f32),
        P::Columns => Value::Tracks(Rc::new(match r.below(3) {
            0 => Tracks::Count(r.below(5)),
            1 => Tracks::Fit {
                min: 10.0 + r.below(60) as f32,
                most: r.below(4),
                fills: r.below(2) == 0,
            },
            _ => Tracks::List(vec![Extent::Px(30.0), Extent::Fill(1.0), Extent::Hug]),
        })),
        P::Rows => Value::Tracks(Rc::new(Tracks::List(
            (0..r.below(4))
                .map(|_| match r.below(3) {
                    0 => Extent::Px(r.below(60) as f32),
                    1 => Extent::Fill(1.0),
                    _ => Extent::Hug,
                })
                .collect(),
        ))),
        P::Shadow => {
            let layers: Vec<ShadowLayer> = (0..r.below(3))
                .map(|_| ShadowLayer {
                    x: r.below(10) as f32 - 5.0,
                    y: r.below(10) as f32,
                    blur: if any && one_in(r, 6) {
                        wild(r)
                    } else {
                        r.below(20) as f32
                    },
                    spread: r.below(6) as f32 - 3.0,
                    color: 0x0000_0060,
                    inset: one_in(r, 4),
                })
                .collect();
            Value::Shadow(layers.into())
        }
        P::Font => {
            let size = 6.0 + r.below(8) as f32 * 2.0;
            Value::Font(Rc::new(Font {
                family: pick(r, &["system", "system_mono", "nowhere"]).into(),
                size: if any && one_in(r, 5) { wild(r) } else { size },
                line: if any && one_in(r, 5) {
                    wild(r)
                } else {
                    size * 1.4
                },
                weight: pick(r, &[400, 700, 0]),
                tracking: pick(r, &[0.0, 0.0, 1.5]),
                words: pick(r, &[0.0, 0.0, 2.5]),
                italic: one_in(r, 4),
                tabular: one_in(r, 4),
                ligatures: !one_in(r, 4),
            }))
        }
        P::Text if texts => text(r),
        P::MaxLines if kind == NodeKind::Text => Value::I32(r.below(3) as i32),
        P::Overflow if kind == NodeKind::Text => Value::Enum(r.below(3) as u8),
        P::Text | P::MaxLines | P::Overflow => Value::Unset,
        P::Wrap => Value::Enum(r.below(3) as u8),
        P::TextDirection | P::Direction => Value::Enum(r.below(2) as u8),
        P::Raise if any && one_in(r, 5) => f(wild(r)),
        P::Raise => f(r.below(12) as f32 - 4.0),
        P::Underline | P::Strikethrough | P::Selectable if texts => Value::Bool(one_in(r, 2)),
        P::Value | P::Placeholder if kind == NodeKind::TextInput => text(r),
        P::MaxLength => Value::I32(r.below(8) as i32),
        P::SelectionStart if kind == NodeKind::TextInput && one_in(r, 3) => {
            Value::I32(r.below(8) as i32)
        }
        P::SelectionStart => Value::Unset,
        P::SelectionEnd => Value::I32(r.below(8) as i32),
        P::Source if kind == NodeKind::Image => Value::Image(ImageRef(r.below(4))),
        P::Data if kind == NodeKind::Icon => Value::Icon(Rc::new(Icon {
            name: "check".into(),
            size: pick(r, &[24.0, 0.0]),
            path: pick(r, &["M4 12l5 5L20 6", "M3 3h18v18h-18z", "", "nonsense"]).into(),
            stroke: pick(r, &[2.0, 0.0]),
            fill_rule: pick(r, &[crate::FillRule::NonZero, crate::FillRule::EvenOdd]),
            mirrored: one_in(r, 2),
        })),
        P::Animate if one_in(r, 3) => Value::Motions(Rc::new(motions(r, any))),
        P::Animate => Value::Motion(Rc::new(motion(r, any))),
        P::Enter | P::Exit => Value::Transition(Rc::new(transition(r, any))),
        P::Shared => string(pick(r, &["", "a", "b"])),
        P::Id | P::Label | P::Hint | P::ValueText => string(pick(r, &["", "one", "two"])),
        P::Href => string(pick(r, &["", "/there"])),
        P::Level => Value::I32(r.below(4) as i32),
        P::TabIndex => Value::I32(r.below(4) as i32 - 1),
        P::Anchor => Value::Enum(r.below(Anchor::ALL.len() as u32) as u8),
        // They hide a lot, so they are rare.
        P::Disabled | P::Hidden | P::Modal | P::Clip => Value::Bool(one_in(r, 4)),
        // Lists are made by hand.
        P::Lazy => Value::Unset,
        // These do something when they change, so a new scene is somewhere else.
        P::ScrollGoal | P::ScrollX | P::ScrollY | P::ScrollName | P::ScrollAlign => Value::Unset,
        P::Focusable | P::Autofocus | P::Selected | P::HoverOnly | P::StickToEnd => {
            Value::Bool(one_in(r, 2))
        }
        P::Multiline | P::Secure | P::ReadOnly => Value::Bool(one_in(r, 3)),
        _ => match prop.kind() {
            ValueKind::Color => Value::Color(pick(r, &COLORS)),
            ValueKind::Enum => Value::Enum(r.below(5) as u8),
            ValueKind::Bool => Value::Bool(one_in(r, 2)),
            _ => Value::Unset,
        },
    }
}

/// What a new view has set, so that there is something to see.
pub(super) const FIRST: &[PropId] = &[
    PropId::Text,
    PropId::Value,
    PropId::Data,
    PropId::Source,
    PropId::Anchor,
    PropId::Width,
    PropId::Height,
    PropId::Background,
];

/// What changes neither boxes nor what is hit.
const HARMLESS: &[PropId] = &[
    PropId::Background,
    PropId::BorderTopColor,
    PropId::BorderEndColor,
    PropId::BorderBottomColor,
    PropId::BorderStartColor,
    PropId::Color,
    PropId::Opacity,
    PropId::Shadow,
    PropId::FocusRing,
    PropId::Animate,
];

/// Styles that views share, with tokens and rules. Without `any`, what a view looks like never changes what is under the
/// pointer, nor the size of anything.
pub(super) fn styles(random: &mut Random, any: bool) -> Vec<StyleDef> {
    let r = random;
    let entries = |r: &mut Random, count: u32, props: &[PropId]| {
        let mut values: Vec<(PropId, StyleValue)> = Vec::new();
        for _ in 0..r.below(count + 1) {
            let prop = pick(r, props);
            if values.iter().any(|(p, _)| *p == prop) {
                continue;
            }
            let colors = matches!(prop.kind(), ValueKind::Color | ValueKind::Paint);
            let value = if colors && one_in(r, 2) {
                StyleValue::Token(r.below(5))
            } else if prop == PropId::Font && one_in(r, 3) {
                StyleValue::Token(5)
            } else {
                StyleValue::Const(value(r, prop, NodeKind::Box, false))
            };
            values.push((prop, value));
        }
        values.sort_by_key(|(p, _)| *p);
        values
    };
    (0..10)
        .map(|n| {
            let base = entries(r, 5, PropId::ALL);
            let rules = (0..n % 4)
                .map(|_| {
                    let conds = [
                        Cond::Interaction(Interaction::Hovered),
                        Cond::Interaction(Interaction::Pressed),
                        Cond::Interaction(Interaction::Focused),
                        Cond::Interaction(Interaction::FocusVisible),
                        Cond::Interaction(Interaction::Disabled),
                        Cond::Interaction(Interaction::Selected),
                        Cond::Dark,
                        Cond::ReducedMotion,
                        Cond::WindowWidth(0.0, 180.0),
                        Cond::SelfWidth(0.0, 60.0),
                    ];
                    let mut cond = pick(r, &conds);
                    let settled = matches!(
                        cond,
                        Cond::Dark | Cond::ReducedMotion | Cond::WindowWidth(..)
                    );
                    match r.below(4) {
                        0 => cond = Cond::Not(Box::new(cond)),
                        1 => {
                            let other = pick(r, &[Cond::Dark, Cond::ReducedMotion]);
                            cond = Cond::Any(vec![other, cond]);
                        }
                        _ => {}
                    }
                    // A size that depends on itself is no program.
                    let loops = matches!(&cond, Cond::SelfWidth(..))
                        || format!("{cond:?}").contains("SelfWidth");
                    let all = settled || (any && !loops);
                    let props = if all { PropId::ALL } else { HARMLESS };
                    let mut values = entries(r, 3, props);
                    // What it is about can't depend on itself either.
                    values.retain(|(p, _)| *p != PropId::Disabled && *p != PropId::Selected);
                    StyleRule { cond, values }
                })
                .collect();
            StyleDef { base, rules }
        })
        .collect()
}
