//! Inputs to try when there are too many for all of them.

use mosaic_ir::{Program, Ty, TyId};

use super::domain::Leaf;
use super::graph::Graph;
use super::op::Scalar;
use super::value::Value;
use super::values::Values;

/// Numbers that look random and are the same each time.
#[derive(Clone, Debug)]
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    /// A number below `end`, which isn't 0.
    pub fn below(&mut self, end: u64) -> u64 {
        ((u128::from(self.next()) * u128::from(end)) >> 64) as u64
    }
}

/// Floats at which something changes.
const SPECIAL: [f64; 16] = [
    0.0,
    1.0,
    -0.0,
    -1.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    0.5,
    -0.5,
    255.0,
    2_147_483_647.0,
    2_147_483_648.0,
    -2_147_483_649.0,
    f64::MAX,
    f64::MIN_POSITIVE,
    f64::from_bits(1),
];

/// The same for `float32`.
const SINGLES: [f32; 16] = [
    0.0,
    1.0,
    -0.0,
    -1.0,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
    0.5,
    -0.5,
    255.0,
    16_777_216.0,
    2_147_483_648.0,
    -2_147_483_648.0,
    f32::MAX,
    f32::MIN_POSITIVE,
    f32::from_bits(1),
];

/// Every combination of the least, the greatest, zero and one of each integer, and then others, up to `most`. All of them, if there aren't more.
/// The order is that of the leaves, each with a column of values. All columns have the same length.
pub(crate) fn inputs(leaves: &[Leaf], most: usize, random: &mut Random) -> Vec<Vec<Scalar>> {
    let count = |leaf: &Leaf| usize::try_from(leaf.values.as_ref()?.count()).ok();
    let is_all = product(leaves.iter().map(count)).is_some_and(|all| all <= most);
    let first: Vec<Vec<Scalar>> = leaves
        .iter()
        .map(|leaf| match &leaf.values {
            Some(values) if is_all => (0..values.count()).map(|at| values.get(at)).collect(),
            _ => corners(leaf),
        })
        .collect();
    let combinations = product(first.iter().map(|column| Some(column.len())));
    let combinations = combinations.unwrap_or(usize::MAX).min(most);
    let rows = if is_all { combinations } else { most };
    let mut stride = 1usize;
    let mut columns = Vec::with_capacity(leaves.len());
    for (leaf, first) in leaves.iter().zip(&first).rev() {
        let mut column: Vec<Scalar> = (0..combinations)
            .map(|at| first[at / stride % first.len()])
            .collect();
        stride = stride.saturating_mul(first.len());
        column.extend((combinations..rows).map(|_| leaf.any(random)));
        columns.push(column);
    }
    columns.reverse();
    columns
}

fn product(mut counts: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    counts.try_fold(1usize, |all, one| all.checked_mul(one?))
}

/// The least, the greatest, zero and one.
fn corners(leaf: &Leaf) -> Vec<Scalar> {
    let Some(values) = &leaf.values else {
        return SPECIAL.map(Scalar::Real).to_vec();
    };
    match values.bounds() {
        Some((least, most)) => {
            let mut corners = vec![Scalar::Int(least), Scalar::Int(most)];
            for value in [0, 1] {
                let value = Scalar::Int(value);
                if values.contains(value) && !corners.contains(&value) {
                    corners.push(value);
                }
            }
            corners.dedup();
            corners
        }
        None => SINGLES.map(|v| Scalar::Real(f64::from(v))).to_vec(),
    }
}

impl Leaf {
    /// Any value, more often one at which something may change.
    fn any(&self, random: &mut Random) -> Scalar {
        let Some(values) = &self.values else {
            return Scalar::Real(any_float(random));
        };
        let Some((least, most)) = values.bounds() else {
            return match random.below(4) {
                0 if random.below(4) == 0 => {
                    let at = random.below(SINGLES.len() as u64);
                    Scalar::Real(f64::from(SINGLES[at as usize]))
                }
                0 => Scalar::Real(f64::from(any_float(random) as f32)),
                1 => Scalar::Real(random.below(512) as f64 - 256.0),
                _ => values.get(random.below(values.count())),
            };
        };
        let size = (most - least) as u128;
        let from_least = |distance: u64| least + i128::from(distance).min(size as i128);
        for _ in 0..4 {
            let value = match random.below(8) {
                // Near an end.
                0 => from_least(random.below(4)),
                1 => most - i128::from(random.below(4)).min(size as i128),
                // Near zero.
                2 => i128::from(random.below(9)) - 4,
                // Near a power of two.
                3 => {
                    let power = 1i128 << random.below(64);
                    let value = power + i128::from(random.below(3)) - 1;
                    if random.below(2) == 0 { value } else { -value }
                }
                _ => break,
            };
            let value = Scalar::Int(value);
            if values.contains(value) {
                return value;
            }
        }
        let count = values.count();
        // All 2^64 values are one more than fit.
        if count == u64::MAX {
            return Scalar::Int(least + i128::from(random.next()));
        }
        values.get(random.below(count))
    }
}

