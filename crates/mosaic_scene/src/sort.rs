//! Sorting by a number.
//!
//! The standard library brings about 5 KB of code for every type and every key that something is sorted by. Here
//! everything is sorted with the same few bytes, or as pairs of numbers, which `mosaic_text` has to sort too.

/// Sorts things by a number. Those with the same one stay in order.
pub(crate) fn sort_by<T: Copy>(list: &mut [T], key: impl Fn(&T) -> i32) {
    /// Moving things around is as fast as anything up to here, and needs no memory.
    const FEW: usize = 24;
    if list.len() <= FEW {
        for n in 1..list.len() {
            let item = list[n];
            let own = key(&item);
            let mut at = n;
            while at > 0 && key(&list[at - 1]) > own {
                list[at] = list[at - 1];
                at -= 1;
            }
            list[at] = item;
        }
        return;
    }
    if list.is_sorted_by_key(&key) {
        return;
    }
    let numbered = list.iter().enumerate();
    let mut order: Vec<(u32, u32)> = numbered
        .map(|(n, item)| (key(item).cast_unsigned() ^ 1 << 31, n as u32))
        .collect();
    order.sort_unstable();
    let before = list.to_vec();
    for (to, (_, from)) in list.iter_mut().zip(order) {
        *to = before[from as usize];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_the_standard_library() {
        let mut seed = 1u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        for round in 0..400 {
            let count = random(if round % 2 == 0 { 30 } else { 200 });
            let kinds = [2, 5, 1000][random(3) as usize];
            let mut list: Vec<(i32, u32)> = (0..count)
                .map(|n| (random(kinds) as i32 - kinds as i32 / 2, n))
                .collect();
            if round % 5 == 0 {
                list.iter_mut().for_each(|item| item.0 = item.0.signum());
            }
            for key in [i32::MIN, i32::MAX] {
                if let Some(item) = list.get_mut(random(200) as usize) {
                    item.0 = key;
                }
            }
            let mut expected = list.clone();
            expected.sort_by_key(|item| item.0);
            sort_by(&mut list, |item| item.0);
            assert_eq!(list, expected);
        }
    }
}
