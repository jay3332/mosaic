//! Names for what devices make.

use std::num::NonZeroU32;

/// Things with numbers as names, which are used again.
pub(crate) struct Slots<T> {
    pub all: Vec<Option<T>>,
    free: Vec<u32>,
}

impl<T> Slots<T> {
    pub const fn new() -> Self {
        Self {
            all: Vec::new(),
            free: Vec::new(),
        }
    }

    pub fn add(&mut self, value: T) -> NonZeroU32 {
        let i = match self.free.pop() {
            Some(i) => {
                self.all[i as usize] = Some(value);
                i
            }
            None => {
                self.all.push(Some(value));
                self.all.len() as u32 - 1
            }
        };
        NonZeroU32::MIN.saturating_add(i)
    }

    pub fn get(&mut self, name: NonZeroU32) -> Option<&mut T> {
        self.all.get_mut(name.get() as usize - 1)?.as_mut()
    }

    pub fn take(&mut self, name: NonZeroU32) -> Option<T> {
        let i = name.get() - 1;
        let value = self.all.get_mut(i as usize)?.take();
        if value.is_some() {
            self.free.push(i);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_used_again() {
        let mut slots = Slots::new();
        let (a, b) = (slots.add('a'), slots.add('b'));
        assert_eq!(slots.take(a), Some('a'));
        assert_eq!(slots.take(a), None);
        assert_eq!(slots.get(a), None);
        let c = slots.add('c');
        assert_eq!((a, slots.all.len()), (c, 2));
        assert_eq!(slots.get(c), Some(&mut 'c'));
        assert_eq!(slots.get(b), Some(&mut 'b'));
    }
}
