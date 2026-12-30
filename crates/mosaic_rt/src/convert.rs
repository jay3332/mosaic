//! Values of the program as the scene takes them.

use std::ffi::c_void;
use std::rc::Rc;

use mosaic_abi::{Extent, Part, Repeat, TextAlign, ValueKind};
use mosaic_scene as scene;
use scene::{Cap, ImageRef, Join, Path, Str, Value};

use crate::abi::{self, List, TextRef};
use crate::core::{borrow, keep};

pub(crate) fn point(p: abi::Point) -> scene::Point {
    scene::Point::new(p.x as f32, p.y as f32)
}

pub(crate) fn rect(r: &abi::Rect) -> scene::Rect {
    scene::Rect::new(r.x as f32, r.y as f32, r.width as f32, r.height as f32)
}

/// Kinds of extent have the same order on both sides.
pub(crate) fn extent(tag: u8, value: f32) -> Extent {
    match tag {
        0 => Extent::Auto,
        1 => Extent::Hug,
        2 => Extent::Fill(value),
        3 => Extent::Px(value),
        _ => Extent::Ratio(value),
    }
}

pub(crate) fn align(case: u32) -> TextAlign {
    TextAlign::from_u8(case as u8).unwrap_or(TextAlign::Start)
}

/// `Font`
///
/// # Safety
/// It is one of the program, like everything in the functions below.
pub(crate) unsafe fn font(f: &abi::Font) -> scene::Font {
    scene::Font {
        // SAFETY: the caller promises it.
        family: unsafe { keep(f.family) },
        size: f.size as f32,
        line: f.line as f32,
        weight: f.weight.clamp(1, 1000) as u16,
        tracking: f.tracking as f32,
        words: 0.0,
        italic: f.italic,
        tabular: f.tabular,
        ligatures: f.ligatures,
    }
}

/// `image`, where null is none.
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn image(image: *const abi::Image) -> ImageRef {
    // SAFETY: the caller promises it. Constant pictures are null too.
    ImageRef(unsafe { image.as_ref() }.map_or(0, |image| image.number))
}

unsafe fn stops(list: *const List<abi::Stop>) -> Vec<scene::Stop> {
    let stop = |s: &abi::Stop| scene::Stop {
        color: s.color,
        at: s.at as f32,
    };
    // SAFETY: the caller promises it.
    unsafe { List::items(list) }.iter().map(stop).collect()
}

/// `Paint`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn paint(p: &abi::Paint) -> scene::Paint {
    // SAFETY: the tag says which part of the union is there.
    unsafe {
        match p.tag {
            0 => scene::Paint::Solid(p.value.solid),
            1 => scene::Paint::Linear {
                angle: p.value.linear.angle as f32,
                stops: stops(p.value.linear.stops),
            },
            2 => scene::Paint::Radial {
                x: p.value.round.x as f32,
                y: p.value.round.y as f32,
                radius: p.value.round.reach as f32,
                stops: stops(p.value.round.stops),
            },
            3 => scene::Paint::Conic {
                x: p.value.round.x as f32,
                y: p.value.round.y as f32,
                angle: p.value.round.reach as f32,
                stops: stops(p.value.round.stops),
            },
            4 => scene::Paint::Layers(
                List::items(p.value.layers)
                    .iter()
                    .map(|layer| paint(layer))
                    .collect(),
            ),
            _ => scene::Paint::Picture(image(p.value.picture)),
        }
    }
}

/// `Paint` as a value of a property.
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn paint_value(p: &abi::Paint) -> Value {
    // SAFETY: the caller promises it.
    match unsafe { paint(p) } {
        scene::Paint::Solid(color) => Value::Color(color),
        other => Value::Paint(Rc::new(other)),
    }
}

/// `Motion`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn motion(m: &abi::Motion) -> scene::Motion {
    // SAFETY: the tag says which part of the union is there.
    unsafe {
        match m.tag {
            1 => {
                let [duration, x1, y1, x2, y2, delay] = m.value.curve.map(|part| part as f32);
                scene::Motion::Curve {
                    duration,
                    points: [x1, y1, x2, y2],
                    delay,
                }
            }
            2 => {
                let [stiffness, damping, mass, delay] = m.value.spring.map(|part| part as f32);
                scene::Motion::Spring {
                    stiffness,
                    damping,
                    mass,
                    delay,
                }
            }
            3 => scene::Motion::Steps {
                count: m.value.steps.count.max(0) as u32,
                duration: m.value.steps.duration as f32,
                delay: m.value.steps.delay as f32,
            },
            _ => scene::Motion::Instant,
        }
    }
}

