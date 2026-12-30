//! Going on where something isn't known.
//!
//! What needs the time or the size of a text stops with [`Stop::Unknown`]. Where that comes out of an expression that only gives a value, as [`Browser::is_quiet`] finds out, the
//! expression has a value that isn't known, and the program goes on with it. If it ends up in a node, that is a hole. If a place for blocks depends on it, the
//! place stays empty with a [`GAP`] before it, and the runtime makes its blocks anew. [`super::room`] says what isn't shown around both.

use std::collections::HashSet;
use std::rc::Rc;

use mosaic_base::{Span, Symbol};

use super::dom::{Id, What};
use super::html::GAP;
use super::run::{Browser, Result, Scope, Stop, asks};
use super::value::{Kind, Props, Slot, V};
use super::visitor::{unknown, unknown_about};
use crate::js::tree::{Binding, Call, StmtKind, Unary};
use crate::js::walk::{Visit, declared, read as walk};
use crate::js::{Expr, Func, Stmt, Var, Vars};

/// A node of which something isn't known.
#[derive(Clone)]
pub(super) struct Hole {
    /// A text, an element, or the comment before a place for blocks.
    pub node: Id,
    pub part: Part,
    pub what: &'static str,
    /// Where the calls are that led to it, as in [`super::run::Wait`].
    pub at: Vec<Span>,
}

/// What isn't known of a node.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Part {
    /// Its colors and the like, which have nothing to do with its size.
    Look,
    /// Its size too.
    Size,
    /// What is in it.
    Contents,
}

/// What is put back when a place for blocks is given up in the middle.
pub(super) struct Before<'a> {
    made: usize,
    kept: Vec<(V<'a>, Props<'a>)>,
}

/// Functions of the runtime that make the blocks of the place that they get.
const PLACES: &[&str] = &[
    "choose",
    "each",
    "eachKeyed",
    "eachVarying",
    "eachLazy",
    "show",
];

/// Those that only change the element that they get.
const DRESS: &[&str] = &[
    "setChosen",
    "setDirection",
    "setField",
    "setIcon",
    "setInputKind",
    "setLink",
    "setRange",
    "setSelection",
    "setTheme",
];

/// Those that do nothing before some time has passed.
const LATER: &[&str] = &["followClocks"];

/// Those that remember what they have found out, or whether a list has to be copied, which nobody can tell. And one that ends the program.
const REMEMBER: &[&str] = &[
    "getKept",
    "keep",
    "lend",
    "localeOf",
    "makeRuler",
    "ownList",
    "ownMap",
    "ownSet",
    "ownStruct",
    "share",
    "stop",
    "textSize",
    "turnTime",
];

/// Those of them whose value belongs to whoever has called them.
const OWN: &[&str] = &["ownList", "ownMap", "ownSet", "ownStruct"];

/// Those that give a function which does so for the one that they get.
const KEEP: &[&str] = &["memo", "whenAsked"];

/// Methods that change nothing about what they belong to.
const PURE: &[&str] = &[
    "at",
    "charAt",
    "charCodeAt",
    "codePointAt",
    "concat",
    "endsWith",
    "entries",
    "every",
    "exec",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "get",
    "getDate",
    "getDay",
    "getFullYear",
    "getHours",
    "getMinutes",
    "getMonth",
    "getSeconds",
    "getTime",
    "getTimezoneOffset",
    "getUTCDate",
    "getUTCDay",
    "getUTCFullYear",
    "getUTCMonth",
    "has",
    "includes",
    "indexOf",
    "join",
    "keys",
    "lastIndexOf",
    "map",
    "match",
    "padEnd",
    "padStart",
    "reduce",
    "repeat",
    "replace",
    "replaceAll",
    "slice",
    "some",
    "split",
    "startsWith",
    "substring",
    "test",
    "toDateString",
    "toFixed",
    "toISOString",
    "toLowerCase",
    "toReversed",
    "toSorted",
    "toString",
    "toUpperCase",
    "trim",
    "trimEnd",
    "trimStart",
    "values",
    "with",
];

/// Those that change it.
const CHANGES: &[&str] = &[
    "add", "clear", "delete", "fill", "pop", "push", "reverse", "set", "setHours", "shift", "sort",
    "splice", "unshift",
];

