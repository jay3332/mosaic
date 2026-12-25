//! Sharing space along a line, exactly as CSS flexbox does it ("resolving flexible lengths").

use std::cmp::Ordering;

use crate::UNLIMITED;

/// One view on a line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    /// Size it starts from.
    pub base: f32,
    /// Part of `base` that isn't padding or border: shrinking is in proportion to this.
    pub inner: f32,
    /// Lower limit.
    pub min: f32,
    /// Upper limit. The lower limit wins.
    pub max: f32,
    /// Weight for growing.
    pub grow: f32,
    /// Can become smaller than `base`.
    pub shrinks: bool,
    /// Part of its size that it takes up on the line. All other fields are about the whole of it.
    pub room: f32,
    /// The result.
    pub size: f32,
    /// How far a limit moved `size` in the current round.
    pushed: f32,
    frozen: bool,
}

impl Item {
    /// A view that keeps the size `base`, which includes `inset`, its padding and border. `max` is NaN if there is no upper limit.
    pub fn new(base: f32, inset: f32, min: f32, max: f32) -> Self {
        Self {
            base: base.max(inset),
            inner: (base - inset).max(0.0),
            min: min.max(inset),
            max: max.min(UNLIMITED),
            grow: 0.0,
            shrinks: false,
            room: 1.0,
            size: 0.0,
            pushed: 0.0,
            frozen: false,
        }
    }

    /// The same view with a weight for growing, and whether it may shrink.
    pub fn flexible(self, grow: f32, shrinks: bool) -> Self {
        Self {
            grow,
            shrinks,
            ..self
        }
    }

    /// The same view when it takes up only a part of its room.
    #[inline]
    pub fn in_room(self, room: f32) -> Self {
        Self { room, ..self }
    }

    /// Its size when nothing is shared.
    #[inline]
    pub fn clamped(&self, v: f32) -> f32 {
        v.min(self.max).max(self.min)
    }
}

/// What a part of an item's size takes up on the line.
#[inline]
fn taken(item: &Item, size: f32) -> f64 {
    f64::from(size) * f64::from(item.room)
}

