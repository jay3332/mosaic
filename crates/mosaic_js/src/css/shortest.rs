//! From a table of what is true in which state to a short condition.

use std::collections::HashSet;

use super::when::When;

/// The shortest condition that holds in the rows with `true`, and not in those with `false`.
pub(crate) fn shortest(whens: &[When], rows: &[Option<bool>]) -> When {
    if !rows.contains(&Some(true)) {
        return When::never();
    }
    if !rows.contains(&Some(false)) {
        return When::always();
    }
    // Most conditions change nothing. Without them there is much less to look at.
    let without = |i: usize| -> Option<Vec<Option<bool>>> {
        let bit = 1 << i;
        let both = (0..rows.len() / 2).map(|row| {
            let low = row & (bit - 1) | (row & !(bit - 1)) << 1;
            match (rows[low], rows[low | bit]) {
                (Some(a), Some(b)) if a != b => None,
                (a, b) => Some(a.or(b)),
            }
        });
        both.collect()
    };
    if let Some((i, fewer)) = (0..whens.len()).rev().find_map(|i| Some((i, without(i)?))) {
        let mut rest = whens.to_vec();
        rest.remove(i);
        return shortest(&rest, &fewer);
    }
    // Terms as bits: which conditions count, and which of these hold.
    let every = rows.len() - 1;
    let mut terms: HashSet<(usize, usize)> = (0..rows.len())
        .filter(|row| rows[*row] != Some(false))
        .map(|row| (every, row))
        .collect();
    let mut prime: Vec<(usize, usize)> = Vec::new();
    while !terms.is_empty() {
        let mut next = HashSet::new();
        for &(counts, holds) in &terms {
            let mut is_prime = true;
            for bit in (0..whens.len())
                .map(|i| 1 << i)
                .filter(|bit| counts & bit != 0)
            {
                if terms.contains(&(counts, holds ^ bit)) {
                    next.insert((counts & !bit, holds & !bit));
                    is_prime = false;
                }
            }
            if is_prime {
                prime.push((counts, holds));
            }
        }
        terms = next;
    }
    // Few and positive ones first.
    prime.sort_by_key(|(counts, holds)| {
        (
            counts.count_ones(),
            (counts & !holds).count_ones(),
            *counts,
            *holds,
        )
    });
    let mut left: Vec<usize> = (0..rows.len())
        .filter(|row| rows[*row] == Some(true))
        .collect();
    let mut out = When::never();
    while !left.is_empty() {
        let covers = |(counts, holds): &(usize, usize), row: usize| row & counts == *holds;
        let best = prime
            .iter()
            .rev()
            .max_by_key(|term| left.iter().filter(|row| covers(term, **row)).count());
        let Some(&(counts, holds)) = best else {
            break;
        };
        left.retain(|row| !covers(&(counts, holds), *row));
        let mut when = When::always();
        for (i, part) in whens.iter().enumerate() {
            match (counts >> i & 1, holds >> i & 1) {
                (0, _) => {}
                (_, 1) => when = when.and(part),
                _ => when = when.and(&part.not()),
            }
        }
        out = out.or(when);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::when::Fact;
    use super::*;

    #[test]
    fn conditions_are_short() {
        let of = |name: &str| When::fact(Fact::Page(name.into()));
        let [a, b, c] = ["a", "b", "c"].map(of);
        let whens = [a.clone(), b.clone(), c];
        let table =
            |f: fn(usize) -> Option<bool>| shortest(&whens, &(0..8).map(f).collect::<Vec<_>>());
        assert!(table(|_| Some(true)).is_always());
        assert!(table(|_| Some(false)).is_never());
        assert_eq!(table(|row| Some(row & 1 != 0)), a);
        assert_eq!(table(|row| Some(row & 3 == 3)), a.clone().and(&b));
        assert_eq!(table(|row| Some(row & 3 != 0)), a.clone().or(b.clone()));
        assert_eq!(
            table(|row| Some(row & 1 != 0 && row & 2 == 0)),
            a.clone().and(&b.not())
        );
        // What can't be doesn't make it longer.
        assert_eq!(table(|row| (row & 3 != 3).then_some(row & 1 != 0)), a);
    }
}
