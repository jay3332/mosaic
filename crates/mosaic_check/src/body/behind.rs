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
//! that, and where nothing is left, nothing changes. If the function that changes the value can change the rest while it runs, only
//! the value itself goes back, to where it is by then.

use mosaic_base::Span;
use mosaic_ir::{
    Expr, ExprKind, FuncId, LocalId, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::infer::{Called, closure_in};
use super::lend::{Lent, This};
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

    /// Whether an expression reads what a `?.` has found, or a place in it.
    pub(super) fn is_behind(&self, read: &Expr) -> bool {
        match &read.kind {
            ExprKind::Local(local) => self.link_with(*local).is_some(),
            ExprKind::Field(of, _) | ExprKind::Convert(_, of) => self.is_behind(of),
            ExprKind::Call(func, _, values)
                if [self.c.lang.list_at, self.c.lang.map_get].contains(&Some(*func)) =>
            {
                self.is_behind(&values[0])
            }
            _ => false,
        }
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
            EffectKind::Closure(func) => self.c.changes_states(func),
            _ => true,
        })
    }

    /// Whether the optionals can change while a function runs: by what it does itself, or by a function that it gets.
    fn can_change_meanwhile(&self, behind: &Behind, func: FuncId, values: &[Expr]) -> bool {
        // Nothing but the code around it changes a variable.
        behind.is_in_state()
            && (self.c.may_change_state(func)
                || (values.iter().filter_map(closure_in)).any(|given| self.c.changes_states(given)))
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
            let change = |_: &mut Self, place: Place| change(place, value, is_change);
            return self.change_copy(place, behind, span, change).0;
        }
        let mut before = Vec::new();
        self.name_place(&mut place, &mut before);
        let value = self.name_value(value, &mut before);
        let again = self.change_again(place, behind, span, TypeTable::VOID, |_, place| {
            change(place, value, false)
        });
        before.push(Stmt {
            kind: StmtKind::Expr(again),
            span,
        });
        before
    }

    /// A call of a mutating function on something in an optional. `read` is the expression that the place was made of.
    pub(super) fn call_behind(
        &mut self,
        mut place: Place,
        read: Expr,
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
        let meanwhile = self.can_change_meanwhile(behind, func, &called.values);
        if !meanwhile && !self.may_have_changed(behind) {
            let change = |_: &mut Self, place: Place| call(place, called.values);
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
        let ty = self.if_called(ret);
        let change = |_: &mut Self, place: Place| call(place, values);
        let again = match meanwhile {
            true => self.change_meanwhile(place, read, behind, span, ty, change),
            false => self.change_again(place, behind, span, ty, change),
        };
        self.go_on(behind, first, again, ret, span)
    }

    /// The same for a function that changes other places of the caller too. None of those is in an optional.
    pub(super) fn lend_behind(
        &mut self,
        mut place: Place,
        mut read: Expr,
        behind: &Behind,
        func: FuncId,
        mut called: Called,
        span: Span,
    ) -> Expr {
        let ret = called.ret;
        // The copy meets nothing, but it goes back to where the optional is.
        if let Some(last) = behind.back.last() {
            let optional = last.place.clone();
            if self.meets_lent(&optional, read.span, &called.lent) {
                return Expr::new(ExprKind::Error, ret, span);
            }
            if let PlaceRoot::Cell(cell) = optional.root {
                self.c.lent_states.push((func, cell, self.comp(), span));
            }
        }
        let mut first = Vec::new();
        self.name_place(&mut place, &mut first);
        first.append(&mut called.before);
        for value in &mut called.values {
            let nothing = Expr::new(ExprKind::Error, value.ty, value.span);
            let given = std::mem::replace(value, nothing);
            *value = self.name_value(given, &mut first);
        }
        let change = |body: &mut Self, place: Place| {
            if let PlaceRoot::Local(copy) = place.root {
                read_again(&mut read, &place.path, copy);
            }
            let this = This::Place(Lent {
                read,
                place,
                parts: Vec::new(),
            });
            body.call_lending(func, this, called, Vec::new(), span)
        };
        if self.may_have_changed(behind) {
            let ty = self.if_called(ret);
            let again = self.change_again(place, behind, span, ty, change);
            return self.go_on(behind, first, again, ret, span);
        }
        let (stmts, value) = self.change_copy(place, behind, span, change);
        first.extend(stmts);
        let mut whole = block(first, value, span);
        whole.ty = ret;
        whole
    }

    /// The type for the result of a call that is only made if the optionals still have something.
    fn if_called(&mut self, ret: TyId) -> TyId {
        match self.c.kind(ret) {
            Ty::Void | Ty::Never => TypeTable::VOID,
            _ => self.c.optional(ret),
        }
    }

    /// The value of such a call, `again`, for the rest of the chain. `first` has its operands.
    fn go_on(
        &mut self,
        behind: &Behind,
        mut first: Vec<Stmt>,
        again: Expr,
        ret: TyId,
        span: Span,
    ) -> Expr {
        let ty = again.ty;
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
        change: impl FnOnce(&mut Self, Place) -> Expr,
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
        change: impl FnOnce(&mut Self, Place) -> Expr,
    ) -> (Vec<Stmt>, Option<Expr>) {
        let mut out = Vec::new();
        let mut copy = self.copy_of(locals[0], span, &mut out);
        place.root = PlaceRoot::Local(copy);
        let changed = change(self, place);
        let ends = changed.ty == TypeTable::NEVER;
        let value = self.done(changed, span, &mut out);
        if ends {
            return (out, None);
        }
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

    /// Adds a change to what is done, and gives its value, if it has one.
    pub(super) fn done(&mut self, change: Expr, span: Span, out: &mut Vec<Stmt>) -> Option<Expr> {
        let ty = change.ty;
        match change.kind {
            ExprKind::Block(stmts, None) if ty == TypeTable::VOID => {
                out.extend(stmts);
                None
            }
            kind if [TypeTable::VOID, TypeTable::NEVER].contains(&ty) => {
                out.push(Stmt {
                    kind: StmtKind::Expr(Expr::new(kind, ty, span)),
                    span,
                });
                None
            }
            kind => {
                let result = self.temporary(ty, span);
                out.push(Stmt {
                    kind: StmtKind::Let(result, Expr::new(kind, ty, span)),
                    span,
                });
                Some(Expr::new(ExprKind::Local(result), ty, span))
            }
        }
    }

    /// Looks at each optional once more, and changes what is still there. `ty` is `void`, or an optional for the result.
    fn change_again(
        &mut self,
        place: Place,
        behind: &Behind,
        span: Span,
        ty: TyId,
        change: impl FnOnce(&mut Self, Place) -> Expr,
    ) -> Expr {
        self.look_again(behind, span, ty, |body, locals| {
            body.change_copies(place, behind, locals, span, change)
        })
    }

    /// The same for a call while which the optionals can change. The function gets the value of the place, and the new one goes back
    /// to the place alone, if it is still there. Everything around it keeps what it has got meanwhile.
    fn change_meanwhile(
        &mut self,
        place: Place,
        mut read: Expr,
        behind: &Behind,
        span: Span,
        ty: TyId,
        call: impl FnOnce(&mut Self, Place) -> Expr,
    ) -> Expr {
        self.look_again(behind, span, ty, |body, locals| {
            read_again(&mut read, &place.path, locals[0]);
            let mut out = Vec::new();
            let own = body.variable(read, span, &mut out);
            let of = place.ty;
            let own_place = Place {
                root: PlaceRoot::Local(own),
                path: Vec::new(),
                ty: of,
            };
            let changed = call(body, own_place);
            let ends = changed.ty == TypeTable::NEVER;
            let value = body.done(changed, span, &mut out);
            if !ends {
                let new = Expr::new(ExprKind::Local(own), of, span);
                let back = body.change_again(place, behind, span, TypeTable::VOID, |_, place| {
                    let kind = StmtKind::Assign(place, new);
                    block(vec![Stmt { kind, span }], None, span)
                });
                out.push(Stmt {
                    kind: StmtKind::Expr(back),
                    span,
                });
            }
            (out, value)
        })
    }

    /// Looks at each optional once more. What `inside` gives runs if all of them have something, which is in these locals then.
    fn look_again(
        &mut self,
        behind: &Behind,
        span: Span,
        ty: TyId,
        inside: impl FnOnce(&mut Self, &[LocalId]) -> (Vec<Stmt>, Option<Expr>),
    ) -> Expr {
        let mut locals = Vec::new();
        for back in &behind.back {
            let ty = self.frame().locals[back.local].ty;
            locals.push(self.temporary(ty, span));
        }
        let (stmts, value) = inside(self, &locals);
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
        self.variable(Expr::new(ExprKind::Local(local), ty, span), span, out)
    }

    /// A variable without a name that starts with a value.
    fn variable(&mut self, value: Expr, span: Span, out: &mut Vec<Stmt>) -> LocalId {
        let variable = self.temporary(value.ty, span);
        self.frame().locals[variable].mutable = true;
        out.push(Stmt {
            kind: StmtKind::Let(variable, value),
            span,
        });
        variable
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

/// Makes an expression that reads a place in a local read the same place in another one, where the positions on the way have been
/// evaluated.
fn read_again(read: &mut Expr, path: &[PlaceStep], local: LocalId) {
    match (&mut read.kind, path) {
        (ExprKind::Local(old), _) => *old = local,
        (ExprKind::Convert(_, of), _) => read_again(of, path, local),
        (ExprKind::Field(of, _), [before @ .., _]) => read_again(of, before, local),
        (
            ExprKind::Call(_, _, values),
            [before @ .., PlaceStep::Index(at) | PlaceStep::Key(at)],
        ) => {
            if let [of, position] = &mut values[..] {
                position.clone_from(at);
                read_again(of, before, local);
            }
        }
        _ => {}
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

pub(super) fn block(stmts: Vec<Stmt>, value: Option<Expr>, span: Span) -> Expr {
    let ty = value.as_ref().map_or(TypeTable::VOID, |v| v.ty);
    if stmts.is_empty()
        && let Some(value) = value
    {
        return value;
    }
    Expr::new(ExprKind::Block(stmts, value.map(Box::new)), ty, span)
}
