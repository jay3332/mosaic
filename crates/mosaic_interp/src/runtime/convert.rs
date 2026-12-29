//! Values as the scene takes them. Their parts are in the order of `std/core/style.mos`.

use std::rc::Rc;

use mosaic_abi::{Extent, Repeat, ValueKind};
use mosaic_ir::{Program, Ty, TyId};
use mosaic_scene::{
    FillRule, Icon, Motion, Motions, ShadowLayer, Tracks, Transition, Value as Out,
};

use crate::Value;
use crate::drawing::{self, Images};

fn number(value: &Value) -> f32 {
    value.as_float() as f32
}

fn extent(value: &Value) -> Extent {
    let part = || number(&value.as_payload()[0]);
    match value.as_case() {
        0 => Extent::Auto,
        1 => Extent::Hug,
        2 => Extent::Fill(part()),
        3 => Extent::Px(part()),
        _ => Extent::Ratio(part()),
    }
}

/// `Motion`
pub(super) fn motion(value: &Value) -> Motion {
    let parts = value.as_payload();
    let part = |i: usize| number(&parts[i]);
    match value.as_case() {
        0 => Motion::Instant,
        1 => Motion::Curve {
            duration: part(0),
            points: [part(1), part(2), part(3), part(4)],
            delay: part(5),
        },
        2 => Motion::Spring {
            stiffness: part(0),
            damping: part(1),
            mass: part(2),
            delay: part(3),
        },
        _ => Motion::Steps {
            count: parts[0].as_int().clamp(0, u32::MAX.into()) as u32,
            duration: part(1),
            delay: part(2),
        },
    }
}

/// `Motions`. `usual` is for parts without a motion, when there is none for all.
fn motions(value: &Value, usual: Motion) -> Motions {
    let parts = value.as_struct();
    let of = |i: usize| match &parts[i] {
        Value::None => None,
        own => Some(motion(own)),
    };
    let all = of(0).unwrap_or(usual);
    Motions {
        place: of(1).unwrap_or(all),
        size: of(2).unwrap_or(all),
        color: of(3).unwrap_or(all),
        opacity: of(4).unwrap_or(all),
    }
}

/// Which part of a `Transition` is its motion.
const MOTION: usize = 6;

/// Whether a value is a `Transition` that leaves its motion, or that of some part, to the theme.
pub(crate) fn wants_motion(value: &Value) -> bool {
    let Value::Struct(parts) = value else {
        return false;
    };
    match parts.as_slice().get(MOTION) {
        Some(Value::None) => true,
        Some(Value::Struct(own)) => {
            let own = own.as_slice();
            let is_none = |part: &Value| matches!(part, Value::None);
            own.first().is_some_and(is_none) && own.iter().skip(1).any(is_none)
        }
        _ => false,
    }
}

fn transition(value: &Value, usual: Option<Motion>) -> Transition {
    let parts = value.as_struct();
    let part = |i: usize| number(&parts[i]);
    // An `Offset` is a length and a part.
    let offset = |i: usize, of: usize| number(&parts[i].as_struct()[of]);
    Transition {
        opacity: part(0),
        offset_x: offset(1, 0),
        offset_y: offset(2, 0),
        offset_x_part: offset(1, 1),
        offset_y_part: offset(2, 1),
        scale: part(3),
        rotate: part(4),
        collapse: parts[5].as_bool(),
        motion: match &parts[MOTION] {
            Value::None => usual.unwrap_or_default().into(),
            own => motions(own, usual.unwrap_or_default()),
        },
        delay: part(7),
        repeats: match parts[8].as_case() {
            0 => Repeat::Once,
            1 => Repeat::Forever,
            _ => Repeat::BackAndForth,
        },
        with_parent: parts[9].as_bool(),
    }
}

fn shadow(value: &Value) -> Rc<[ShadowLayer]> {
    let layer = |layer: Value| {
        let parts = layer.as_struct();
        let part = |i: usize| number(&parts[i]);
        ShadowLayer {
            x: part(0),
            y: part(1),
            blur: part(2),
            spread: part(3),
            color: parts[4].as_color(),
            inset: parts[5].as_bool(),
        }
    };
    value.as_struct()[0].as_list().iter().map(layer).collect()
}

fn tracks(value: &Value) -> Tracks {
    let parts = value.as_payload();
    let count = |part: &Value| part.as_int().clamp(0, i64::from(u32::MAX)) as u32;
    match value.as_case() {
        0 => Tracks::Count(count(&parts[0])),
        2 => {
            let list = parts[0].as_list();
            Tracks::List(list.iter().map(|item| extent(&item)).collect())
        }
        case => Tracks::Fit {
            min: number(&parts[0]),
            most: count(&parts[1]),
            fills: case == 3,
        },
    }
}

