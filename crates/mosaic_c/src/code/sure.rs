//! One check before a loop in place of one for each access.
//!
//! What an index of a counted loop can be follows from the ends of the loops around it. When that is computed once before the loop, and all
//! of it lies in the lists, the loop runs without checks. Otherwise it runs as it is written, and stops where it has to. So the loop is
//! written twice, and only small ones are.

use std::collections::HashSet;
use std::fmt::Write as _;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BinaryOp, Const, Expr, ExprKind, IntTy, Iter, LocalId, Optimize, Pattern, PatternVar, Place,
    PlaceRoot, PlaceStep, Stmt, StmtKind, TyId,
};

use super::opened::Spot;
use super::{Aside, Fun};
use crate::types::layout::Repr;

/// The longest loop that is written twice, in bytes of C.
const MOST: usize = 4_000;

/// Loops with fixed ends and fewer rounds than this don't pay for a check of their own.
const FEW: i128 = 16;

/// What the checked operations are called as long as nobody knows whether they need their check.
const SURE: &str = "mos_sure_";

/// All values that a number has in a loop.
#[derive(Clone, Debug)]
enum Reach {
    /// It stays as it is.
    One(String),
    /// A local of the loop, by its number in [`Plan::names`].
    Name(usize),
    Op(&'static str, Box<Reach>, Box<Reach>, *const Expr),
    /// From the first to the second, with that or without it.
    Range(Box<Reach>, Box<Reach>, bool),
}

/// The list that an index is for.
#[derive(Clone, Debug)]
enum Of {
    /// One that is opened for the loop, so its number of items is known then.
    Open(Spot),
    /// One of this type that lies in a struct, with so many items: wherever that struct is, the number stays.
    Held(u32),
}

/// What is checked before a loop.
#[derive(Default)]
pub(super) struct Plan {
    names: Vec<(LocalId, Reach)>,
    /// The index, its list, and the access.
    checks: Vec<(Reach, Of, *const Expr)>,
}

impl Plan {
    /// The lists whose number of items it needs.
    pub fn lists(&self) -> Vec<Spot> {
        let open = self.checks.iter().filter_map(|(_, list, _)| match list {
            Of::Open(spot) => Some(spot.clone()),
            Of::Held(_) => None,
        });
        open.collect()
    }
}

struct Search<'a, 'b, 'p> {
    fun: &'a Fun<'b, 'p>,
    changed: Changed,
    /// States stay as they are, but for what the loop does with them itself.
    is_calm: bool,
    plan: Plan,
}

/// What a loop changes, without lists of which only items change.
#[derive(Default)]
struct Changed(Vec<Spot>);

impl Changed {
    fn has(&self, spot: &Spot) -> bool {
        self.0.iter().any(|changed| changed.holds(spot))
    }
}

impl Visitor for Changed {
    fn place(&mut self, place: &Place) {
        if let Some((spot, step)) = Spot::of_place(place)
            && !matches!(step, Some(PlaceStep::Index(_)))
        {
            self.0.push(spot);
        }
        read::walk_place(self, place);
    }
}

