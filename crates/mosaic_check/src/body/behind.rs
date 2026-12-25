//! Changes of what is in an optional: `page?.count = 3` and `page?.press()`.
//!
//! What a `?.` has found is a local, which is a copy. So the copy changes, and then goes back to where it came from:
//!
//! ```text
//! match page {
//!   case let found => { var copy = found; copy.count = 3; page = copy }
//!   case none => {}
//! }
//! ```
//!
//! A new value or an argument can itself change the place, or wait while others do. Then the place is read once more after
//! that, and where nothing is left, nothing changes.

use mosaic_base::Span;
use mosaic_ir::{
    Expr, ExprKind, FuncId, LocalId, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::infer::Called;
use super::optional::choose;
use super::place::{Use, assigning};
use crate::effects::EffectKind;

/// A member of a chain whose object has been evaluated.
pub(super) struct Link {
    /// The member with its `.` or `?.`.
    pub part: *const ast::Expr,
    /// The object, without the optional around it.
    pub value: Expr,
    /// Where the object came from, if it was in an optional.
    pub held: Option<Held>,
}

/// An optional before a `?.`.
pub(super) struct Held {
    /// Has the value while there is one.
    pub local: LocalId,
    /// How many functions are around the one with the local.
    frame: usize,
    /// The optional.
    pub found: Expr,
    /// The positions in it, if they have to be evaluated only once.
    pub before: Vec<Stmt>,
    /// How many effects the function had until the first optional was there.
    effects: usize,
    /// A call that looks at the optional once more, and the local with its result.
    pub again: Option<(Expr, LocalId)>,
}

impl Held {
    pub fn new(local: LocalId, frame: usize, effects: usize, found: Expr) -> Self {
        Self {
            local,
            frame,
            found,
            before: Vec::new(),
            effects,
            again: None,
        }
    }
}

/// The way back from a changed copy to where it came from, from the innermost optional to the outermost.
pub(super) struct Behind {
    /// How many effects the function had before all of them.
    effects: usize,
    back: Vec<Back>,
}

struct Back {
    link: usize,
    local: LocalId,
    found: Expr,
    place: Place,
}

impl Behind {
    /// Whether the outermost optional is in a state.
    pub fn is_in_state(&self) -> bool {
        let last = self.back.last();
        last.is_some_and(|back| matches!(back.place.root, PlaceRoot::Cell(_)))
    }
}

impl<'a> Body<'_, 'a> {
    /// The link of a chain that has its value in a local.
    pub(super) fn link_with(&self, local: LocalId) -> Option<usize> {
        let frame = self.frames.len();
        self.chain.iter().rposition(|link| {
            let held = link.held.as_ref();
            held.is_some_and(|held| held.local == local && held.frame == frame)
        })
    }

    /// If a place is a part of what a `?.` has found: how the change gets back. `None` if it can't, which is reported.
    pub(super) fn behind(
        &mut self,
        place: &Place,
        whole: Span,
        how: Use,
    ) -> Option<Option<Behind>> {
        let mut back = Vec::new();
        let mut root = place.root;
        while let PlaceRoot::Local(local) = root
            && let Some(link) = self.link_with(local)
        {
            let held = self.chain[link].held.as_mut().expect("found by it");
            let mut found = std::mem::replace(
                &mut held.found,
                Expr::new(ExprKind::None, TypeTable::ERROR, whole),
            );
            let mut before = std::mem::take(&mut held.before);
            self.name_positions(&mut found, &mut before);
            let held = self.chain[link].held.as_mut().expect("found by it");
            held.found = found.clone();
            held.before = before;
            let place = self.place_of_optional(found.clone(), whole, how)?;
            root = place.root;
            back.push(Back {
                link,
                local,
                found,
                place,
            });
        }
        let effects = back.last().and_then(|b| self.chain[b.link].held.as_ref());
        Some(
            effects
                .map(|held| held.effects)
                .map(|effects| Behind { effects, back }),
        )
    }

    /// Whether something since the first `?.` can have changed what stands before it.
    fn may_have_changed(&self, behind: &Behind) -> bool {
        let frame = self.frames.last().expect("code is in a function");
        let since = &frame.effects[behind.effects..];
        since.iter().any(|effect| match effect.kind {
            EffectKind::Read(_) | EffectKind::Token(_) | EffectKind::Print => false,
            EffectKind::Call(func) => self.c.may_change_state(func),
            _ => true,
        })
    }

    /// For `x?.a[i] += e`: what the positions have changed counts for what the place has, so the optionals are looked at once more behind
    /// them. Then `read` and `place` begin with what is found there. Gives these looks, from the innermost to the outermost.
    pub(super) fn after_positions(
        &mut self,
        read: &mut Expr,
        place: &mut Place,
        behind: &mut Behind,
        span: Span,
    ) -> Vec<(Expr, LocalId)> {
        if !self.may_have_changed(behind) {
            return Vec::new();
        }
        let mut locals = Vec::new();
        for back in &behind.back {
            let ty = self.frame().locals[back.local].ty;
            locals.push(self.temporary(ty, span));
        }
        starts_with(read, locals[0]);
        place.root = PlaceRoot::Local(locals[0]);
        let mut looks = Vec::new();
        for (i, back) in behind.back.iter_mut().enumerate() {
            if let Some(outer) = locals.get(i + 1) {
                starts_with(&mut back.found, *outer);
                back.place.root = PlaceRoot::Local(*outer);
            }
            back.local = locals[i];
            looks.push((back.found.clone(), locals[i]));
        }
        behind.effects = self.frame().effects.len();
        looks
    }

    /// Statements that only run if there is a value at each of these looks.
    pub(super) fn if_still_there(
        &mut self,
        looks: Vec<(Expr, LocalId)>,
        stmts: Vec<Stmt>,
        span: Span,
    ) -> Vec<Stmt> {
        if looks.is_empty() {
            return stmts;
        }
        let mut some = block(stmts, None, span);
        for (found, local) in looks {
            some = choose(found, local, some, self.void(span), TypeTable::VOID, span);
        }
        vec![Stmt {
            kind: StmtKind::Expr(some),
            span,
        }]
    }

    /// `place = value` or `place += value`, where the place is in an optional.
    pub(super) fn assign_behind(
        &mut self,
        mut place: Place,
        behind: &Behind,
        value: Expr,
        is_change: bool,
        span: Span,
    ) -> Vec<Stmt> {
        let change = |place, value, is_change| {
            let kind = assigning(place, value, is_change);
            block(vec![Stmt { kind, span }], None, span)
        };
        if !self.may_have_changed(behind) {
            let change = |place| change(place, value, is_change);
            return self.change_copy(place, behind, span, change).0;
        }
        let mut before = Vec::new();
        self.name_place(&mut place, &mut before);
        let value = self.name_value(value, &mut before);
        let again = self.change_again(place, behind, span, TypeTable::VOID, |place| {
            change(place, value, false)
        });
        before.push(Stmt {
            kind: StmtKind::Expr(again),
            span,
        });
        before
    }

    /// A call of a mutating function on something in an optional.
    pub(super) fn call_behind(
        &mut self,
        mut place: Place,
        behind: &Behind,
        func: FuncId,
        called: Called,
        span: Span,
    ) -> Expr {
        let ret = called.ret;
        let type_args = called.type_args;
        let call = |place, values| {
            let kind = ExprKind::CallMut(func, type_args, Box::new(place), values);
            Expr::new(kind, ret, span)
        };
        if !self.may_have_changed(behind) {
            let change = |place| call(place, called.values);
            let (stmts, value) = self.change_copy(place, behind, span, change);
            let mut before = called.before;
            before.extend(stmts);
            let mut whole = block(before, value, span);
            whole.ty = ret;
            return whole;
        }
        let mut first = Vec::new();
        self.name_place(&mut place, &mut first);
        first.extend(called.before);
        let values = called.values.into_iter();
        let values = values.map(|v| self.name_value(v, &mut first)).collect();
        let ty = match self.c.kind(ret) {
            Ty::Void | Ty::Never => TypeTable::VOID,
            _ => self.c.optional(ret),
        };
        let again = self.change_again(place, behind, span, ty, |place| call(place, values));
        if ty == TypeTable::VOID {
            first.push(Stmt {
                kind: StmtKind::Expr(again),
                span,
            });
            return block(first, None, span);
        }
        let again = block(first, Some(again), span);
        if ty == ret {
            return again;
        }
        // The rest of the chain goes on only if the call was made.
        let result = self.temporary(ret, span);
        let link = behind.back[0].link;
        let held = self.chain[link].held.as_mut().expect("found by it");
        held.again = Some((again, result));
        Expr::new(ExprKind::Local(result), ret, span)
    }

    /// Changes the copy that the innermost `?.` has found, and puts it back. Gives the value of the change, if it has one.
    fn change_copy(
        &mut self,
        place: Place,
        behind: &Behind,
        span: Span,
        change: impl FnOnce(Place) -> Expr,
    ) -> (Vec<Stmt>, Option<Expr>) {
        let locals: Vec<LocalId> = behind.back.iter().map(|b| b.local).collect();
        self.change_copies(place, behind, &locals, span, change)
    }

    /// The same, where these locals have what each `?.` has found.
    fn change_copies(
        &mut self,
        mut place: Place,
        behind: &Behind,
        locals: &[LocalId],
        span: Span,
        change: impl FnOnce(Place) -> Expr,
    ) -> (Vec<Stmt>, Option<Expr>) {
        let mut out = Vec::new();
        let mut copy = self.copy_of(locals[0], span, &mut out);
        place.root = PlaceRoot::Local(copy);
        let changed = change(place);
        let value = match (changed.ty, changed.kind) {
            (TypeTable::VOID, ExprKind::Block(stmts, None)) => {
                out.extend(stmts);
                None
            }
            (TypeTable::VOID, kind) => {
                out.push(Stmt {
                    kind: StmtKind::Expr(Expr::new(kind, TypeTable::VOID, span)),
                    span,
                });
                None
            }
            (ty, kind) => {
                let changed = Expr::new(kind, ty, span);
                if ty == TypeTable::NEVER {
                    out.push(Stmt {
                        kind: StmtKind::Expr(changed),
                        span,
                    });
                    return (out, None);
                }
                let result = self.temporary(ty, span);
                out.push(Stmt {
                    kind: StmtKind::Let(result, changed),
                    span,
                });
                Some(Expr::new(ExprKind::Local(result), ty, span))
            }
        };
        for (i, back) in behind.back.iter().enumerate() {
            let ty = self.frame().locals[copy].ty;
            let value = Expr::new(ExprKind::Local(copy), ty, span);
            let value = self.convert(value, back.place.ty, span);
            let mut place = back.place.clone();
            match locals.get(i + 1) {
                Some(outer) => {
                    copy = self.copy_of(*outer, span, &mut out);
                    place.root = PlaceRoot::Local(copy);
                }
                None => {
                    self.wrote(&place, span);
                    self.assigned(&place, None);
                }
            }
            out.push(Stmt {
                kind: StmtKind::Assign(place, value),
                span,
            });
        }
        (out, value)
    }

    /// Looks at each optional once more, and changes what is still there. `ty` is `void`, or an optional for the result.
    fn change_again(
        &mut self,
        place: Place,
        behind: &Behind,
        span: Span,
        ty: TyId,
        change: impl FnOnce(Place) -> Expr,
    ) -> Expr {
        let mut locals = Vec::new();
        for back in &behind.back {
            let ty = self.frame().locals[back.local].ty;
            locals.push(self.temporary(ty, span));
        }
        let (stmts, value) = self.change_copies(place, behind, &locals, span, change);
        let value = value.map(|v| self.convert(v, ty, span));
        let mut some = block(stmts, value, span);
        for (i, back) in behind.back.iter().enumerate() {
            let mut found = back.found.clone();
            if let Some(outer) = locals.get(i + 1) {
                starts_with(&mut found, *outer);
            }
            let none = match ty {
                TypeTable::VOID => self.void(span),
                _ => Expr::new(ExprKind::None, ty, span),
            };
            some = choose(found, locals[i], some, none, ty, span);
        }
        some
    }

    /// A variable without a name that starts with the value of a local.
    fn copy_of(&mut self, local: LocalId, span: Span, out: &mut Vec<Stmt>) -> LocalId {
        let ty = self.frame().locals[local].ty;
        let copy = self.temporary(ty, span);
        self.frame().locals[copy].mutable = true;
        out.push(Stmt {
            kind: StmtKind::Let(copy, Expr::new(ExprKind::Local(local), ty, span)),
            span,
        });
        copy
    }

    /// Evaluates the positions and keys of a place now.
    fn name_place(&mut self, place: &mut Place, before: &mut Vec<Stmt>) {
        for step in &mut place.path {
            if let PlaceStep::Index(at) | PlaceStep::Key(at) = step {
                let value = std::mem::replace(at, Expr::new(ExprKind::Error, at.ty, at.span));
                *at = self.name_value(value, before);
            }
        }
    }
}

/// Makes an expression that reads a part of a local read another one.
fn starts_with(read: &mut Expr, local: LocalId) {
    match &mut read.kind {
        ExprKind::Local(old) => *old = local,
        ExprKind::Field(of, _) | ExprKind::Convert(_, of) => starts_with(of, local),
        ExprKind::Call(_, _, values) => {
            if let Some(of) = values.first_mut() {
                starts_with(of, local);
            }
        }
        _ => {}
    }
}

fn block(stmts: Vec<Stmt>, value: Option<Expr>, span: Span) -> Expr {
    let ty = value.as_ref().map_or(TypeTable::VOID, |v| v.ty);
    if stmts.is_empty()
        && let Some(value) = value
    {
        return value;
    }
    Expr::new(ExprKind::Block(stmts, value.map(Box::new)), ty, span)
}