/// Those of [`PURE`] that give a new list.
const COPIES: &[&str] = &[
    "concat",
    "filter",
    "flat",
    "flatMap",
    "map",
    "slice",
    "split",
    "toReversed",
    "toSorted",
    "with",
];

const GLOBALS: &[&str] = &[
    "Array",
    "BigInt",
    "Boolean",
    "Error",
    "Number",
    "RangeError",
    "String",
    "TypeError",
    "decodeURIComponent",
    "encodeURIComponent",
    "isFinite",
    "isNaN",
    "parseFloat",
    "parseInt",
];

const CLASSES: &[&str] = &[
    "Array",
    "Date",
    "Error",
    "Map",
    "RangeError",
    "Set",
    "TypeError",
];

impl<'a> Browser<'a> {
    /// Writes down that something of a node isn't known, if that is so. `part` is `style`, `data` for classes and the like, or nothing for the node itself.
    pub fn leaves(&self, node: Id, part: &str, name: &str, values: &[V<'a>]) -> bool {
        let is_private =
            part.is_empty() && (name.starts_with(['_', '$']) || name.starts_with("on"));
        if !self.leaves_out || is_private {
            return false;
        }
        let Some(what) = values.iter().find_map(unknown_about) else {
            return false;
        };
        let is_look = match part {
            "style" => matches!(
                name,
                "color" | "background" | "backgroundColor" | "backgroundImage" | "opacity"
            ),
            // The styles of the program don't look at these.
            "" => matches!(name, "title" | "href" | "ariaLabel") || name.starts_with("ariaValue"),
            _ => false,
        };
        self.leave(Hole {
            node,
            part: if is_look { Part::Look } else { Part::Size },
            what,
            at: self.here(what).at,
        });
        true
    }

    fn leave(&self, hole: Hole) {
        self.waits_because(hole.what, hole.at.clone());
        self.holes.borrow_mut().push(hole);
    }

    /// Calls a function of the runtime with something that may not be known.
    pub fn call_or_leave(&self, var: Var, f: &V<'a>, args: Vec<V<'a>>) -> Result<'a> {
        let name = self.script.vars.name(var);
        let (name, first) = (name.as_str(), args.first().cloned());
        if LATER.contains(&name) && self.is_of_runtime(var) {
            self.waits_for("something that happens later");
            return Ok(V::Undefined);
        }
        let Some(first) = first.filter(|_| self.is_of_runtime(var)) else {
            return self.call(f, args);
        };
        self.leave_later(name, &args);
        if PLACES.contains(&name) {
            let before = self.before();
            return match self.call(f, args) {
                Err(Stop::Unknown(what, at)) => {
                    self.leave_place(&first, before, what, at)?;
                    Ok(V::Undefined)
                }
                other => other,
            };
        }
        if name == "setContext" {
            let value = args.get(1).cloned().unwrap_or(V::Undefined);
            return match self.call(f, args) {
                Err(Stop::Unknown(..)) => {
                    self.set_at(&first, &V::str("_v"), value)?;
                    Ok(V::Undefined)
                }
                other => other,
            };
        }
        let Some(Kind::Node(node)) = first.kind().filter(|_| DRESS.contains(&name)) else {
            return self.call(f, args);
        };
        match self.call(f, args) {
            Err(Stop::Unknown(what, at)) => {
                self.leave(Hole {
                    node: *node,
                    part: Part::Size,
                    what,
                    at,
                });
                Ok(V::Undefined)
            }
            other => other,
        }
    }

    /// Notes elements whose contents come or move after the first layout. A page that only exists because something could be left out shows nothing that moves.
    fn leave_later(&self, name: &str, args: &[V<'a>]) {
        let node = match (name, args) {
            // `watchSize(o, el, f)` of a component that has asked for its own size, which stands in `known`.
            ("watchSize", [_, node, f, ..]) => {
                let Some(Kind::Func(_, scope)) = f.kind() else {
                    return;
                };
                let known = scope.named("known", &self.script.vars);
                known
                    .filter(|known| matches!(known, V::Num(0.0)))
                    .map(|_| node)
            }
            ("arranging", [node, ..]) => Some(node),
            _ => None,
        };
        if let Some(Kind::Node(node)) = node.and_then(V::kind) {
            self.later.borrow_mut().push(Hole {
                node: *node,
                part: Part::Contents,
                what: "the size of a view",
                at: Vec::new(),
            });
        }
    }

    fn before(&self) -> Before<'a> {
        let kept = ["now", "adopting"].into_iter().filter_map(|name| {
            let object = self.named(name).ok()?;
            let V::Obj(o) = &object else {
                return None;
            };
            let props = o.props.borrow().clone();
            Some((object, props))
        });
        Before {
            made: self.made.borrow().len(),
            kept: kept.collect(),
        }
    }

