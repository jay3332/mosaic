//! Simpler inputs, for examples that show nothing but what goes wrong.

use mosaic_ir::const_intrinsics as c;

use super::domain::Leaf;
use super::graph::Graph;
use super::op::Scalar;
use super::show::{is_single, single_to_string};
use super::value::Value;
use super::values::Values;

/// Values that say less.
pub(super) fn simpler(g: &mut Graph, value: &Value) -> Vec<Value> {
    match value {
        Value::Num(id) => {
            let known = g.constant(*id);
            let mut all = Vec::new();
            for simple in known.into_iter().flat_map(simpler_numbers) {
                all.push(Value::Num(g.scalar(simple)));
            }
            all
        }
        Value::Str(text) => {
            let count = text.chars().count();
            let without = |from: usize, to: usize| {
                let chars = text.chars().enumerate();
                let kept = chars.filter(|(i, _)| *i < from || *i >= to);
                Value::text(kept.map(|(_, ch)| ch).collect::<String>())
            };
            let mut all: Vec<Value> = parts(count).map(|(from, to)| without(from, to)).collect();
            for at in text.char_indices().filter(|(_, ch)| *ch != 'a') {
                let (before, after) = (&text[..at.0], &text[at.0 + at.1.len_utf8()..]);
                all.push(Value::text(format!("{before}a{after}")));
            }
            all
        }
        Value::List(items) => {
            let mut all: Vec<Value> = parts(items.len())
                .map(|(from, to)| {
                    let kept = items[..from].iter().chain(&items[to..]);
                    Value::list(kept.cloned().collect())
                })
                .collect();
            for at in 0..items.len() {
                for simple in simpler(g, &items[at]) {
                    let mut items = items.to_vec();
                    items[at] = simple;
                    all.push(Value::list(items));
                }
            }
            all
        }
        Value::Parts(items) => {
            let mut all = Vec::new();
            for at in 0..items.len() {
                for simple in simpler(g, &items[at]) {
                    let mut items = items.to_vec();
                    items[at] = simple;
                    all.push(Value::parts(items));
                }
            }
            all
        }
        Value::Option(_, Some(inner)) => {
            let mut all = vec![Value::none(g)];
            for simple in simpler(g, inner) {
                all.push(Value::some(g, simple));
            }
            all
        }
        _ => Vec::new(),
    }
}

/// Stretches to leave out: everything, all but one, halves, quarters, down to single ones.
fn parts(count: usize) -> impl Iterator<Item = (usize, usize)> {
    let halves = std::iter::successors(Some(count / 2), |size| Some(size / 2));
    let sizes = [count, count.saturating_sub(1)].into_iter().chain(halves);
    let sizes = sizes.take_while(|size| *size > 0);
    sizes.flat_map(move |size| {
        (0..count)
            .step_by(size)
            .map(move |from| (from, (from + size).min(count)))
    })
}

/// Numbers that are closer to zero or shorter, the simplest one first.
fn simpler_numbers(value: Scalar) -> Vec<Scalar> {
    match value {
        Scalar::Int(value) => {
            // Half of it, then three quarters and so on: finds the least number for which something begins.
            let steps = (1..i128::BITS).map(|by| value - value / (1 << by.min(126)));
            let steps = steps.take_while(|v| *v != value);
            let mut all = vec![0, value.signum(), -value];
            all.extend(steps);
            all.push(value - value.signum());
            let size = |v: i128| (v.abs(), v < 0);
            all.retain(|v| size(*v) < size(value));
            all.dedup();
            all.into_iter().map(Scalar::Int).collect()
        }
        Scalar::Real(value) => simpler_floats(value).map(Scalar::Real).collect(),
    }
}

fn simpler_floats(value: f64) -> impl Iterator<Item = f64> {
    let is_single = is_single(value);
    let rounded = (0..3).filter_map(move |digits| format!("{value:.digits$e}").parse().ok());
    let all = [0.0, 1.0, value.signum(), -value, value.trunc()];
    let all = all.into_iter().chain(rounded).chain([value / 2.0]);
    let all = all.map(move |v| match is_single {
        true => f64::from(v as f32),
        false => v,
    });
    // Those with fewer digits first, then whole ones, then those closer to zero.
    let size = move |v: f64| {
        let text = match is_single {
            true => single_to_string(v),
            false => c::float_to_string(v),
        };
        (text.len(), v.fract() != 0.0, v.abs(), v.is_sign_negative())
    };
    all.filter(move |v| !v.is_nan() && (value.is_nan() || size(*v) < size(value)))
}

/// The value closest to zero.
pub(super) fn simplest(leaf: &Leaf) -> Scalar {
    match &leaf.values {
        Some(Values::Spans(spans)) => {
            let near = spans.iter().map(|(least, most, _)| 0.clamp(*least, *most));
            Scalar::Int(near.min_by_key(|v| (v.abs(), *v < 0)).unwrap_or(0))
        }
        _ => Scalar::Real(0.0),
    }
}

/// Simpler values of a leaf, the simplest one first.
pub(super) fn simpler_in(leaf: &Leaf, value: Scalar) -> Vec<Scalar> {
    let size = |v: i128| (v.abs(), v < 0);
    let mut all: Vec<Scalar> = match (&leaf.values, value) {
        // All of them, if there are few.
        (Some(values), Scalar::Int(value)) if values.count() <= 512 => {
            let mut all: Vec<i128> = (0..values.count()).map(|at| values.get(at).int()).collect();
            all.retain(|v| size(*v) < size(value));
            all.sort_by_key(|v| size(*v));
            all.into_iter().map(Scalar::Int).collect()
        }
        _ => simpler_numbers(value),
    };
    if let Some(values) = &leaf.values {
        all.retain(|value| values.contains(*value));
    }
    all
}