fn any_float(random: &mut Random) -> f64 {
    match random.below(8) {
        0 => SPECIAL[random.below(SPECIAL.len() as u64) as usize],
        1 | 2 => random.below(2048) as f64 - 1024.0,
        3 | 4 => random.below(1 << 53) as f64 / (1u64 << 53) as f64,
        5 => (random.below(1 << 32) as f64 - 2_147_483_648.0) / 256.0,
        _ => f64::from_bits(random.next()),
    }
}

/// A value of any type, for functions whose arguments aren't made of numbers. `None` if there is no way to make one.
pub(crate) fn value(
    program: &Program,
    g: &mut Graph,
    ty: TyId,
    random: &mut Random,
    depth: u32,
) -> Option<Value> {
    let number = |g: &mut Graph, values: Option<Values>, random: &mut Random| {
        let value = Leaf { ty, values }.any(random);
        Some(Value::Num(g.scalar(value)))
    };
    let is_deep = depth > 3;
    match program.types.get(ty) {
        Ty::Void => Some(Value::Void),
        Ty::Bool => number(g, Some(Values::span(0, 1)), random),
        Ty::Int(int) => number(g, Some(Values::span(int.range().0, int.range().1)), random),
        Ty::Color => number(g, Some(Values::span(0, u32::MAX.into())), random),
        Ty::Char => {
            let ch = any_char(random);
            Some(Value::Num(g.int(u32::from(ch).into())))
        }
        Ty::Float32 => number(g, Some(Values::Singles), random),
        Ty::Dim(mosaic_ir::Dim::Bytes) => {
            let (least, most) = mosaic_ir::IntTy::I64.range();
            number(g, Some(Values::span(least, most)), random)
        }
        Ty::Float | Ty::Dim(_) => number(g, None, random),
        Ty::Str => {
            let most = 1 << random.below(5);
            let count = random.below(most);
            let text: String = (0..count).map(|_| any_char(random)).collect();
            Some(Value::text(text))
        }
        Ty::Optional(_) if is_deep || random.below(4) == 0 => Some(Value::none(g)),
        Ty::Optional(inner) => {
            let inner = value(program, g, *inner, random, depth + 1)?;
            Some(Value::some(g, inner))
        }
        Ty::List(item) => {
            let most = if is_deep { 1 } else { 1 << random.below(5) };
            let count = random.below(most);
            let items: Option<Vec<Value>> = (0..count)
                .map(|_| value(program, g, *item, random, depth + 1))
                .collect();
            Some(Value::list(items?))
        }
        Ty::Tuple(types) => {
            let parts: Option<Vec<Value>> = types
                .iter()
                .map(|ty| value(program, g, *ty, random, depth + 1))
                .collect();
            Some(Value::parts(parts?))
        }
        Ty::Struct(id, _) => {
            let parts: Option<Vec<Value>> = program.structs[*id]
                .fields
                .iter()
                .map(|f| value(program, g, f.ty, random, depth + 1))
                .collect();
            Some(Value::parts(parts?))
        }
        Ty::Enum(id, _) => {
            let cases = &program.enums[*id].cases;
            // The first case without parts ends values that contain themselves.
            let small = cases.iter().position(|case| case.payload.is_empty());
            let case = match small {
                Some(small) if is_deep => small,
                _ if cases.is_empty() || depth > 16 => return None,
                _ => random.below(cases.len() as u64) as usize,
            };
            let parts: Option<Vec<Value>> = cases[case]
                .payload
                .iter()
                .map(|(_, ty)| value(program, g, *ty, random, depth + 1))
                .collect();
            Some(Value::case(g, cases.len(), case as u32, parts?))
        }
        // Whoever asks looks whether the condition holds.
        Ty::Refined(id) => value(program, g, program.refined[*id].base, random, depth),
        _ => None,
    }
}

fn any_char(random: &mut Random) -> char {
    match random.below(8) {
        0 => char::from_u32(random.below(0xd800) as u32).unwrap_or('x'),
        1 => ' ',
        2 | 3 => char::from(b'0' + random.below(10) as u8),
        _ => char::from(b' ' + random.below(95) as u8),
    }
}
