//! Code in rules that runs only while the conditions in front of it hold.
//!
//! The checker takes the condition of `when all != 0 { set width = 1px * (100 / all) }` as a proof for the code in the braces, so that code
//! can't run without it. But backends run every code of a view whenever it is out of date: whether a rule holds is often known only to the
//! scene. So [`crate::mono`] puts the condition into the value, as in `if all != 0 { 1px * (100 / all) } else { none }`, which changes nothing
//! because the rule doesn't count then. Only values that somebody could notice get this: those that can stop the program or do something, and
//! those in which something becomes a value of a refinement type, because the condition may be its proof. The same goes for a condition behind
//! another one.
//!
//! What only the scene knows, such as `hovered`, proves nothing and stays out of it.

use mosaic_base::{BitSet, Idx};

use crate::{
    Attr, Code, CompId, CompUse, Component, Conversion, Expr, ExprKind, LocalId, Node, Program,
    Rule, StyleCond, Ty, TypeTable, UnaryOp, mono,
    opt::facts::Facts,
    visit::{
        read,
        write::{self, VisitorMut},
    },
};

/// Does this for the components in `new`, and says whether anything changed. Needs up-to-date effects, and what [`crate::text`] writes down.
pub(crate) fn add(program: &mut Program, new: &BitSet) -> bool {
    let has_rules = |comp: &Component| {
        let mut found = Find(false);
        read::Visitor::component(&mut found, comp);
        found.0
    };
    let comps: Vec<CompId> = (program.comps.iter_enumerated())
        .filter(|(id, comp)| new.contains(id.index()) && has_rules(comp))
        .map(|(id, _)| id)
        .collect();
    if comps.is_empty() {
        return false;
    }
    let facts = Facts::new(program);
    let mut changed = false;
    for id in comps {
        let empty = mono::empty_component(&program.comps[id]);
        let mut comp = std::mem::replace(&mut program.comps[id], empty);
        let mut pass = Pass {
            program,
            facts: &facts,
            comp: id,
            changed: false,
        };
        pass.component(&mut comp);
        changed |= pass.changed;
        program.comps[id] = comp;
    }
    changed
}

/// Whether there is a rule with a condition that the program computes.
struct Find(bool);

impl read::Visitor for Find {
    fn style_cond(&mut self, cond: &StyleCond) {
        self.0 |= matches!(cond, StyleCond::Code(_));
        read::walk_style_cond(self, cond);
    }
}

struct Pass<'p> {
    program: &'p mut Program,
    facts: &'p Facts,
    comp: CompId,
    changed: bool,
}

impl VisitorMut for Pass<'_> {
    fn node(&mut self, block: crate::BlockId, node: &mut Node) {
        self.rules(&mut node.rules);
        write::walk_node(self, block, node);
    }
    fn comp_use(&mut self, usage: &mut CompUse) {
        self.rules(&mut usage.outer_rules);
        write::walk_comp_use(self, usage);
    }
}

impl Pass<'_> {
    fn rules(&mut self, rules: &mut [Rule]) {
        for rule in rules {
            self.cond(&mut rule.cond, None);
            let Some(known) = known(&rule.cond, true) else {
                continue;
            };
            for attr in &mut rule.attrs {
                self.attr_value(attr, &known);
            }
        }
    }

    /// Guards the parts of a condition by those in front of them, and by what is known around it.
    fn cond(&mut self, cond: &mut StyleCond, before: Option<&Code>) {
        match cond {
            StyleCond::Code(code) => {
                if let Some(before) = before
                    && self.is_noticed(&code.expr)
                {
                    *code = join(before, code, true);
                    self.changed = true;
                }
            }
            StyleCond::Not(inner) => self.cond(inner, before),
            StyleCond::Any(parts) => parts.iter_mut().for_each(|part| self.cond(part, before)),
            StyleCond::All(parts) => {
                let mut before = before.cloned();
                for part in parts {
                    self.cond(part, before.as_ref());
                    before = both(before, known(part, true));
                }
            }
            _ => {}
        }
    }

    fn attr_value(&mut self, attr: &mut Attr, known: &Code) {
        let code = &mut attr.value;
        if !self.is_noticed(&code.expr) {
            return;
        }
        let (ty, span) = (code.expr.ty, code.expr.span);
        let is_optional = matches!(self.program.types.get(ty), Ty::Optional(_));
        let optional = if is_optional {
            ty
        } else {
            self.program.types.intern(Ty::Optional(ty))
        };
        *code = with(known, code, |cond, value| {
            let value = if is_optional {
                value
            } else {
                Expr::new(ExprKind::Some(Box::new(value)), optional, span)
            };
            let none = Expr::new(ExprKind::None, optional, span);
            let kind = ExprKind::If(Box::new(cond), Box::new(value), Some(Box::new(none)));
            Expr::new(kind, optional, span)
        });
        self.changed = true;
    }

    /// Whether anybody can notice that an expression runs, other than by its value, or whether it needs the condition as a proof.
    fn is_noticed(&self, e: &Expr) -> bool {
        let mut proved = Proved(false);
        read::Visitor::expr(&mut proved, e);
        proved.0 || !self.facts.droppable(self.program, Some(self.comp), e)
    }
}

