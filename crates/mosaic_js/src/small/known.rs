//! Results that are made and taken apart in the same place.
//!
//! `let r = a ? {_tag: 0, _0: b} : {_tag: 1, _0: c}; if (r._tag === 1) return r; f(r._0)` is `if (!a) return {_tag: 1, _0: c}; f(b)`. The operator `?` after
//! a short function gives such code.

use super::count::Counts;
use super::inline::constant;
use super::leaves;
use crate::js::tree::{Binary, Expr, Name, Prop, Stmt, StmtKind, Var, Vars};
use crate::js::walk::{Visit, VisitMut, read, write};

/// A value of an enum whose case is known.
struct Made {
    tag: f64,
    parts: Vec<(Name, Expr)>,
}

pub(super) fn is_tag(name: Name) -> bool {
    name.text.as_str() == "_tag"
}

/// `{_tag: 0, …}`
pub(super) fn tag_of(e: &Expr) -> Option<f64> {
    let Expr::Object(props) = e else {
        return None;
    };
    let is_plain = |prop: &Prop| matches!(prop, Prop::Named(..));
    match props.first() {
        Some(Prop::Named(name, Expr::Num(tag))) if is_tag(*name) && props.iter().all(is_plain) => {
            Some(*tag)
        }
        _ => None,
    }
}

impl Made {
    fn new(e: Expr, tag: f64) -> Self {
        let Expr::Object(props) = e else {
            unreachable!("it was looked at");
        };
        let parts = props.into_iter().skip(1).map(|prop| match prop {
            Prop::Named(name, value) => (name, value),
            _ => unreachable!("it was looked at"),
        });
        Self {
            tag,
            parts: parts.collect(),
        }
    }
}

/// The variable and the case of `r._tag === 1`, and whether it is `===`.
fn asked(test: &Expr) -> Option<(Var, f64, bool)> {
    let Expr::Binary(op @ (Binary::Eq | Binary::Ne), sides) = test else {
        return None;
    };
    match (&sides.0, &sides.1) {
        (Expr::Member(of, name, false), Expr::Num(tag)) if is_tag(*name) => match **of {
            Expr::Var(var) => Some((var, *tag, *op == Binary::Eq)),
            _ => None,
        },
        _ => None,
    }
}

/// Takes all of them in a list apart, and gives the places of `if`s whose parts are new.
pub fn take_apart(stmts: &mut Vec<Stmt>, counts: &mut Counts, vars: &mut Vars) -> Vec<usize> {
    let mut changed = Vec::new();
    let mut i = 0;
    while i + 1 < stmts.len() {
        if let Some(tag) = has_known(&stmts[i..], counts)
            && let Some((var, _)) = constant(&stmts[i], counts)
            && (stmts[..i].iter()).all(|s| Mentions::count(var, s).0 == 0)
        {
            split(stmts, i, tag, counts, vars);
            changed.push(i);
        }
        i += 1;
    }
    changed
}

/// Whether the first statement makes a value for the second one, which asks for this case.
fn has_known(stmts: &[Stmt], counts: &Counts) -> Option<f64> {
    let (var, Expr::Cond(made)) = constant(&stmts[0], counts)? else {
        return None;
    };
    let (yes, no) = (tag_of(&made.1)?, tag_of(&made.2)?);
    let (test, goes_on) = match &stmts[1].kind {
        StmtKind::If(test, then, _) => (test, !then.last().is_some_and(leaves)),
        StmtKind::Return(Some(Expr::Cond(parts))) => (&parts.0, false),
        StmtKind::Expr(Expr::Cond(parts)) => (&parts.0, true),
        _ => return None,
    };
    let (of, tag, _) = asked(test)?;
    let is_fine = of == var
        && yes != no
        && (tag == yes || tag == no)
        && !(goes_on && stmts[2..].iter().any(|s| Mentions::count(var, s).0 > 0));
    is_fine.then_some(tag)
}

