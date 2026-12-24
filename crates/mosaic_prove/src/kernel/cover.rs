//! Tries all inputs.
//!
//! Parts of the result that depend on different parts of the input are looked at one by one, so that two colors aren't 2^64 inputs but four
//! times 2^24.

use super::columns::{self, Digit};
use super::demand::demand;
use super::domain::Leaf;
use super::graph::Graph;
use super::op::{Bits, Id, Scalar};
use super::values::Values;

/// What came out.
#[derive(Clone, Debug)]
pub(crate) enum Covered {
    /// None of the conditions holds for any input.
    Never {
        /// How many inputs are allowed.
        allowed: Option<u128>,
    },
    /// One holds for this input: a value for each leaf, or `None` where it doesn't matter.
    Holds(Vec<Option<Scalar>>),
}

/// Something that shouldn't hold for any input.
#[derive(Clone, Debug)]
pub(crate) struct Condition {
    pub holds: Id,
    /// All values of these are gone through too, whether `holds` depends on them or not.
    pub of: Vec<Id>,
}

/// Which inputs to try for which conditions.
pub(crate) struct Plan {
    groups: Vec<Group>,
    /// How many inputs that are. 2^128 - 1 stands for more, too: these can't be tried.
    pub total: u128,
}

/// Conditions that depend on the same bits.
struct Group {
    conditions: Vec<Id>,
    /// For each input, the bits that matter.
    bits: Vec<(u32, u128)>,
    cost: u128,
}

/// How to look for an input for which `allowed` and one of the conditions hold.
pub(crate) fn plan(g: &Graph, leaves: &[Leaf], allowed: Id, conditions: &[Condition]) -> Plan {
    let mut groups: Vec<Group> = Vec::new();
    let filter = demand(g, allowed);
    for condition in conditions {
        let mut bits = union(&demand(g, condition.holds), &filter);
        for id in &condition.of {
            bits = union(&bits, &demand(g, *id));
        }
        groups.push(Group {
            conditions: vec![condition.holds],
            cost: cost(leaves, &bits),
            bits,
        });
    }
    join(leaves, &mut groups);
    // The fast ones first.
    groups.sort_by_key(|group| group.cost);
    let costs = groups.iter().map(|group| group.cost);
    Plan {
        total: costs.fold(0, u128::saturating_add),
        groups,
    }
}

/// Tries all inputs of a plan, which are finitely many.
pub(crate) fn cover(g: &mut Graph, leaves: &[Leaf], allowed: Id, plan: &Plan) -> Covered {
    let all: Option<u128> = leaves.iter().try_fold(1u128, |all, leaf| {
        all.checked_mul(leaf.values.as_ref()?.exact_count())
    });
    let mut count = if g.is_true(allowed) { all } else { None };
    for group in &plan.groups {
        if group.cost == 0 {
            continue;
        }
        let no = g.truth(false);
        let conditions = group.conditions.iter();
        let any = conditions.fold(no, |any, one| g.or(any, *one));
        let digits = digits(leaves, &group.bits, g, &[allowed, any]);
        let found = columns::find(g, &digits, allowed, any);
        if let Some(values) = found.first {
            let mut input = vec![None; leaves.len()];
            for (digit, value) in digits.iter().zip(values) {
                input[digit.input as usize] = Some(value);
            }
            return Covered::Holds(input);
        }
        // For the rest of the input, every value goes with every one that was tried.
        let tried = digits.iter().map(|digit| digit.values.exact_count());
        let each = all.map(|all| all / tried.product::<u128>());
        count = count.or(each.map(|each| each * u128::from(found.allowed)));
    }
    Covered::Never { allowed: count }
}

