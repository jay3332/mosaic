//! Values between two others.
//!
//! A value that can move comes down to a list of numbers. Colors are four of them: each part multiplied by the opacity,
//! and the opacity, all from 0 to 255.

use std::rc::Rc;

use mosaic_abi::{Extent, Kept, PropId};

use crate::{Paint, ShadowLayer, Stop, Value};
use mosaic_motion::Leg;

/// Finds the numbers on the way from one value to another. `None` if there is nothing between them.
///
/// Also returns a value of the kind that all values on the way have, for [`join`].
pub(super) fn pair(from: &Value, to: &Value) -> Option<(Value, Vec<Leg>)> {
    let mut legs = Vec::new();
    let mut add = |a: f32, b: f32| legs.push(Leg::new(a, b, 0.0));
    let like = match (from, to) {
        (Value::F32(a), Value::F32(b)) => {
            add(*a, *b);
            to.clone()
        }
        (Value::Color(a), Value::Color(b)) => {
            colors(*a, *b, &mut add);
            to.clone()
        }
        (Value::Extent(a), Value::Extent(b)) => {
            let (a, b) = match (*a, *b) {
                (Extent::Px(a), Extent::Px(b))
                | (Extent::Ratio(a), Extent::Ratio(b))
                | (Extent::Fill(a), Extent::Fill(b)) => (a, b),
                _ => return None,
            };
            add(a, b);
            to.clone()
        }
        (Value::Paint(a), Value::Paint(b)) => {
            paints(a, b, &mut add).then_some(())?;
            to.clone()
        }
        (Value::Shadow(_) | Value::Unset, Value::Shadow(_) | Value::Unset) => {
            let (a, b) = (layers(from), layers(to));
            if a.iter().zip(b).any(|(a, b)| a.inset != b.inset) {
                return None;
            }
            const NOTHING: ShadowLayer = ShadowLayer {
                x: 0.0,
                y: 0.0,
                blur: 0.0,
                spread: 0.0,
                color: 0,
                inset: false,
            };
            for n in 0..a.len().max(b.len()) {
                let (a, b) = (a.get(n).unwrap_or(&NOTHING), b.get(n).unwrap_or(&NOTHING));
                add(a.x, b.x);
                add(a.y, b.y);
                add(a.blur, b.blur);
                add(a.spread, b.spread);
                colors(a.color, b.color, &mut add);
            }
            if a.len() > b.len() { from } else { to }.clone()
        }
        _ => return None,
    };
    let finite = |leg: &Leg| leg.from.is_finite() && leg.to.is_finite();
    (!legs.is_empty() && legs.iter().all(finite)).then_some((like, legs))
}

fn layers(value: &Value) -> &[ShadowLayer] {
    match value {
        Value::Shadow(layers) => layers,
        _ => &[],
    }
}

/// The parts of a color.
fn split(color: u32) -> [f32; 4] {
    let [r, g, b, a] = color.to_be_bytes().map(f32::from);
    [r * a / 255.0, g * a / 255.0, b * a / 255.0, a]
}

fn colors(a: u32, b: u32, add: &mut impl FnMut(f32, f32)) {
    for (a, b) in split(a).into_iter().zip(split(b)) {
        add(a, b);
    }
}

/// False if there is nothing between them.
fn paints(a: &Paint, b: &Paint, add: &mut impl FnMut(f32, f32)) -> bool {
    let mut each = |a: &[Stop], b: &[Stop]| {
        for (a, b) in a.iter().zip(b) {
            colors(a.color, b.color, add);
            add(a.at, b.at);
        }
        a.len() == b.len()
    };
    match (a, b) {
        (Paint::Solid(a), Paint::Solid(b)) => {
            colors(*a, *b, add);
            true
        }
        (
            Paint::Linear { angle, stops },
            Paint::Linear {
                angle: to_angle,
                stops: to,
            },
        ) => {
            let same = each(stops, to);
            add(*angle, *to_angle);
            same
        }
        (
            Paint::Radial {
                x,
                y,
                radius,
                stops,
            },
            Paint::Radial {
                x: to_x,
                y: to_y,
                radius: to_radius,
                stops: to,
            },
        ) => {
            let same = each(stops, to);
            add(*x, *to_x);
            add(*y, *to_y);
            add(*radius, *to_radius);
            same
        }
        (
            Paint::Conic { x, y, angle, stops },
            Paint::Conic {
                x: to_x,
                y: to_y,
                angle: to_angle,
                stops: to,
            },
        ) => {
            let same = each(stops, to);
            add(*x, *to_x);
            add(*y, *to_y);
            add(*angle, *to_angle);
            same
        }
        (Paint::Layers(a), Paint::Layers(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| paints(a, b, add))
        }
        (Paint::Picture(a), Paint::Picture(b)) => a == b,
        _ => false,
    }
}

/// The numbers on the way between two values of a thing in space.
pub(crate) struct Numbers {
    /// Where each of them stands, and how it is kept.
    pub spots: Box<[(u32, Kept)]>,
    pub legs: Vec<Leg>,
    /// Where it goes, which has what doesn't move.
    pub like: Value,
}