/// All numbers in a value, as [`ValueKind::Numbers`] says.
fn numbers(value: &Value, out: &mut Vec<f32>) {
    match value {
        Value::Bool(is) => out.push(f32::from(u8::from(*is))),
        Value::Int(n) => out.push(*n as f32),
        Value::Color(color) => {
            let parts = color.to_be_bytes();
            out.extend(parts.map(|part| f32::from(part) / 255.0));
        }
        Value::Struct(parts) => parts.iter().for_each(|part| numbers(part, out)),
        Value::Enum(case, parts) => {
            out.push(*case as f32);
            parts.iter().for_each(|part| numbers(part, out));
        }
        Value::List(items) => {
            out.push(items.len() as f32);
            items.iter().for_each(|item| numbers(&item, out));
        }
        other => out.push(number(other)),
    }
}

/// A value of a property in a style or a theme, which last as long as the program.
pub(super) fn lasting(value: &Value, kind: ValueKind, images: &mut Images) -> Out {
    let out = to_scene(value, kind, None, images);
    out.each_image(&mut |image| images.stays(image));
    out
}

/// A value of a property. `none` is unset. `usual` is the motion for a transition that doesn't say its own.
pub(super) fn to_scene(
    value: &Value,
    kind: ValueKind,
    usual: Option<Motion>,
    images: &mut Images,
) -> Out {
    if let Value::None = value {
        return Out::Unset;
    }
    match kind {
        ValueKind::F32 => match value {
            Value::Int(n) => Out::F32(*n as f32),
            other => Out::F32(number(other)),
        },
        ValueKind::I32 => Out::I32(value.as_int().clamp(i32::MIN.into(), i32::MAX.into()) as i32),
        ValueKind::Bool => Out::Bool(value.as_bool()),
        ValueKind::Enum => match value {
            Value::Bool(b) => Out::Enum(u8::from(*b)),
            other => Out::Enum(other.as_case() as u8),
        },
        ValueKind::Color => Out::Color(value.as_color()),
        ValueKind::Extent => match value {
            Value::Float(px) => Out::Extent(Extent::Px(*px as f32)),
            other => Out::Extent(extent(other)),
        },
        ValueKind::Str => Out::Str(value.as_str().clone()),
        ValueKind::Font => Out::Font(Rc::new(drawing::font(value))),
        ValueKind::Paint => match value {
            Value::Color(color) => Out::Color(*color),
            Value::Enum(0, parts) => Out::Color(parts[0].as_color()),
            other => Out::Paint(Rc::new(drawing::paint(other, images))),
        },
        ValueKind::Shadow => Out::Shadow(shadow(value)),
        ValueKind::Motion => match value {
            Value::Struct(_) => Out::Motions(Rc::new(motions(value, Motion::Instant))),
            _ => Out::Motion(Rc::new(motion(value))),
        },
        ValueKind::Transition => Out::Transition(Rc::new(transition(value, usual))),
        ValueKind::Tracks => Out::Tracks(Rc::new(tracks(value))),
        ValueKind::Image => Out::Image(images.of(value.as_image())),
        ValueKind::Icon => {
            let parts = value.as_struct();
            Out::Icon(Rc::new(Icon {
                name: parts[0].as_str().clone(),
                size: number(&parts[1]),
                path: parts[2].as_str().clone(),
                stroke: number(&parts[3]),
                fill_rule: match parts[4].as_case() {
                    1 => FillRule::EvenOdd,
                    _ => FillRule::NonZero,
                },
                mirrored: parts[5].as_bool(),
            }))
        }
        // No view has it yet.
        ValueKind::Loop => Out::Unset,
        ValueKind::Numbers => {
            let mut all = Vec::new();
            numbers(value, &mut all);
            Out::Numbers(all.into())
        }
    }
}

