//! Making a program small while something about it stays as it is.
//!
//! [`shrink`] works on the tree of a program, so that what it tries is nearly always a right
//! program, and finds out anew what the smaller program does. [`text`] works on any text, by its
//! tokens and brackets.
//!
//! What is tried is given to the test in groups, because most of the time of a check goes into the
//! standard library, and is spent once for a whole group.

mod edits;
pub mod text;

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::ast::{Kind, Stmt};
use crate::make::Case;
use crate::ui::{Member, Node, View};
use crate::walk::Visit;
use edits::Edit;

/// How many programs a test gets at once.
pub const TOGETHER: usize = 32;

/// How much work shrinking may be.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How many programs are tried at most.
    pub tries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { tries: 6000 }
    }
}

struct Shrinker<'a> {
    best: Case,
    length: usize,
    left: usize,
    fails: &'a mut dyn FnMut(&[Case]) -> Vec<bool>,
}

/// Makes a program smaller for which `fails` holds, as long as it holds. `fails` gets up to
/// [`TOGETHER`] programs and says it for each.
///
/// What the program does is predicted anew for each try. The hook for panics should be silent: the
/// prediction panics for some programs that aren't right, and these are left out.
pub fn shrink(case: Case, limits: Limits, fails: &mut dyn FnMut(&[Case]) -> Vec<bool>) -> Case {
    let length = case.source().len();
    let mut shrinker = Shrinker {
        best: case,
        length,
        left: limits.tries,
        fails,
    };
    loop {
        let before = shrinker.length;
        shrinker.round();
        if shrinker.length == before || shrinker.left == 0 {
            return shrinker.best;
        }
    }
}

impl Shrinker<'_> {
    fn round(&mut self) {
        // From what takes away most to what takes away least.
        self.unused();
        for kind in [edits::SCRIPT, edits::STMTS, edits::VIEWS, edits::MEMBERS] {
            self.ranges(kind);
        }
        self.unused();
        self.singles(edits::UNWRAPS);
        self.singles(edits::EXPRS);
        self.singles(edits::PARTS);
        self.unused();
    }

    /// Takes out declarations that no other one names, first all of them.
    fn unused(&mut self) {
        loop {
            let unused = edits::unused_items(&self.best);
            if unused.is_empty() || self.left == 0 {
                return;
            }
            if self
                .attempt(vec![vec![Edit::Items(unused.clone())]])
                .is_some()
            {
                continue;
            }
            let mut any = false;
            for i in unused.into_iter().rev() {
                any |= self.attempt(vec![vec![Edit::Items(vec![i])]]).is_some();
            }
            if !any {
                return;
            }
        }
    }

    /// Takes out things that stand one after the other: first long pieces, then shorter ones.
    fn ranges(&mut self, kind: edits::Range) {
        let mut size = edits::count(&self.best, kind).div_ceil(2);
        while size > 0 && self.left > 0 {
            let mut end = edits::count(&self.best, kind);
            while end > 0 && self.left > 0 {
                let mut tries = Vec::new();
                while end > 0 && tries.len() < TOGETHER {
                    let start = end.saturating_sub(size);
                    tries.push(vec![kind.take(start..end)]);
                    end = start;
                }
                self.attempt(tries);
            }
            size /= 2;
        }
    }

    /// Changes things one after the other, the outer ones first.
    fn singles(&mut self, kind: edits::Single) {
        let mut at = 0;
        while self.left > 0 {
            let mut tries = Vec::new();
            let count = edits::singles(&self.best, kind);
            while at < count && tries.len() < TOGETHER {
                tries.extend(
                    edits::choices(&self.best, kind, at)
                        .into_iter()
                        .map(|edit| vec![edit]),
                );
                at += 1;
            }
            if tries.is_empty() {
                return;
            }
            // What was changed may now be changed further, but what comes after it has other
            // numbers.
            if let Some(first) = self.attempt(tries) {
                at = at.min(first);
            }
        }
    }

    /// Tries changes, and keeps all of them that are fine together, or else the first that is.
    /// Gives the place of the first.
    fn attempt(&mut self, tries: Vec<Vec<Edit>>) -> Option<usize> {
        let mut good: Vec<(Vec<Edit>, Case)> = Vec::new();
        for group in tries.chunks(TOGETHER) {
            let made: Vec<(Vec<Edit>, Case)> = group
                .iter()
                .filter_map(|edits| Some((edits.clone(), self.edited(edits)?)))
                .collect();
            if made.is_empty() || self.left == 0 {
                continue;
            }
            self.left = self.left.saturating_sub(made.len());
            let cases: Vec<Case> = made.iter().map(|(_, case)| case.clone()).collect();
            let holds = (self.fails)(&cases);
            good.extend(
                made.into_iter()
                    .zip(holds)
                    .filter(|(_, holds)| *holds)
                    .map(|(made, _)| made),
            );
        }
        let first = good.iter().map(|(edits, _)| edits[0].place()).min()?;
        if good.len() > 1 {
            // Later places first, because a change moves what comes after it.
            let mut all: Vec<Edit> = good
                .iter()
                .flat_map(|(edits, _)| edits.iter().cloned())
                .collect();
            all.sort_by_key(|edit| std::cmp::Reverse(edit.place()));
            all.dedup_by_key(|edit| edit.place());
            if let Some(case) = self.edited(&all) {
                self.left = self.left.saturating_sub(1);
                if (self.fails)(std::slice::from_ref(&case))[0] {
                    self.keep(case);
                    return Some(first);
                }
            }
        }
        let shortest = good
            .into_iter()
            .min_by_key(|(_, case)| case.source().len())?;
        self.keep(shortest.1);
        Some(first)
    }

    fn keep(&mut self, case: Case) {
        self.length = case.source().len();
        self.best = case;
    }

    /// The program after some changes, if it is still one, and shorter.
    fn edited(&self, edits: &[Edit]) -> Option<Case> {
        let mut case = self.best.clone();
        catch_unwind(AssertUnwindSafe(|| {
            for edit in edits {
                edit.apply(&mut case);
            }
            // What calls `main` for the test must stay, because others may call it themselves.
            let is_started = |m: &Member| {
                matches!(m, Member::Mount(block) if matches!(block.as_slice(), [Stmt::Expr(e)] if matches!(e.kind, Kind::Call { .. })))
            };
            if !edits::is_closed(&case.program)
                || (can_be_reached(&self.best) && !can_be_reached(&case))
                || (case.main.is_some() && !case.program.parts[case.app].members.iter().any(is_started))
            {
                return None;
            }
            edits::tidy(&mut case.program);
            if case.source().len() >= self.length {
                return None;
            }
            let was_known = case.expected.is_some();
            case.predict();
            (case.expected.is_some() || !was_known).then_some(case)
        }))
        .ok()?
    }
}

/// Whether everything on the screen can surely be clicked: it can be scrolled there, and nothing is
/// in front of it.
fn can_be_reached(case: &Case) -> bool {
    struct Covers(bool);
    impl Visit for Covers {
        fn view(&mut self, view: &View) {
            self.0 |= matches!(view, View::Node(Node { name: "Box", children: Some(inside), .. }) if inside.len() > 1);
        }
    }
    let app = &case.program.parts[case.app];
    let mut covers = Covers(false);
    covers.walk_program(&case.program);
    let scrolls = |node: &Node| {
        node.name == "Scroll" && node.args.iter().any(|(name, _)| *name == Some("axis"))
    };
    !covers.0 && matches!(app.root.first(), Some(View::Node(node)) if scrolls(node))
}