/// `Motions`. `usual` is for parts without a motion, when there is none for all.
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn motions(m: &abi::Motions, usual: scene::Motion) -> scene::Motions {
    // SAFETY: the caller promises it.
    let of = |part: &abi::Opt<abi::Motion>| part.get().map(|own| unsafe { motion(own) });
    let all = of(&m.all).unwrap_or(usual);
    scene::Motions {
        place: of(&m.place).unwrap_or(all),
        size: of(&m.size).unwrap_or(all),
        color: of(&m.color).unwrap_or(all),
        opacity: of(&m.opacity).unwrap_or(all),
    }
}

/// Which parts of a transition leave their motion to the theme, in the order of [`Part::ALL`].
pub(crate) fn missing_motions(t: &abi::Transition) -> [bool; Part::ALL.len()] {
    match t.motion.get() {
        None => [true; Part::ALL.len()],
        Some(m) => Part::ALL.map(|part| {
            let own = match part {
                Part::Place => &m.place,
                Part::Size => &m.size,
                Part::Color => &m.color,
                Part::Opacity => &m.opacity,
            };
            !m.all.has && !own.has
        }),
    }
}

/// Whether a transition leaves any motion to the theme.
pub(crate) fn wants_motion(t: &abi::Transition) -> bool {
    missing_motions(t).contains(&true)
}

/// `Transition`. `usual` is the motion for all that it doesn't have its own for.
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn transition(t: &abi::Transition, usual: scene::Motion) -> scene::Transition {
    scene::Transition {
        opacity: t.opacity as f32,
        offset_x: t.offset_x.length as f32,
        offset_y: t.offset_y.length as f32,
        offset_x_part: t.offset_x.part as f32,
        offset_y_part: t.offset_y.part as f32,
        scale: t.scale as f32,
        rotate: t.rotate as f32,
        collapse: t.collapse,
        motion: match t.motion.get() {
            // SAFETY: the caller promises it.
            Some(own) => unsafe { motions(own, usual) },
            None => usual.into(),
        },
        delay: t.delay as f32,
        repeats: Repeat::from_u8(t.repeats).unwrap_or(Repeat::Once),
        with_parent: t.with_parent,
    }
}

/// `Shadow`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn shadow(s: &abi::Shadow) -> Rc<[scene::ShadowLayer]> {
    let layer = |l: &abi::ShadowLayer| scene::ShadowLayer {
        x: l.x as f32,
        y: l.y as f32,
        blur: l.blur as f32,
        spread: l.spread as f32,
        color: l.color,
        inset: l.inset,
    };
    // SAFETY: the caller promises it.
    unsafe { List::items(s.layers) }.iter().map(layer).collect()
}

/// `Tracks`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn tracks(t: &abi::Tracks) -> scene::Tracks {
    // SAFETY: the tag says which part of the union is there.
    unsafe {
        match t.tag {
            0 => scene::Tracks::Count(t.value.count.max(0) as u32),
            1 | 3 => scene::Tracks::Fit {
                min: t.value.fit.min as f32,
                most: t.value.fit.most.max(0) as u32,
                fills: t.tag == 3,
            },
            _ => scene::Tracks::List(
                List::items(t.value.list)
                    .iter()
                    .map(|e| extent(e.tag, e.value as f32))
                    .collect(),
            ),
        }
    }
}

/// `FillRule`
pub(crate) fn fill_rule(rule: u32) -> scene::FillRule {
    match rule {
        1 => scene::FillRule::EvenOdd,
        _ => scene::FillRule::NonZero,
    }
}

/// `IconData`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn icon(i: &abi::Icon) -> scene::Icon {
    // SAFETY: the caller promises it.
    unsafe {
        scene::Icon {
            name: keep(i.name),
            size: i.size as f32,
            path: keep(i.path),
            stroke: i.stroke as f32,
            fill_rule: fill_rule(i.fill_rule.into()),
            mirrored: i.mirrored,
        }
    }
}

/// `Stroke`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn stroke(s: &abi::Stroke) -> scene::Stroke {
    scene::Stroke {
        width: s.width as f32,
        color: s.color,
        cap: match s.cap {
            0 => Cap::Butt,
            1 => Cap::Round,
            _ => Cap::Square,
        },
        join: match s.join {
            0 => Join::Miter,
            1 => Join::Round,
            _ => Join::Bevel,
        },
        // SAFETY: the caller promises it.
        dash: unsafe { List::items(s.dash) }
            .iter()
            .map(|&length| length as f32)
            .collect(),
        dash_offset: s.dash_offset as f32,
    }
}