impl Search<'_, '_, '_> {
    fn is_int(&self, e: &Expr) -> bool {
        self.fun.cx.layouts.get(e.ty).repr == Repr::Int(IntTy::I32)
    }

    /// Whether a local is a list from before the loop that keeps its number of items.
    fn is_list(&self, spot: &Spot) -> bool {
        if !self.is_calm && spot.local().is_none() {
            return false;
        }
        if self.fun.opened_part(spot).is_some() {
            return true;
        }
        let found = self.fun.spot(spot);
        found.is_some_and(|(_, ty)| matches!(self.fun.cx.layouts.get(ty).repr, Repr::List(_)))
            && !self.changed.has(spot)
    }

    /// The arguments of an intrinsic whose first one is a spot.
    fn asks<'e>(&self, e: &'e Expr, name: &str) -> Option<(Spot, &'e [Expr])> {
        super::opened::asks(self.fun.cx.program, e, name)
    }

    fn reach(&self, e: &Expr) -> Option<Reach> {
        if !self.is_int(e) {
            return None;
        }
        let two = |a: &Expr, b: &Expr| Some((Box::new(self.reach(a)?), Box::new(self.reach(b)?)));
        match &e.kind {
            ExprKind::Const(Const::Int(n)) => Some(Reach::One(match i32::try_from(*n).ok()? {
                i32::MIN => "INT32_MIN".into(),
                n => n.to_string(),
            })),
            ExprKind::Local(_) | ExprKind::Cell(_) | ExprKind::Field(..) => {
                if let ExprKind::Local(id) = &e.kind
                    && let Some(at) = self.plan.names.iter().position(|(name, _)| name == id)
                {
                    return Some(Reach::Name(at));
                }
                let spot = Spot::of(e)?;
                let (place, _) = self.fun.spot(&spot)?;
                let stays = self.is_calm || spot.local().is_some();
                (stays && !self.changed.has(&spot)).then_some(Reach::One(place))
            }
            ExprKind::Call(..) => {
                let (list, _) = self
                    .asks(e, "list.count")
                    .filter(|(list, _)| self.is_list(list))?;
                if let Some((_, count)) = self.fun.opened_part(&list) {
                    return Some(Reach::One(format!("(int32_t){count}")));
                }
                let (place, _) = self.fun.spot(&list)?;
                Some(Reach::One(format!(
                    "(int32_t){}->head.count",
                    super::place::arrow_base(&place)
                )))
            }
            ExprKind::Binary(BinaryOp::Add, a, b) => {
                let (a, b) = two(a, b)?;
                Some(Reach::Op("add", a, b, e))
            }
            ExprKind::Binary(BinaryOp::Sub, a, b) => {
                let (a, b) = two(a, b)?;
                Some(Reach::Op("sub", a, b, e))
            }
            ExprKind::Binary(BinaryOp::Mul, a, b) => {
                let (a, b) = two(a, b)?;
                Some(Reach::Op("mul", a, b, e))
            }
            _ => None,
        }
    }

    fn name(&mut self, id: LocalId, reach: Option<Reach>) {
        if let Some(reach) = reach.filter(|_| !self.changed.has(&Spot::from(id))) {
            self.plan.names.push((id, reach));
        }
    }

    fn range(&self, start: &Expr, end: &Expr, exclusive: bool) -> Option<Reach> {
        let (start, end) = (self.reach(start)?, self.reach(end)?);
        Some(Reach::Range(Box::new(start), Box::new(end), exclusive))
    }

    /// `list[index]`, which is `access`.
    fn access(&mut self, list: Spot, index: &Expr, access: *const Expr) {
        if self.is_list(&list)
            && let Some(reach) = self.reach(index)
        {
            self.plan.checks.push((reach, Of::Open(list), access));
        }
    }

    /// The same for a list that lies in a struct.
    fn held_access(&mut self, ty: TyId, index: &Expr, access: *const Expr) {
        if let Some((_, count)) = self.fun.held_items(ty)
            && let Some(reach) = self.reach(index)
        {
            self.plan.checks.push((reach, Of::Held(count), access));
        }
    }
}

impl Visitor for Search<'_, '_, '_> {
    /// Only goes where every round comes by. What stands behind a condition may rely on it.
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) => {
                if let [list, index] = &args[..]
                    && self.fun.cx.is_intrinsic(*func, "list.at")
                    && !self.fun.cx.proofs.is_safe(e)
                {
                    if let Some(ty) = self.fun.held(list) {
                        self.held_access(ty, index, e);
                    } else if let Some(spot) = Spot::of(list) {
                        self.access(spot, index, e);
                    }
                }
                read::walk_expr(self, e);
            }
            ExprKind::If(first, ..)
            | ExprKind::And(first, _)
            | ExprKind::Or(first, _)
            | ExprKind::Match(first, _) => self.expr(first),
            ExprKind::Closure(..) | ExprKind::Quantifier(_) => {}
            _ => read::walk_expr(self, e),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(id, value) => {
                self.expr(value);
                let reach = self.reach(value);
                self.name(*id, reach);
            }
            StmtKind::For {
                pattern,
                iter:
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    },
                body,
            } => {
                self.expr(start);
                self.expr(end);
                if let Pattern::Bind(PatternVar::Local(id)) = pattern {
                    let reach = self.range(start, end, *exclusive);
                    self.name(*id, reach);
                }
                self.expr(body);
            }
            StmtKind::While(cond, _) => self.expr(cond),
            _ => read::walk_stmt(self, s),
        }
    }

    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            let mut ty = self.fun.locals[id].ty;
            for step in &place.path {
                if let PlaceStep::Index(index) = step
                    && self.fun.cx.layouts.is_held(ty)
                    && !self.fun.cx.proofs.is_index_safe(index)
                {
                    self.held_access(ty, index, index);
                }
                ty = self.fun.ty_behind(ty, step);
            }
        }
        if let Some((spot, Some(PlaceStep::Index(index)))) = Spot::of_place(place)
            && !self.fun.cx.proofs.is_index_safe(index)
        {
            self.access(spot, index, index);
        }
        read::walk_place(self, place);
    }
}

/// How many rounds a loop has, when the text says it.
fn rounds(start: &Expr, end: &Expr) -> Option<i128> {
    match (&start.kind, &end.kind) {
        (ExprKind::Const(Const::Int(a)), ExprKind::Const(Const::Int(b))) => Some(b - a),
        _ => None,
    }
}