    /// Takes away what a place has made so far, and puts a [`GAP`] there.
    fn leave_place(
        &self,
        place: &V<'a>,
        before: Before<'a>,
        what: &'static str,
        at: Vec<Span>,
    ) -> Result<'a, ()> {
        for (object, props) in before.kept {
            if let V::Obj(o) = &object {
                *o.props.borrow_mut() = props;
            }
        }
        let node = |name: &str| -> Result<'a, Option<Id>> {
            Ok(
                match self
                    .own(place, Symbol::new(name))?
                    .as_ref()
                    .and_then(V::kind)
                {
                    Some(Kind::Node(id)) => Some(*id),
                    _ => None,
                },
            )
        };
        let (next, parent) = (node("_at")?, node("_parent")?);
        let mut dom = self.dom.borrow_mut();
        for (first, last) in self.made.borrow_mut().split_off(before.made) {
            let siblings = dom
                .parent(first)
                .map_or(&[][..], |parent| dom.children(parent));
            let find = |id: Id| siblings.iter().position(|other| *other == id);
            let all = match (find(first), find(last)) {
                (Some(start), Some(end)) if start <= end => siblings[start..=end].to_vec(),
                _ => vec![first, last],
            };
            for id in all {
                dom.remove(id);
            }
        }
        let Some(parent) = parent.or_else(|| dom.parent(next?)) else {
            return asks("a place that is nowhere");
        };
        let old = match next {
            Some(next) => dom.sibling(next, -1),
            None => dom.children(parent).last().copied(),
        };
        let is_gap = |id: &Id| matches!(dom.what(*id), What::Comment(text) if text == GAP);
        let node = match old.filter(is_gap) {
            Some(gap) => gap,
            None => {
                let gap = dom.add(What::Comment(GAP.to_owned()), true);
                dom.insert(parent, gap, next);
                gap
            }
        };
        drop(dom);
        self.leave(Hole {
            node,
            part: Part::Size,
            what,
            at,
        });
        Ok(())
    }

    /// The value of an expression that doesn't stop what is around it if it isn't known.
    pub fn settled(&self, e: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a> {
        match self.expr(e, scope) {
            Err(Stop::Unknown(what, _)) if self.is_quiet(e, scope) => Ok(unknown(what)),
            other => other,
        }
    }

    /// Whether all that an expression does is to give a value. What can't be told from looking at it does more.
    fn is_quiet(&self, e: &Expr, scope: &Rc<Scope<'a>>) -> bool {
        let mut look = Look::new(self, scope.clone());
        look.declare(|names| names.expr(e));
        look.expr(e);
        let mut seen: Vec<Called<'a>> = Vec::new();
        let mut next = look.end();
        while let Some(called) = next.as_mut().and_then(Vec::pop) {
            let is_same = |other: &Called<'a>| {
                std::ptr::eq(other.func, called.func) && Rc::ptr_eq(&other.scope, &called.scope)
            };
            // Looking is work too.
            if seen.iter().any(is_same) || self.go_through(100).is_err() {
                continue;
            }
            let mut look = Look::new(self, called.scope.clone());
            look.remembers = self.is_kept(called.func);
            look.declare(|names| names.func(called.func));
            look.func(called.func);
            seen.push(called);
            let Some(more) = look.end() else {
                return false;
            };
            next.get_or_insert_default().extend(more);
        }
        next.is_some()
    }

    /// Whether a function is inside of one in [`KEEP`].
    fn is_kept(&self, func: &Func) -> bool {
        struct Inside<'f>(&'f Func, bool);
        impl Visit for Inside<'_> {
            fn func(&mut self, f: &Func) {
                self.1 |= std::ptr::eq(self.0, f);
                walk::func(self, f);
            }
        }
        let mut inside = Inside(func, false);
        for var in KEEP.iter().filter_map(|name| self.runtime(name)) {
            if let Some(item) = self.item_of(var) {
                inside.expr(item);
            }
        }
        inside.1
    }
}