/// Puts numbers into their places in a value of a thing in space.
pub(super) fn place(
    like: &Value,
    spots: &[(u32, Kept)],
    numbers: impl IntoIterator<Item = f32>,
) -> Value {
    let Value::Numbers(like) = like else {
        return like.clone();
    };
    let numbers: Vec<f32> = numbers.into_iter().collect();
    let mut all = like.to_vec();
    for (i, (at, kept)) in spots.iter().enumerate() {
        all[*at as usize] = match kept {
            Kept::Plain => numbers[i],
            Kept::Logarithm => numbers[i].exp(),
            Kept::Opacity => numbers[i].clamp(0.0, 1.0),
            Kept::Tint(after) => {
                let whole = numbers[i + usize::from(*after)].clamp(0.0, 1.0);
                if whole > 0.0 {
                    (numbers[i] / whole).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
        };
    }
    Value::Numbers(all.into())
}

/// Makes a value like another one out of numbers, limited to what the property allows.
pub(super) fn join(prop: PropId, like: &Value, numbers: impl IntoIterator<Item = f32>) -> Value {
    let mut numbers = numbers.into_iter();
    let mut next = || numbers.next().unwrap_or(0.0);
    match like {
        Value::F32(_) => Value::F32(limit(prop, next())),
        Value::Color(_) => Value::Color(color(&mut next)),
        Value::Extent(like) => {
            let v = next().max(0.0);
            Value::Extent(match like {
                Extent::Ratio(_) => Extent::Ratio(v),
                Extent::Fill(_) => Extent::Fill(v),
                _ => Extent::Px(v),
            })
        }
        Value::Paint(like) => Value::Paint(Rc::new(paint(like, &mut next))),
        Value::Shadow(like) => Value::Shadow(
            like.iter()
                .map(|like| ShadowLayer {
                    x: next(),
                    y: next(),
                    blur: next().max(0.0),
                    spread: next(),
                    color: color(&mut next),
                    inset: like.inset,
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Keeps a number where values of a property can be.
pub(super) fn limit(prop: PropId, v: f32) -> f32 {
    use PropId as P;
    match prop {
        P::Opacity => v.clamp(0.0, 1.0),
        P::OffsetX | P::OffsetY | P::OffsetXPart | P::OffsetYPart | P::Scale | P::Rotate => v,
        _ => v.max(0.0),
    }
}

fn color(next: &mut impl FnMut() -> f32) -> u32 {
    let parts = [next(), next(), next()];
    let a = next().clamp(0.0, 255.0);
    let byte = |v: f32| (v.clamp(0.0, 255.0) + 0.5) as u8;
    if a <= 0.0 {
        return 0;
    }
    let [r, g, b] = parts.map(|v| byte(v * 255.0 / a));
    u32::from_be_bytes([r, g, b, byte(a)])
}

fn paint(like: &Paint, next: &mut impl FnMut() -> f32) -> Paint {
    fn each(stops: &[Stop], next: &mut impl FnMut() -> f32) -> Vec<Stop> {
        let stop = |_: &Stop| Stop {
            color: color(next),
            at: next(),
        };
        stops.iter().map(stop).collect()
    }
    match like {
        Paint::Solid(_) => Paint::Solid(color(next)),
        Paint::Linear { stops, .. } => {
            let stops = each(stops, next);
            Paint::Linear {
                angle: next(),
                stops,
            }
        }
        Paint::Radial { stops, .. } => {
            let stops = each(stops, next);
            Paint::Radial {
                x: next(),
                y: next(),
                radius: next().max(0.0),
                stops,
            }
        }
        Paint::Conic { stops, .. } => {
            let stops = each(stops, next);
            Paint::Conic {
                x: next(),
                y: next(),
                angle: next(),
                stops,
            }
        }
        Paint::Layers(all) => Paint::Layers(all.iter().map(|like| paint(like, next)).collect()),
        Paint::Picture(image) => Paint::Picture(*image),
    }
}

/// How far a number of a value may be from the exact one because colors are rounded.
pub(super) fn rounding(like: &Value) -> f32 {
    match like {
        Value::Color(_) | Value::Paint(_) | Value::Shadow(_) => 1.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ImageRef;

    fn between(prop: PropId, from: &Value, to: &Value, p: f32) -> Option<Value> {
        let (like, legs) = pair(from, to)?;
        let numbers = legs.iter().map(|leg| leg.from + (leg.to - leg.from) * p);
        Some(join(prop, &like, numbers))
    }

    fn color(from: u32, to: u32, p: f32) -> u32 {
        match between(PropId::Color, &Value::Color(from), &Value::Color(to), p) {
            Some(Value::Color(c)) => c,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn colors_mix_with_their_opacity() {
        assert_eq!(color(0xff00_00ff, 0x0000_ffff, 0.5), 0x8000_80ff);
        // What fades out keeps its color.
        assert_eq!(color(0xff00_00ff, 0, 0.5), 0xff00_0080);
        assert_eq!(color(0xff00_00ff, 0x0000_ff00, 0.25), 0xff00_00bf);
        assert_eq!(color(0x1020_30ff, 0x1020_30ff, 0.7), 0x1020_30ff);
        // Too far is limited.
        assert_eq!(color(0xff00_00ff, 0x0000_ffff, 1.5), 0x0000_ffff);
        for c in [0x1234_56ff, 0x89ab_cd80, 0xffff_ff01, 0x0102_0304] {
            assert_eq!(color(c, 0, 0.0).to_be_bytes()[3], c.to_be_bytes()[3]);
            if c & 0xff > 64 {
                assert_eq!(color(c, 0, 0.0), c);
            }
        }
    }

    #[test]
    fn numbers_stay_where_they_are_allowed() {
        let number =
            |prop, from, to, p| between(prop, &Value::F32(from), &Value::F32(to), p).unwrap();
        assert_eq!(number(PropId::Opacity, 0.0, 1.0, 1.25), Value::F32(1.0));
        assert_eq!(number(PropId::Scale, 0.0, 1.0, 1.25), Value::F32(1.25));
        assert_eq!(number(PropId::Blur, 4.0, 0.0, 1.25), Value::F32(0.0));
        assert_eq!(number(PropId::OffsetY, 4.0, 0.0, 1.25), Value::F32(-1.0));
        // No limit isn't a number.
        assert!(pair(&Value::F32(f32::NAN), &Value::F32(1.0)).is_none());
        let extent =
            |from, to| between(PropId::Width, &Value::Extent(from), &Value::Extent(to), 0.5);
        let px = |v| Extent::Px(v);
        assert_eq!(extent(px(10.0), px(30.0)), Some(Value::Extent(px(20.0))));
        assert_eq!(
            extent(Extent::Ratio(0.0), Extent::Ratio(1.0)),
            Some(Value::Extent(Extent::Ratio(0.5)))
        );
        assert_eq!(extent(px(10.0), Extent::Hug), None);
        assert_eq!(extent(px(10.0), Extent::Ratio(1.0)), None);
    }

    #[test]
    fn shadows_mix_layer_by_layer() {
        let layer = |y, color, inset| ShadowLayer {
            x: 0.0,
            y,
            blur: 2.0 * y,
            spread: 0.0,
            color,
            inset,
        };
        let shadow = |layers: &[ShadowLayer]| Value::Shadow(layers.into());
        let one = shadow(&[layer(4.0, 0xff, false)]);
        let two = shadow(&[layer(8.0, 0xff, false), layer(2.0, 0x80, true)]);
        let half = shadow(&[layer(6.0, 0xff, false), layer(1.0, 0x40, true)]);
        assert_eq!(between(PropId::Shadow, &one, &two, 0.5), Some(half.clone()));
        assert_eq!(between(PropId::Shadow, &two, &one, 0.5), Some(half));
        let away = between(PropId::Shadow, &one, &Value::Unset, 0.5);
        assert_eq!(away, Some(shadow(&[layer(2.0, 0x80, false)])));
        let inside = shadow(&[layer(4.0, 0xff, true)]);
        assert_eq!(between(PropId::Shadow, &one, &inside, 0.5), None);
    }

    #[test]
    fn paints_mix_part_by_part() {
        let stop = |color, at| Stop { color, at };
        let linear = |angle, stops: &[Stop]| Paint::Linear {
            angle,
            stops: stops.to_vec(),
        };
        let a = linear(0.0, &[stop(0xff, 0.0), stop(0xffff_ffff, 1.0)]);
        let b = linear(90.0, &[stop(0xff, 0.5), stop(0xff, 1.0)]);
        let half = linear(45.0, &[stop(0xff, 0.25), stop(0x8080_80ff, 1.0)]);
        let value = |paint: &Paint| Value::Paint(Rc::new(paint.clone()));
        let mixed = |a: &Paint, b: &Paint| between(PropId::Background, &value(a), &value(b), 0.5);
        assert_eq!(mixed(&a, &b), Some(value(&half)));
        let picture = |n| Paint::Picture(ImageRef(n));
        let layers = |a: &Paint, n| Paint::Layers(vec![a.clone(), picture(n)]);
        assert_eq!(
            mixed(&layers(&a, 1), &layers(&b, 1)),
            Some(value(&layers(&half, 1)))
        );
        // Nothing is between these.
        assert_eq!(mixed(&layers(&a, 1), &layers(&b, 2)), None);
        assert_eq!(mixed(&a, &layers(&b, 1)), None);
        assert_eq!(mixed(&a, &linear(0.0, &[stop(0xff, 0.0)])), None);
        assert_eq!(mixed(&picture(1), &picture(1)), None);
        let conic = |x, angle| Paint::Conic {
            x,
            y: 0.5,
            angle,
            stops: vec![stop(0xff, 0.0)],
        };
        assert_eq!(
            mixed(&conic(0.0, 10.0), &conic(1.0, 30.0)),
            Some(value(&conic(0.5, 20.0)))
        );
        let radial = |radius| Paint::Radial {
            x: 0.5,
            y: 0.5,
            radius,
            stops: vec![stop(0xff, 0.0)],
        };
        assert_eq!(mixed(&radial(1.0), &radial(2.0)), Some(value(&radial(1.5))));
    }
}