/// The items of a `List<Sprite>`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn sprites(list: *const List<abi::Sprite>) -> Vec<scene::Sprite> {
    let sprite = |s: &abi::Sprite| scene::Sprite {
        rect: rect(&s.rect),
        part: s.part.get().map(rect),
        mirrored: s.mirrored,
        rotate: s.rotate as f32,
        opacity: s.opacity as f32,
        tint: s.tint,
    };
    // SAFETY: the caller promises it.
    unsafe { List::items(list) }.iter().map(sprite).collect()
}

/// The commands of a `Path`
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn path(commands: *const List<abi::PathCommand>) -> Path {
    let mut path = Path::new();
    // SAFETY: the caller promises it.
    for command in unsafe { List::items(commands) } {
        let at = |i: usize| {
            let p = command.points[i];
            mosaic_paint::Point::new(p.x as f32, p.y as f32)
        };
        match command.tag {
            0 => path.move_to(at(0)),
            1 => path.line_to(at(0)),
            2 => path.quad_to(at(0), at(1)),
            3 => path.cubic_to(at(0), at(1), at(2)),
            _ => path.close(),
        }
    }
    path
}

/// The value in a [`Prop`](abi::Prop) itself.
pub(crate) fn small(kind: ValueKind, tag: u8, bits: u32) -> Value {
    match kind {
        ValueKind::F32 => Value::F32(f32::from_bits(bits)),
        ValueKind::I32 => Value::I32(bits as i32),
        ValueKind::Bool => Value::Bool(bits != 0),
        ValueKind::Enum => Value::Enum(bits as u8),
        ValueKind::Color | ValueKind::Paint => Value::Color(bits),
        ValueKind::Extent => Value::Extent(extent(tag, f32::from_bits(bits))),
        // The number of columns of a grid fits too.
        ValueKind::Tracks => Value::Tracks(Rc::new(scene::Tracks::Count(bits))),
        // Everything else is a constant of its own.
        _ => Value::Unset,
    }
}

/// A constant of the program. Transitions without a motion of their own are instant here. `tag` is that of the property: 1 if a motion is a
/// `Motions`.
///
/// # Safety
/// `at` points to what the kind says: a string or picture itself, and otherwise the struct.
pub(crate) unsafe fn large(kind: ValueKind, tag: u8, at: *const c_void) -> Value {
    if at.is_null() {
        return Value::Unset;
    }
    // SAFETY: the caller promises it.
    unsafe {
        match kind {
            ValueKind::Str => Value::Str(str_of(at.cast_mut().cast())),
            ValueKind::Font => Value::Font(Rc::new(font(&*at.cast()))),
            ValueKind::Paint | ValueKind::Color => paint_value(&*at.cast()),
            ValueKind::Shadow => Value::Shadow(shadow(&*at.cast())),
            ValueKind::Motion if tag == 1 => {
                Value::Motions(Rc::new(motions(&*at.cast(), scene::Motion::Instant)))
            }
            ValueKind::Motion => Value::Motion(Rc::new(motion(&*at.cast()))),
            ValueKind::Transition => {
                Value::Transition(Rc::new(transition(&*at.cast(), scene::Motion::Instant)))
            }
            ValueKind::Tracks => Value::Tracks(Rc::new(tracks(&*at.cast()))),
            ValueKind::Image => Value::Image(image(at.cast())),
            ValueKind::Icon => Value::Icon(Rc::new(icon(&*at.cast()))),
            ValueKind::Numbers => {
                let numbers = &*at.cast::<abi::Numbers>();
                Value::Numbers(abi::slice(numbers.at, numbers.count as usize).into())
            }
            _ => Value::Unset,
        }
    }
}

unsafe fn str_of(text: TextRef) -> Str {
    // SAFETY: the caller promises a string.
    unsafe { keep(text) }
}

/// A list of strings that the program lends.
///
/// # Safety
/// See [`font`].
pub(crate) unsafe fn strings(list: *const List<TextRef>) -> Vec<String> {
    // SAFETY: the caller promises it.
    unsafe { List::items(list) }
        .iter()
        .map(|&text| unsafe { borrow(text) }.to_owned())
        .collect()
}