/// A function that may be called.
struct Called<'a> {
    func: &'a Func,
    scope: Rc<Scope<'a>>,
}

/// Looks at one function, or at an expression.
struct Look<'b, 'a> {
    browser: &'b Browser<'a>,
    scope: Rc<Scope<'a>>,
    /// The variables that are declared in it.
    own: HashSet<Var>,
    /// Those that only have lists and objects that were made there.
    fresh: HashSet<Var>,
    /// It may change what it remembers.
    remembers: bool,
    is_quiet: bool,
    called: Vec<Called<'a>>,
}

impl<'b, 'a> Look<'b, 'a> {
    fn new(browser: &'b Browser<'a>, scope: Rc<Scope<'a>>) -> Self {
        Self {
            browser,
            scope,
            own: HashSet::new(),
            fresh: HashSet::new(),
            remembers: false,
            is_quiet: true,
            called: Vec::new(),
        }
    }

    /// Finds the variables first, which can be used above their declaration.
    fn declare(&mut self, look: impl FnOnce(&mut Names<'_>)) {
        let mut names = Names {
            vars: &self.browser.script.vars,
            own: HashSet::new(),
            fresh: HashSet::new(),
            other: HashSet::new(),
        };
        look(&mut names);
        self.fresh = (names.fresh.iter().copied())
            .filter(|var| !names.other.contains(var))
            .collect();
        self.own = names.own;
    }

    /// What it calls, if it is quiet as far as it goes.
    fn end(self) -> Option<Vec<Called<'a>>> {
        self.is_quiet.then_some(self.called)
    }

    fn can_change(&self, to: &Expr) -> bool {
        self.remembers
            || match to {
                Expr::Var(var) => self.own.contains(var),
                Expr::Member(of, ..) => self.is_fresh(of),
                Expr::Index(sides, _) => self.is_fresh(&sides.0),
                Expr::Array(items) => {
                    (items.iter()).all(|item| *item == Expr::Hole || self.can_change(item))
                }
                _ => false,
            }
    }

    fn is_fresh(&self, e: &Expr) -> bool {
        match e {
            Expr::Var(var) => self.fresh.contains(var),
            Expr::New(_) => true,
            _ => false,
        }
    }

    /// A value that is there already, without running anything of the program for it.
    fn value(&self, e: &Expr) -> Option<V<'a>> {
        match e {
            Expr::Var(var) if self.own.contains(var) => None,
            Expr::Var(var) => match self.scope.get(*var) {
                Some(value) => Some(value),
                None if self.browser.item_of(*var).is_some() => self.browser.item(*var).ok(),
                None => None,
            },
            Expr::Member(of, name, _) => {
                let V::Obj(mut at) = self.value(of)? else {
                    return None;
                };
                loop {
                    let up = {
                        let props = at.props.borrow();
                        match props.get(name.text) {
                            Some(Slot::Value(value)) => return Some(value.clone()),
                            Some(Slot::Getter(_)) => return None,
                            None => props.proto.clone(),
                        }
                    };
                    at = up?;
                }
            }
            _ => None,
        }
    }

    /// Whoever gets this may call it.
    fn may_call(&mut self, value: &V<'a>) -> bool {
        let Some(Kind::Func(func, scope)) = value.kind() else {
            return false;
        };
        self.called.push(Called {
            func,
            scope: scope.clone(),
        });
        true
    }

    /// One of the functions in a table.
    fn may_call_any(&mut self, table: &V<'a>) -> bool {
        let V::Obj(o) = table else {
            return false;
        };
        let values: Vec<V<'a>> = match &o.kind {
            Kind::List(list) => list.borrow().clone(),
            Kind::Plain => {
                let props = o.props.borrow();
                let slots = props.names().into_iter().filter_map(|name| props.get(name));
                let value = |slot: &Slot<'a>| match slot {
                    Slot::Value(value) | Slot::Getter(value) => value.clone(),
                };
                slots.map(value).collect()
            }
            _ => return false,
        };
        values.iter().all(|value| self.may_call(value))
    }

    fn is_quiet_call(&mut self, call: &Call) -> bool {
        match &call.callee {
            // Where such a function comes from, it was looked at.
            Expr::Var(var) if self.own.contains(var) => true,
            Expr::Var(var) => {
                let name = self.browser.script.vars.name(*var);
                let remembers = REMEMBER.contains(&name.as_str());
                remembers && self.browser.is_of_runtime(*var)
                    || (self.value(&call.callee)).is_some_and(|value| self.may_call(&value))
            }
            Expr::Global(name) => GLOBALS.contains(&name.as_str()),
            Expr::Func(func) => {
                self.func(func);
                true
            }
            Expr::Index(sides, _) => {
                self.expr(&sides.0);
                self.expr(&sides.1);
                (self.value(&sides.0)).is_some_and(|table| self.may_call_any(&table))
            }
            Expr::Member(of, name, _) => {
                let name = name.text.as_str();
                if let Expr::Global(global) = &**of {
                    return match global.as_str() {
                        "Array" | "BigInt" | "JSON" | "Math" | "Number" | "String" => true,
                        "Object" if name == "assign" => {
                            let to = call.args.first();
                            to.is_some_and(|to| matches!(to, Expr::Object(_)) || self.is_fresh(to))
                        }
                        "Object" => true,
                        "Date" | "performance" => name == "now",
                        _ => false,
                    };
                }
                self.expr(of);
                if let Some(value) = self.value(&call.callee) {
                    return self.may_call(&value);
                }
                PURE.contains(&name)
                    || CHANGES.contains(&name) && (self.remembers || self.is_fresh(of))
            }
            _ => false,
        }
    }
}

