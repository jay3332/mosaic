//! Code that is checked more than once, because only the first time says what its place is.

use mosaic_base::{IndexVec, Severity, Span, Symbol};
use mosaic_ir::{Expr, FuncBody, FuncId, TyId, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use crate::again::{Before, keep};
use crate::decl::Entry;
use crate::hash::Map;
use crate::refine::Facts;
use crate::text::is_inside;

/// How much code can be checked again, in lengths of all the code that this belongs to.
///
/// Without a limit, each `??` in another one would double or triple the time, in code with a mistake far inside.
const TIMES: u64 = 64;

/// How much of some code was checked again.
#[derive(Default)]
pub(super) struct Attempts {
    /// How many expressions around the code could be checked again.
    depth: u32,
    again: u64,
    most: u64,
}

impl Attempts {
    /// Begins code that can be checked again. `leave` ends it.
    pub(super) fn enter(&mut self, span: Span) {
        if self.depth == 0 {
            self.again = 0;
            self.most = TIMES * u64::from(span.len());
        }
        self.depth += 1;
    }

    pub(super) fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Whether the code at `span` can be checked once more, which counts.
    pub(super) fn can_repeat(&mut self, span: Span) -> bool {
        let can = self.again < self.most;
        self.again += u64::from(span.len());
        can
    }
}

/// What was there before some code was checked for the first time.
pub(super) struct Mark {
    found: Before,
    unknown: Map<Symbol, Option<Entry>>,
    needs_wrong: bool,
    comps: usize,
    proved: usize,
    /// In the component around the code: blocks, codes, loops and uses of its size.
    around: [usize; 4],
}

/// What was there before an expression was checked in one of several ways.
pub(super) struct Start {
    mark: Mark,
    facts: Facts,
    locals: usize,
    captures: usize,
    closures: usize,
    effects: usize,
    uses: usize,
}

impl<'a> Body<'_, 'a> {
    /// Checks the expression at `span` in one way after the other, until there is no mistake in it. If there is one each time,
    /// what the last way has found stays.
    pub(super) fn first_right(&mut self, span: Span, ways: &[&dyn Fn(&mut Self) -> Expr]) -> Expr {
        let (last, others) = ways.split_last().expect("there is a way");
        self.attempts.enter(span);
        let mut right = None;
        for way in others {
            if !self.attempts.can_repeat(span) {
                break;
            }
            let start = self.begin();
            let value = way(self);
            if !self.is_wrong_since(&start, span) {
                right = Some(value);
                break;
            }
            self.start_again(start, span);
        }
        let value = right.unwrap_or_else(|| last(self));
        self.attempts.leave();
        value
    }

    /// The type that an expression has by itself, unless there is a mistake in it. It isn't kept, so it has to be checked again.
    pub(super) fn type_alone(&mut self, e: &'a ast::Expr) -> Option<TyId> {
        self.attempts.enter(e.span);
        let mut ty = None;
        if self.attempts.can_repeat(e.span) {
            let start = self.begin();
            let value = self.value(e, None);
            if !self.is_wrong_since(&start, e.span) && !self.c.has_error(value.ty) {
                ty = Some(value.ty);
            }
            self.start_again(start, e.span);
        }
        self.attempts.leave();
        ty
    }

    /// Whether an expression that has been checked can stand where a type is expected.
    pub(super) fn is_right_as(&mut self, e: &'a ast::Expr, ty: TyId) -> bool {
        self.attempts.enter(e.span);
        let mut is_right = false;
        if self.attempts.can_repeat(e.span) {
            let start = self.begin();
            let value = self.check(e, ty);
            is_right = !self.is_wrong_since(&start, e.span) && !self.c.has_error(value.ty);
            self.start_again(start, e.span);
        }
        self.attempts.leave();
        is_right
    }

    fn begin(&mut self) -> Start {
        let mark = self.mark();
        let facts = self.flow.fork();
        let frame = self.frame();
        Start {
            mark,
            facts,
            locals: frame.locals.len(),
            captures: frame.captures.len(),
            closures: frame.closures.len(),
            effects: frame.effects.len(),
            uses: frame.uses.len(),
        }
    }

    fn is_wrong_since(&self, start: &Start, span: Span) -> bool {
        self.c.diagnostics[start.mark.found.diagnostics..]
            .iter()
            .any(|d| d.severity == Severity::Error && is_inside(d.span, span))
    }

    /// Takes back what was found since the start.
    fn start_again(&mut self, start: Start, span: Span) {
        let frame = self.frame();
        frame.effects.truncate(start.effects);
        frame.uses.truncate(start.uses);
        // Nothing refers to them any more, and their types may be wrong.
        frame.captures.truncate(start.captures);
        for local in &mut frame.locals.raw[start.locals..] {
            local.ty = TypeTable::VOID;
        }
        let closures = frame.closures.split_off(start.closures);
        self.undo(start.mark, span, &closures);
        self.flow.back(start.facts);
    }

    /// What there is before a lambda.
    pub(super) fn mark(&self) -> Mark {
        let around = self.comp().map(|comp| {
            let info = &self.c.comps[comp];
            let blocks = self.c.program.comps[comp].blocks.len();
            [blocks, info.codes.len(), info.loops.len(), info.sizes.len()]
        });
        Mark {
            comps: self.c.comps.len(),
            proved: self.flow.proved.len(),
            around: around.unwrap_or_default(),
            found: self.c.before(),
            unknown: self.unknown.clone(),
            needs_wrong: self.needs_wrong,
        }
    }

    /// Takes back everything that was found in some code with these lambdas. What was found elsewhere meanwhile, in constants
    /// that it mentions, stays.
    pub(super) fn undo(&mut self, mark: Mark, span: Span, closures: &[FuncId]) {
        let c = &mut *self.c;
        c.take_back(mark.found, span);
        let inside = |s: Span| is_inside(s, span);
        if let Some((comp, _)) = self.inside {
            let [blocks, codes, loops, sizes] = mark.around;
            for block in &mut c.program.comps[comp].blocks.raw[blocks..] {
                block.views.clear();
            }
            let info = &mut c.comps[comp];
            keep(&mut info.codes, codes, |n| !inside(n.span));
            keep(&mut info.loops, loops, |l| !inside(l.head));
            keep(&mut info.sizes, sizes, |(_, s)| !inside(*s));
        }
        for i in mark.comps..c.comps.len() {
            let info = &mut c.comps[mosaic_ir::CompId(i as u32)];
            info.codes.clear();
            info.loops.clear();
        }
        self.flow.proved.truncate(mark.proved);
        self.unknown = mark.unknown;
        self.needs_wrong = mark.needs_wrong;
        for func in closures {
            self.forget_closure(*func);
        }
    }

    /// Empties a function that nothing refers to.
    fn forget_closure(&mut self, id: FuncId) {
        let info = &mut self.c.funcs[id];
        info.effects.clear();
        info.uses.clear();
        let inner = std::mem::take(&mut info.closures);
        let span = self.c.program.funcs[id].span;
        let nothing = self.void(span);
        let func = &mut self.c.program.funcs[id];
        func.locals = IndexVec::new();
        func.captures = 0;
        func.params = 0;
        func.defaults.clear();
        func.ret = TypeTable::VOID;
        func.is_async = false;
        func.body = FuncBody::Expr(nothing);
        for id in inner {
            self.forget_closure(id);
        }
    }
}