/// Whether something becomes a value of a refinement type without a test.
struct Proved(bool);

impl read::Visitor for Proved {
    fn expr(&mut self, e: &Expr) {
        self.0 |= matches!(e.kind, ExprKind::Convert(Conversion::Refine, _));
        read::walk_expr(self, e);
    }
}

/// What the program knows for certain while a condition holds, or while it doesn't: a code that is true then.
pub(crate) fn known(cond: &StyleCond, holds: bool) -> Option<Code> {
    match cond {
        StyleCond::Code(code) if holds => Some(code.clone()),
        StyleCond::Code(code) => {
            let mut code = code.clone();
            let (span, value) = (code.expr.span, Box::new(code.expr));
            code.expr = Expr::new(ExprKind::Unary(UnaryOp::Not, value), TypeTable::BOOL, span);
            Some(code)
        }
        StyleCond::Not(inner) => known(inner, !holds),
        // All of them hold, or none does: each part says something.
        StyleCond::All(parts) if holds => every(parts, holds),
        StyleCond::Any(parts) if !holds => every(parts, holds),
        // One of them, and nobody knows which.
        StyleCond::All(parts) | StyleCond::Any(parts) => {
            let mut all = parts.iter().map(|part| known(part, holds));
            let first = all.next()??;
            all.try_fold(first, |so_far, part| Some(join(&so_far, &part?, false)))
        }
        _ => None,
    }
}

fn every(parts: &[StyleCond], holds: bool) -> Option<Code> {
    let known = parts.iter().map(|part| known(part, holds));
    known.fold(None, both)
}

fn both(a: Option<Code>, b: Option<Code>) -> Option<Code> {
    match (a, b) {
        (Some(a), Some(b)) => Some(join(&a, &b, true)),
        (a, b) => a.or(b),
    }
}

/// `a && b`, or `a || b`.
fn join(a: &Code, b: &Code, is_and: bool) -> Code {
    with(a, b, |a, b| {
        let (span, a, b) = (b.span, Box::new(a), Box::new(b));
        let kind = if is_and {
            ExprKind::And(a, b)
        } else {
            ExprKind::Or(a, b)
        };
        Expr::new(kind, TypeTable::BOOL, span)
    })
}

/// A code out of two. In a function that makes a view, both use the locals of the function and have none.
fn with(a: &Code, b: &Code, make: impl FnOnce(Expr, Expr) -> Expr) -> Code {
    struct Shift(usize);
    impl VisitorMut for Shift {
        fn local(&mut self, id: &mut LocalId) {
            *id = LocalId::new(id.index() + self.0);
        }
    }
    let mut second = b.expr.clone();
    if !a.locals.is_empty() {
        Shift(a.locals.len()).expr(&mut second);
    }
    let mut locals = a.locals.clone();
    locals.raw.extend(b.locals.iter().cloned());
    let mut deps = a.deps.clone();
    deps.union_with(&b.deps);
    Code {
        locals,
        expr: make(a.expr.clone(), second),
        deps,
        needs_size: a.needs_size || b.needs_size,
    }
}