impl Visit for Look<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Assign(_, sides) => self.is_quiet &= self.can_change(&sides.0),
            Expr::Update { of, .. } | Expr::Unary(Unary::Delete, of) => {
                self.is_quiet &= self.can_change(of);
            }
            Expr::Raw(_) | Expr::Yield(_) | Expr::YieldAll(_) | Expr::Await(_) => {
                self.is_quiet = false;
            }
            Expr::New(call) => {
                self.is_quiet &= matches!(&call.callee, Expr::Global(name)
                    if CLASSES.contains(&name.as_str()));
            }
            Expr::Call(call) => {
                self.is_quiet = self.is_quiet && self.is_quiet_call(call);
                for arg in &call.args {
                    self.expr(arg);
                }
                return;
            }
            Expr::Var(_) => {
                if let Some(value) = self.value(e) {
                    self.may_call(&value);
                }
            }
            _ => {}
        }
        if self.is_quiet {
            walk::expr(self, e);
        }
    }
}

/// The variables of a function, and of those inside of it.
struct Names<'v> {
    vars: &'v Vars,
    own: HashSet<Var>,
    fresh: HashSet<Var>,
    /// Those that get something else at some time.
    other: HashSet<Var>,
}

impl Names<'_> {
    fn gets(&mut self, var: Var, value: &Expr) {
        let is_new = match value {
            Expr::Array(_) | Expr::Object(_) => true,
            Expr::New(call) => matches!(&call.callee, Expr::Global(name)
                if CLASSES.contains(&name.as_str())),
            Expr::Call(call) => match &call.callee {
                Expr::Member(_, name, _) => COPIES.contains(&name.text.as_str()),
                Expr::Var(var) => OWN.contains(&self.vars.name(*var).as_str()),
                _ => false,
            },
            _ => false,
        };
        if is_new {
            self.fresh.insert(var);
        } else {
            self.other.insert(var);
        }
    }

    /// It has something from outside.
    fn given(&mut self, name: &Binding) {
        declared(name, &mut |var| {
            self.other.insert(var);
        });
    }
}

impl Visit for Names<'_> {
    fn expr(&mut self, e: &Expr) {
        if let Expr::Assign(_, sides) = e
            && let Expr::Var(var) = sides.0
        {
            self.gets(var, &sides.1);
        }
        walk::expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(_, parts) => {
                for (name, value) in parts {
                    match (name, value) {
                        (Binding::Var(var), Some(value)) => self.gets(*var, value),
                        _ => self.given(name),
                    }
                }
            }
            StmtKind::ForOf(of) => self.given(&of.item),
            _ => {}
        }
        walk::stmt(self, s);
    }

    fn func(&mut self, f: &Func) {
        self.own.extend(f.rest);
        for (name, _) in &f.params {
            self.given(name);
        }
        walk::func(self, f);
    }

    fn binding(&mut self, b: &Binding) {
        declared(b, &mut |var| {
            self.own.insert(var);
        });
        walk::binding(self, b);
    }
}