fn split(stmts: &mut Vec<Stmt>, i: usize, tag: f64, counts: &mut Counts, vars: &mut Vars) {
    let nothing = || StmtKind::Return(None);
    let at = stmts[i + 1].at;
    let StmtKind::Let(_, mut parts) = std::mem::replace(&mut stmts[i].kind, nothing()) else {
        unreachable!("it was looked at");
    };
    let Some((crate::js::tree::Binding::Var(var), Some(Expr::Cond(made)))) = parts.pop() else {
        unreachable!("it was looked at");
    };
    let (test, yes, no) = *made;
    let is_yes = tag_of(&yes) == Some(tag);
    let other = tag_of(if is_yes { &no } else { &yes }).expect("it was looked at");
    let (asked_for, other) = if is_yes {
        (Made::new(yes, tag), Made::new(no, other))
    } else {
        (Made::new(no, tag), Made::new(yes, other))
    };
    let test = if is_yes { test } else { test.negated() };
    let one = |kind| Stmt { kind, at };
    let (question, mut then, mut or_else) =
        match std::mem::replace(&mut stmts[i + 1].kind, nothing()) {
            StmtKind::If(question, then, or_else) => (question, then, or_else),
            StmtKind::Return(Some(Expr::Cond(parts))) => {
                let (question, then, or_else) = *parts;
                let give = |e| StmtKind::Return(Some(e));
                (question, vec![one(give(then))], vec![one(give(or_else))])
            }
            StmtKind::Expr(Expr::Cond(parts)) => {
                let (question, then, or_else) = *parts;
                let only = |e| vec![one(StmtKind::Expr(e))];
                (question, only(then), only(or_else))
            }
            _ => unreachable!("it was looked at"),
        };
    let (_, _, is_equal) = asked(&question).expect("it was looked at");
    if !is_equal {
        std::mem::swap(&mut then, &mut or_else);
    }
    let has_end = |stmts: &[Stmt]| stmts.last().is_some_and(leaves);
    if is_equal && has_end(&then) {
        // What comes later belongs to the other case.
        or_else.extend(stmts.drain(i + 2..));
    } else if !is_equal && has_end(&or_else) {
        then.extend(stmts.drain(i + 2..));
    }
    use_parts(&mut then, var, asked_for, counts, vars);
    use_parts(&mut or_else, var, other, counts, vars);
    let rest = stmts.split_off(i + 2);
    stmts.truncate(i);
    let mut put = |test, then, or_else| {
        stmts.push(Stmt {
            kind: StmtKind::If(test, then, or_else),
            at,
        });
    };
    if has_end(&then) {
        put(test, then, Vec::new());
        stmts.extend(or_else);
    } else if has_end(&or_else) {
        put(test.negated(), or_else, Vec::new());
        stmts.extend(then);
    } else {
        put(test, then, or_else);
    }
    stmts.extend(rest);
}

/// Puts constants for the parts of a value in front of statements, which use them instead of the value.
fn use_parts(stmts: &mut Vec<Stmt>, var: Var, made: Made, counts: &mut Counts, vars: &mut Vars) {
    let (mut all, mut with_parts) = (0, 0);
    for s in &*stmts {
        let found = Mentions::count(var, s);
        all += found.0;
        with_parts += found.1;
    }
    let name = vars.name(var);
    let mut new = |reads, value| {
        let part = vars.add(name);
        counts.add(part, reads, var);
        (part, Stmt::constant(part, value))
    };
    let mut first = Vec::new();
    if all > with_parts {
        // Somebody wants all of it.
        let mut props = vec![Prop::Named(Name::new("_tag"), Expr::Num(made.tag))];
        props.extend(
            made.parts
                .into_iter()
                .map(|(name, value)| Prop::Named(name, value)),
        );
        let (whole, s) = new(all, Expr::Object(props));
        first.push(s);
        let mut rename = Parts {
            var,
            tag: None,
            parts: Vec::new(),
            whole: Some(whole),
        };
        stmts.iter_mut().for_each(|s| rename.stmt(s));
    } else {
        let mut parts = Vec::new();
        for (name, value) in made.parts {
            let mut reads = 0;
            for s in &*stmts {
                reads += Mentions::part(var, name, s);
            }
            let (part, s) = new(reads, value);
            first.push(s);
            parts.push((name, part));
        }
        let mut replace = Parts {
            var,
            tag: Some(made.tag),
            parts,
            whole: None,
        };
        stmts.iter_mut().for_each(|s| replace.stmt(s));
    }
    stmts.splice(0..0, first);
}

/// How often a variable is mentioned.
struct Mentions {
    var: Var,
    part: Option<Name>,
    all: u32,
    /// For a part of it, or for this part.
    with_part: u32,
}

impl Mentions {
    fn count(var: Var, s: &Stmt) -> (u32, u32) {
        let mut search = Self {
            var,
            part: None,
            all: 0,
            with_part: 0,
        };
        search.stmt(s);
        (search.all, search.with_part)
    }

    fn part(var: Var, name: Name, s: &Stmt) -> u32 {
        let mut search = Self {
            var,
            part: Some(name),
            all: 0,
            with_part: 0,
        };
        search.stmt(s);
        search.with_part
    }
}

impl Visit for Mentions {
    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Var(var) if *var == self.var => self.all += 1,
            Expr::Member(of, name, false) if **of == Expr::Var(self.var) => {
                self.all += 1;
                self.with_part += u32::from(self.part.is_none_or(|part| part == *name));
            }
            _ => read::expr(self, e),
        }
    }
}

/// Puts other expressions in the place of a value or its parts.
struct Parts {
    var: Var,
    tag: Option<f64>,
    parts: Vec<(Name, Var)>,
    whole: Option<Var>,
}

impl VisitMut for Parts {
    fn expr(&mut self, e: &mut Expr) {
        match (&*e, self.whole) {
            (Expr::Var(var), Some(whole)) if *var == self.var => *e = Expr::Var(whole),
            (Expr::Member(of, name, false), None) if **of == Expr::Var(self.var) => {
                let part = self.parts.iter().find(|(part, _)| part == name);
                *e = match (part, self.tag) {
                    (Some((_, part)), _) => Expr::Var(*part),
                    (None, Some(tag)) if is_tag(*name) => Expr::Num(tag),
                    // A part of a case that this value doesn't have, in code that never runs.
                    _ => Expr::Undefined,
                };
            }
            _ => write::expr(self, e),
        }
    }
}
