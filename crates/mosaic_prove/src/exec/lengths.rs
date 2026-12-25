//! Lists that can have several lengths.
//!
//! A list to which code may add an item, or not, is one of two. After thirty such places it would be one of a billion, but it still only has
//! one of 31 lengths. So once there are many alternatives, those with the same length become one list.

use std::rc::Rc;

use mosaic_solver::Formula;

use super::Machine;
use crate::math::is_false;
use crate::value::{Choice, List, Value};

/// How many alternatives there may be before lists of the same length become one.
const MANY_LISTS: u32 = 16;

/// The most lengths.
const MOST_LENGTHS: usize = 48;

/// The items of a list if it has this length.
struct Alternative {
    when: Formula,
    items: Vec<Value>,
}

impl Machine<'_> {
    /// One of two lists, if there are many alternatives in them. `None` if it is something else.
    pub(super) fn by_length(&mut self, when: &Formula, a: &Value, b: &Value) -> Option<Value> {
        if a.leaves().saturating_add(b.leaves()) <= MANY_LISTS {
            return None;
        }
        let mut all: Vec<Alternative> = Vec::new();
        let mut left = vec![(!when, b.clone()), (when.clone(), a.clone())];
        while let Some((when, list)) = left.pop() {
            if is_false(&when) {
                continue;
            }
            match list {
                Value::Either(both) => {
                    let (a, b) = (self.settle(&both.then), self.settle(&both.otherwise));
                    let (first, second) = (when.clone() & &both.when, when & !&both.when);
                    left.push((self.short(second), b));
                    left.push((self.short(first), a));
                }
                Value::List(List::Known(items)) => {
                    let same = |other: &Alternative| other.items.len() == items.len();
                    match all.iter().position(same) {
                        Some(at) => {
                            let known = &mut all[at];
                            known.items = self.join_all(&when, &items, &known.items);
                            known.when = self.short(known.when.clone() | when);
                        }
                        None if all.len() == MOST_LENGTHS => return None,
                        None => all.push(Alternative {
                            when,
                            items: items.to_vec(),
                        }),
                    }
                }
                _ => return None,
            }
        }
        let list = |one: &Alternative| Value::list(one.items.clone());
        let last = all.pop()?;
        let chain = all.iter().rev().fold(list(&last), |rest, one| {
            let choice = Choice::new(one.when.clone(), list(one), rest, false);
            Value::Either(Rc::new(choice))
        });
        Some(chain)
    }
}