impl<'p> Fun<'_, 'p> {
    /// What can be checked before the loop `for local in start..end`, if that is worth it.
    pub(super) fn plan(
        &self,
        local: Option<LocalId>,
        [start, end]: [&'p Expr; 2],
        exclusive: bool,
        body: &'p Expr,
    ) -> Option<Plan> {
        let options = &self.cx.options;
        if options.develop
            || options.optimize == Optimize::Size
            || self.sure.is_some()
            || self.has_defer
            || self.is_dead
            || rounds(start, end).is_some_and(|n| n < FEW)
        {
            return None;
        }
        let mut changed = Changed::default();
        changed.expr(body);
        let mut search = Search {
            fun: self,
            changed,
            is_calm: self.is_calm(&[start, end, body]),
            plan: Plan::default(),
        };
        if let Some(id) = local {
            let reach = search.range(start, end, exclusive);
            search.name(id, reach);
        }
        search.expr(body);
        let plan = search.plan;
        (!plan.checks.is_empty()).then_some(plan)
    }

    /// Whether the check of an operation is one that the loop around may have done already.
    pub(super) fn is_sure(&self, e: *const Expr) -> bool {
        self.sure.as_ref().is_some_and(|all| all.contains(&e))
    }

    /// Writes a loop with the checks of a plan, or as it is if there is nothing to gain. `write` writes the loop.
    pub(super) fn with_plan(&mut self, mut plan: Plan, write: impl FnOnce(&mut Self)) {
        let count_of = |fun: &Self, list: &Of| match list {
            Of::Open(spot) => fun.count_of(spot).map(str::to_owned),
            Of::Held(count) => Some(count.to_string()),
        };
        plan.checks
            .retain(|(_, list, _)| count_of(self, list).is_some());
        if plan.checks.is_empty() {
            write(self);
            return;
        }
        let mut needed = vec![false; plan.names.len()];
        let mut sure = HashSet::new();
        for (reach, _, access) in &plan.checks {
            sure.insert(*access);
            note(reach, &plan.names, &mut needed, &mut sure);
        }
        self.sure = Some(sure);
        let ((), body) = self.inside(write);
        self.sure = None;
        // C has no two labels of one name in a function.
        let is_once =
            !body.text.contains(SURE) || body.text.len() > MOST || body.text.contains("goto ");
        let checked = Aside {
            text: with_checks(&body.text),
            ..body.clone()
        };
        if is_once {
            self.braces("", &checked);
            return;
        }
        let mut names: Vec<String> = Vec::new();
        for ((_, reach), needed) in plan.names.iter().zip(needed) {
            let name = if needed { self.temp().0 } else { String::new() };
            if needed {
                let text = spell(reach, &names);
                self.line(&format!("mos_span {name} = {text};"));
                self.declared += 1;
            }
            names.push(name);
        }
        let mut checks: Vec<String> = Vec::new();
        for (reach, list, _) in &plan.checks {
            let count = count_of(self, list).expect("only these are left");
            let check = format!("mos_span_within({}, {count})", spell(reach, &names));
            if !checks.contains(&check) {
                checks.push(check);
            }
        }
        self.braces(&format!("if ({})", checks.join(" && ")), &body);
        self.braces("else", &checked);
    }
}

/// Notes the names and the operations that a number is made of.
fn note(
    reach: &Reach,
    names: &[(LocalId, Reach)],
    needed: &mut [bool],
    sure: &mut HashSet<*const Expr>,
) {
    match reach {
        Reach::One(_) => {}
        Reach::Name(at) => {
            if !std::mem::replace(&mut needed[*at], true) {
                note(&names[*at].1, names, needed, sure);
            }
        }
        Reach::Op(_, a, b, e) => {
            sure.insert(*e);
            note(a, names, needed, sure);
            note(b, names, needed, sure);
        }
        Reach::Range(a, b, _) => {
            note(a, names, needed, sure);
            note(b, names, needed, sure);
        }
    }
}

/// The text of a loop with all of its checks. A name of the program can have the same letters inside of it, as in `s_mos_sure_`.
fn with_checks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(SURE) {
        out.push_str(&text[from..at]);
        let is_inside = out.ends_with(|c: char| c == '_' || c.is_ascii_alphanumeric());
        out.push_str(if is_inside { SURE } else { "mos_" });
        from = at + SURE.len();
    }
    out + &text[from..]
}

fn spell(reach: &Reach, names: &[String]) -> String {
    let mut out = String::new();
    match reach {
        Reach::One(text) => _ = write!(out, "mos_span_of({text})"),
        Reach::Name(at) => out.clone_from(&names[*at]),
        Reach::Op(op, a, b, _) => {
            _ = write!(
                out,
                "mos_span_{op}({}, {})",
                spell(a, names),
                spell(b, names)
            );
        }
        Reach::Range(a, b, exclusive) => {
            let (a, b) = (spell(a, names), spell(b, names));
            _ = write!(out, "mos_span_range({a}, {b}, {exclusive})");
        }
    }
    out
}
