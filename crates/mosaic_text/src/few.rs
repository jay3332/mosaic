//! Lists that usually have one element.

use std::ops::{Deref, DerefMut};

/// A list that takes no memory of its own before it has a second element. Most paragraphs are one line in one style.
// With a number of its own to tell which it is, looking at the elements is faster.
#[derive(Default)]
#[repr(usize)]
pub(crate) enum Few<T> {
    #[default]
    None,
    One(T),
    Many(Vec<T>),
}

impl<T> Few<T> {
    pub fn push(&mut self, value: T) {
        match self {
            Self::None => *self = Self::One(value),
            Self::Many(all) => all.push(value),
            Self::One(_) => {
                if let Self::One(first) = std::mem::take(self) {
                    *self = Self::Many(vec![first, value]);
                }
            }
        }
    }

    pub fn truncate(&mut self, len: usize) {
        match self {
            Self::Many(all) => all.truncate(len),
            _ if len == 0 => *self = Self::None,
            _ => {}
        }
    }

    pub fn clear(&mut self) {
        self.truncate(0);
    }
}

impl<T> Deref for Few<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        match self {
            Self::None => &[],
            Self::One(one) => std::slice::from_ref(one),
            Self::Many(all) => all,
        }
    }
}

impl<T> DerefMut for Few<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        match self {
            Self::None => &mut [],
            Self::One(one) => std::slice::from_mut(one),
            Self::Many(all) => all,
        }
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Few<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: PartialEq> PartialEq for Few<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