/// How properties take values of a type. Nothing if none does.
pub(super) fn kind_of(program: &Program, ty: TyId) -> Option<ValueKind> {
    Some(
        match program.types.get(crate::cells::underlying(program, ty)) {
            Ty::Bool => ValueKind::Bool,
            Ty::Int(_) => ValueKind::I32,
            Ty::Float | Ty::Float32 | Ty::Dim(_) => ValueKind::F32,
            Ty::Color => ValueKind::Color,
            Ty::Str => ValueKind::Str,
            Ty::Opaque(id) if program.opaques[*id].name.as_str() == "image" => ValueKind::Image,
            Ty::Optional(inner) => return kind_of(program, *inner),
            Ty::Struct(id, _) => {
                let (name, _) = program.lang.structs.iter().find(|(_, known)| known == id)?;
                match name.as_str() {
                    "Font" => ValueKind::Font,
                    "Shadow" => ValueKind::Shadow,
                    "Transition" => ValueKind::Transition,
                    "Motions" => ValueKind::Motion,
                    "IconData" => ValueKind::Icon,
                    _ => return None,
                }
            }
            Ty::Enum(id, _) => {
                let name = program
                    .lang
                    .enums
                    .iter()
                    .find(|(_, known)| known == id)
                    .map(|(name, _)| name.as_str());
                match name {
                    Some("Paint") => ValueKind::Paint,
                    Some("Motion") => ValueKind::Motion,
                    Some("Extent") => ValueKind::Extent,
                    Some("Tracks") => ValueKind::Tracks,
                    _ if program.enums[*id]
                        .cases
                        .iter()
                        .all(|case| case.payload.is_empty()) =>
                    {
                        ValueKind::Enum
                    }
                    _ => return None,
                }
            }
            _ => return None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_take_the_motion_of_the_theme() {
        let offset = |length, part| Value::structure([Value::Float(length), Value::Float(part)]);
        let with = |motion: Value| {
            Value::structure([
                0.5.into(),
                offset(1.0, 0.25),
                offset(2.0, -1.0),
                Value::Float(1.0),
                Value::Float(0.0),
                Value::Bool(true),
                motion,
                Value::Float(30.0),
                Value::case(2, []),
                Value::Bool(false),
            ])
        };
        let mut images = Images::default();
        let usual = Motion::Spring {
            stiffness: 1.0,
            damping: 2.0,
            mass: 3.0,
            delay: 4.0,
        };
        let mut convert = |value: &Value| match to_scene(
            value,
            ValueKind::Transition,
            Some(usual),
            &mut images,
        ) {
            Out::Transition(transition) => (*transition).clone(),
            other => panic!("{other:?}"),
        };
        let theirs = with(Value::None);
        assert!(wants_motion(&theirs));
        let made = convert(&theirs);
        assert_eq!(
            (made.motion, made.repeats, made.collapse),
            (usual.into(), Repeat::BackAndForth, true)
        );
        assert_eq!((made.opacity, made.offset_y, made.delay), (0.5, 2.0, 30.0));
        assert_eq!((made.offset_x_part, made.offset_y_part), (0.25, -1.0));
        let motions = |all: Value, place: Value| {
            with(Value::structure([
                all,
                place,
                Value::None,
                Value::None,
                Value::None,
            ]))
        };
        let own = motions(Value::case(0, []), Value::None);
        assert!(!wants_motion(&own));
        assert_eq!(convert(&own).motion, Motion::Instant.into());
        // Only one part has its own.
        let steps = Value::case(3, [Value::Int(4), Value::Float(200.0), Value::Float(10.0)]);
        let one = motions(Value::None, steps);
        assert!(wants_motion(&one));
        let place = Motion::Steps {
            count: 4,
            duration: 200.0,
            delay: 10.0,
        };
        let wanted = Motions {
            place,
            ..usual.into()
        };
        assert_eq!(convert(&one).motion, wanted);
    }

    #[test]
    fn solid_paints_are_colors() {
        let mut images = Images::default();
        let mut paint = |value: &Value| to_scene(value, ValueKind::Paint, None, &mut images);
        assert_eq!(paint(&Value::case(0, [Value::Color(7)])), Out::Color(7));
        assert_eq!(paint(&Value::None), Out::Unset);
        assert!(matches!(
            paint(&Value::case(
                4,
                [Value::list(vec![Value::case(0, [Value::Color(7)])])]
            )),
            Out::Paint(_)
        ));
    }

    #[test]
    fn numbers_come_one_after_the_other() {
        let mut images = Images::default();
        let mut convert = |value: &Value| to_scene(value, ValueKind::Numbers, None, &mut images);
        let of = |all: &[f32]| Out::Numbers(all.into());
        let place = Value::structure([1.0, 2.0, 3.0].map(Value::Float));
        let sky = Value::case(1, [place.clone()]);
        let whole = Value::structure([sky, Value::Bool(true), Value::Color(0xff00_33ff)]);
        assert_eq!(
            convert(&whole),
            of(&[1.0, 1.0, 2.0, 3.0, 1.0, 1.0, 0.0, 0.2, 1.0])
        );
        let list = Value::list(vec![Value::Int(7), Value::Int(8)]);
        assert_eq!(convert(&list), of(&[2.0, 7.0, 8.0]));
        assert_eq!(convert(&Value::Float(30.0)), of(&[30.0]));
        assert_eq!(convert(&Value::None), Out::Unset);
    }
}