/// Sets the size of each item so that together they use `space`, which leaves out gaps. Returns what is left over: negative when they don't fit.
pub(crate) fn resolve(items: &mut [Item], space: f32) -> f32 {
    let space = f64::from(space);
    let mut total = 0.0f64;
    let (mut can_grow, mut can_shrink) = (false, false);
    for item in &mut *items {
        item.size = item.clamped(item.base);
        total += taken(item, item.size);
        can_grow |= item.grow > 0.0;
        can_shrink |= item.shrinks;
    }
    let growing = total < space;
    if (growing && !can_grow) || (!growing && (!can_shrink || total == space)) {
        return (space - total) as f32;
    }
    let own_weight = |item: &Item| f64::from(if growing { item.grow } else { item.inner });
    let weight_of = |item: &Item| own_weight(item) * f64::from(item.room);

    // Views that can't change, or whose limit already pushed them the other way, keep their size.
    let mut free = space;
    let mut weight = 0.0f64;
    let mut left = 0usize;
    for item in &mut *items {
        item.frozen = if growing {
            item.grow <= 0.0 || item.base > item.size
        } else {
            !item.shrinks || item.base < item.size
        };
        if item.frozen {
            free -= taken(item, item.size);
        } else {
            free -= taken(item, item.base);
            weight += weight_of(item);
            left += 1;
        }
    }
    let first_free = free;

    while left > 0 {
        // Weights that add up to less than 1 take only that part of the free space.
        let part = first_free * weight;
        let share = if growing && weight < 1.0 && part.abs() < free.abs() {
            part
        } else {
            free
        };
        let mut pushed = 0.0f64;
        for item in items.iter_mut().filter(|i| !i.frozen) {
            let change = if weight > 0.0 {
                share * own_weight(item) / weight
            } else {
                0.0
            };
            let target = (f64::from(item.base) + change) as f32;
            item.size = item.clamped(target);
            item.pushed = item.size - target;
            pushed += taken(item, item.pushed);
        }
        // Freeze the views on the side where limits matter more, and share again among the rest.
        weight = 0.0;
        for item in items.iter_mut().filter(|i| !i.frozen) {
            item.frozen = match pushed.partial_cmp(&0.0) {
                Some(Ordering::Greater) => item.pushed > 0.0,
                Some(Ordering::Less) => item.pushed < 0.0,
                _ => true,
            };
            if item.frozen {
                left -= 1;
                free += taken(item, item.base) - taken(item, item.size);
            } else {
                weight += weight_of(item);
            }
        }
    }
    let used: f64 = items.iter().map(|i| taken(i, i.size)).sum();
    (space - used) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(weight: f32, least: f32) -> Item {
        Item {
            grow: weight,
            shrinks: true,
            ..Item::new(0.0, 0.0, least, f32::NAN)
        }
    }

    fn auto(natural: f32, least: f32) -> Item {
        Item {
            shrinks: true,
            ..Item::new(natural, 0.0, least, f32::NAN)
        }
    }

    fn sizes(mut items: Vec<Item>, space: f32) -> (Vec<f32>, f32) {
        let left = resolve(&mut items, space);
        (items.iter().map(|i| i.size).collect(), left)
    }

    #[test]
    fn shares_by_weight() {
        assert_eq!(
            sizes(vec![fill(1.0, 0.0), fill(3.0, 0.0)], 100.0),
            (vec![25.0, 75.0], 0.0)
        );
    }

    #[test]
    fn a_least_size_takes_space_from_the_others() {
        assert_eq!(
            sizes(vec![fill(1.0, 60.0), fill(1.0, 0.0), fill(1.0, 0.0)], 90.0),
            (vec![60.0, 15.0, 15.0], 0.0)
        );
    }

    #[test]
    fn a_limit_gives_space_to_the_others() {
        let capped = Item {
            max: 10.0,
            ..fill(1.0, 0.0)
        };
        assert_eq!(
            sizes(vec![capped, fill(1.0, 0.0)], 90.0),
            (vec![10.0, 80.0], 0.0)
        );
    }

    #[test]
    fn small_weights_leave_space() {
        assert_eq!(
            sizes(vec![fill(0.25, 0.0), fill(0.25, 0.0)], 80.0),
            (vec![20.0, 20.0], 40.0)
        );
    }

    #[test]
    fn shrinks_in_proportion_down_to_the_least_size() {
        assert_eq!(
            sizes(vec![auto(200.0, 0.0), auto(100.0, 0.0)], 150.0),
            (vec![100.0, 50.0], 0.0)
        );
        assert_eq!(
            sizes(vec![auto(200.0, 0.0), auto(100.0, 90.0)], 150.0),
            (vec![60.0, 90.0], 0.0)
        );
    }

    #[test]
    fn what_does_not_fit_is_negative() {
        let fixed = Item::new(80.0, 0.0, 0.0, f32::NAN);
        assert_eq!(
            sizes(vec![fixed, auto(50.0, 40.0)], 100.0),
            (vec![80.0, 40.0], -20.0)
        );
        assert_eq!(
            sizes(vec![fixed, fill(1.0, 30.0)], 100.0),
            (vec![80.0, 30.0], -10.0)
        );
    }

    #[test]
    fn padding_does_not_shrink() {
        let padded = Item {
            shrinks: true,
            ..Item::new(100.0, 80.0, 0.0, f32::NAN)
        };
        let (sizes, left) = sizes(vec![padded, auto(100.0, 0.0)], 80.0);
        assert_eq!(sizes[0], 80.0);
        assert!(left.abs() < 1e-3 && sizes[1].abs() < 1e-3);
    }

    #[test]
    fn a_part_of_the_room() {
        let folded = |item: Item, room| item.in_room(room);
        // It is as large as it will be once it takes up all of its room, and the others have what it leaves.
        let half = folded(Item::new(40.0, 0.0, 0.0, f32::NAN), 0.5);
        assert_eq!(
            sizes(vec![half, fill(1.0, 0.0)], 100.0),
            (vec![40.0, 80.0], 0.0)
        );
        let (shared, left) = sizes(vec![folded(fill(1.0, 0.0), 0.25), fill(1.0, 0.0)], 100.0);
        assert_eq!((shared, left), (vec![80.0, 80.0], 0.0));
        // Alone, it takes only its part of the space, too.
        assert_eq!(
            sizes(vec![folded(fill(1.0, 0.0), 0.25)], 100.0),
            (vec![100.0], 75.0)
        );
        // When there isn't enough, those that take up more give way more.
        let (shared, left) = sizes(vec![folded(auto(100.0, 0.0), 0.5), auto(100.0, 0.0)], 75.0);
        assert_eq!((shared, left), (vec![50.0, 50.0], 0.0));
        let gone = folded(auto(100.0, 0.0), 0.0);
        assert_eq!(
            sizes(vec![gone, auto(100.0, 0.0)], 100.0),
            (vec![100.0, 100.0], 0.0)
        );
    }

    #[test]
    fn nothing_to_share() {
        assert_eq!(sizes(vec![], 10.0), (vec![], 10.0));
        assert_eq!(sizes(vec![auto(0.0, 0.0)], 0.0), (vec![0.0], 0.0));
        let empty_shrink = sizes(
            vec![auto(0.0, 0.0), Item::new(9.0, 0.0, 0.0, f32::NAN)],
            4.0,
        );
        assert_eq!(empty_shrink, (vec![0.0, 9.0], -5.0));
    }
}