/// Every input for which a condition holds, unless there are too many.
pub(crate) fn all_inputs(
    g: &Graph,
    leaves: &[Leaf],
    condition: Id,
    most_tried: u128,
    most: usize,
) -> Option<Vec<Vec<Scalar>>> {
    if g.is_false(condition) {
        return Some(Vec::new());
    }
    // Those that the condition doesn't mention too: each of their values is another input.
    let digits: Option<Vec<Digit>> = (0..)
        .zip(leaves)
        .map(|(input, leaf)| {
            let values = leaf.values.clone()?;
            Some(Digit { input, values })
        })
        .collect();
    let digits = digits?;
    let counts = digits.iter().map(|digit| digit.values.exact_count());
    let count = counts.fold(1, u128::saturating_mul);
    if count == 0 {
        return Some(Vec::new());
    }
    if count > most_tried {
        return None;
    }
    columns::collect(g, &digits, condition, most)
}

/// Puts groups together where that isn't more work.
fn join(leaves: &[Leaf], groups: &mut Vec<Group>) {
    let mut at = 0;
    while at < groups.len() {
        let mut other = at + 1;
        while other < groups.len() {
            let bits = union(&groups[at].bits, &groups[other].bits);
            let cost = cost(leaves, &bits);
            if cost <= groups[at].cost.saturating_add(groups[other].cost) {
                let removed = groups.swap_remove(other);
                let group = &mut groups[at];
                group.conditions.extend(removed.conditions);
                (group.bits, group.cost) = (bits, cost);
                other = at + 1;
            } else {
                other += 1;
            }
        }
        at += 1;
    }
}

fn union(a: &[(u32, u128)], b: &[(u32, u128)]) -> Vec<(u32, u128)> {
    let mut all = a.to_vec();
    for (input, bits) in b {
        match all.iter_mut().find(|(known, _)| known == input) {
            Some((_, known)) => *known |= bits,
            None => all.push((*input, *bits)),
        }
    }
    all.sort_unstable();
    all
}

/// The values of an input that have to be tried when only some of its bits matter.
fn values(leaf: &Leaf, bits: u128) -> Option<Values> {
    let values = leaf.values.as_ref()?;
    if let Values::Spans(spans) = values
        && let [(least, most, _)] = **spans
        && let Some(kind) = full_range(least, most)
    {
        let mask = Bits::unsigned(kind.count).range().1 as u128;
        // A sign goes into all bits above.
        let sign = if kind.is_signed && bits & !mask != 0 {
            1 << (kind.count - 1)
        } else {
            0
        };
        let bits = bits & mask | sign;
        if bits != mask {
            return Some(Values::Bits(bits as u64, kind));
        }
    }
    Some(values.clone())
}

/// The type whose values are these.
fn full_range(least: i128, most: i128) -> Option<Bits> {
    let count = u8::try_from(128 - (most - least).leading_zeros()).ok()?;
    [true, false]
        .map(|is_signed| Bits { count, is_signed })
        .into_iter()
        .find(|bits| (1..=64).contains(&count) && bits.range() == (least, most))
}

fn cost(leaves: &[Leaf], bits: &[(u32, u128)]) -> u128 {
    bits.iter().fold(1u128, |cost, (input, bits)| {
        match values(&leaves[*input as usize], *bits) {
            Some(values) => cost.saturating_mul(values.exact_count()),
            None => u128::MAX,
        }
    })
}

/// Values for all inputs that occur below `roots`.
fn digits(leaves: &[Leaf], bits: &[(u32, u128)], g: &Graph, roots: &[Id]) -> Vec<Digit> {
    let mut digits: Vec<Digit> = Vec::new();
    for id in g.cone(roots) {
        let super::op::Op::Input(input) = g.op(id) else {
            continue;
        };
        let leaf = &leaves[input as usize];
        let known = bits.iter().find(|(known, _)| *known == input);
        let values = known.and_then(|(_, bits)| values(leaf, *bits));
        // Any value does where none of the bits matters.
        let values = values.unwrap_or_else(|| {
            let first = leaf.values.as_ref().and_then(Values::bounds);
            let first = first.map_or(0, |(least, _)| least);
            match g.is_real(id) {
                true => Values::List([Scalar::Real(0.0)].into()),
                false => Values::span(first, first),
            }
        });
        digits.push(Digit { input, values });
    }
    digits.sort_by_key(|digit| digit.input);
    digits
}
