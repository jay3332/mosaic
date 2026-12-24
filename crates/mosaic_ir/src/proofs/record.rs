//! What was found out about each part of a program.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use super::facts::INF;
use crate::{
    Expr, Stmt,
    visit::{Visitor, read},
};

/// Hashes addresses.
#[derive(Default)]
pub(super) struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_usize((*b).into());
        }
    }
    fn write_usize(&mut self, address: usize) {
        const MIX: u64 = 0x9E37_79B9_7F4A_7C15;
        self.0 = (self.0 ^ address as u64).wrapping_mul(MIX).rotate_left(29);
    }
}

type Hashes = BuildHasherDefault<AddressHasher>;

/// The address of a part of the program, for looking it up. It is never followed.
fn address<T>(part: &T) -> usize {
    std::ptr::from_ref(part).addr()
}

/// Whether an operation can stop the program.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Check {
    /// It has never been looked at.
    #[default]
    Unseen,
    Safe,
    CanStop,
}

impl Check {
    fn add(&mut self, is_safe: bool) {
        *self = match (*self, is_safe) {
            (Self::CanStop, _) | (_, false) => Self::CanStop,
            _ => Self::Safe,
        };
    }
}

/// What was found about an expression or statement, from everything that was seen of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Finding {
    /// Its own operation.
    pub check: Check,
    /// When it is an index in a place: whether that is in its list.
    pub index: Check,
    /// Least and greatest, of a number, or of a count of items. The first is larger when nothing was seen.
    pub range: (i128, i128),
    /// Whether a `bool` can be false or an optional `none`, and whether it can be true or have a value.
    pub choices: (bool, bool),
}

impl Default for Finding {
    fn default() -> Self {
        Self {
            check: Check::Unseen,
            index: Check::Unseen,
            range: (INF, -INF),
            choices: (false, false),
        }
    }
}

impl Finding {
    fn says_something(&self) -> bool {
        self.check == Check::Safe
            || self.index == Check::Safe
            || self.range.0 <= self.range.1
            || self.choices.0 != self.choices.1
    }
}

/// Findings of the body that is being looked at, and of all that are done.
#[derive(Default)]
pub(super) struct Record<'p> {
    now: HashMap<usize, Finding, Hashes>,
    /// Expressions that weren't evaluated when what is around them was.
    skipped: Vec<&'p Expr>,
    done: HashMap<usize, Finding, Hashes>,
    never: HashSet<usize, Hashes>,
}

impl<'p> Record<'p> {
    /// An expression is evaluated.
    pub fn see(&mut self, e: &'p Expr) {
        self.now.entry(address(e)).or_default();
    }

    /// An expression is not evaluated this time.
    pub fn skip(&mut self, e: &'p Expr) {
        self.skipped.push(e);
    }

    pub fn range(&mut self, e: &Expr, range: (i128, i128), limit: (i128, i128)) {
        let finding = self.now.entry(address(e)).or_default();
        add_range(&mut finding.range, range, limit);
    }

    pub fn choice(&mut self, e: &Expr, can_be_not: bool, can_be: bool) {
        let choices = &mut self.now.entry(address(e)).or_default().choices;
        choices.0 |= can_be_not;
        choices.1 |= can_be;
    }

    pub fn safe(&mut self, e: &Expr, is_safe: bool) {
        self.now.entry(address(e)).or_default().check.add(is_safe);
    }

    pub fn index(&mut self, e: &Expr, is_safe: bool) {
        self.now.entry(address(e)).or_default().index.add(is_safe);
    }

    /// The operation of a `place += e`, and what it stores.
    pub fn update(&mut self, s: &Stmt, is_safe: bool, range: (i128, i128), limit: (i128, i128)) {
        let finding = self.now.entry(address(s)).or_default();
        finding.check.add(is_safe);
        add_range(&mut finding.range, range, limit);
    }

    /// Ends a body: what was found counts from now on, instead of what was found about it before.
    pub fn finish(&mut self) {
        let skipped = std::mem::take(&mut self.skipped);
        for e in skipped {
            if !self.now.contains_key(&address(e)) {
                Never(&mut self.never).expr(e);
            }
        }
        for (address, finding) in self.now.drain() {
            if finding.says_something() {
                self.done.insert(address, finding);
            }
        }
    }

    pub fn of(&self, e: &Expr) -> Option<&Finding> {
        self.done.get(&address(e))
    }

    pub fn of_step(&self, s: &Stmt) -> Option<&Finding> {
        self.done.get(&address(s))
    }

    pub fn is_never(&self, e: &Expr) -> bool {
        self.never.contains(&address(e))
    }
}

fn add_range(all: &mut (i128, i128), new: (i128, i128), limit: (i128, i128)) {
    all.0 = all.0.min(new.0.max(limit.0));
    all.1 = all.1.max(new.1.min(limit.1));
}

/// Marks everything in an expression.
struct Never<'a>(&'a mut HashSet<usize, Hashes>);

impl Visitor for Never<'_> {
    fn expr(&mut self, e: &Expr) {
        if self.0.insert(address(e)) {
            read::walk_expr(self, e);
        }
    }
}
