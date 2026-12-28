//! Calls of components in views: their arguments, and what a call does to the root of what it shows.

use mosaic_base::Span;
use mosaic_ir::CompUse;

use super::html::{Hole, NodeRef, Part};
use super::plan::{UseIx, What};
use super::special::Around;
use crate::code::{Gen, Want};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var};

/// What a call gives to a component.
#[derive(Default)]
pub(super) struct UseValues {
    /// All properties and events.
    pub args: Vec<js::Expr>,
    /// The properties that can change.
    pub set: Vec<js::Expr>,
    /// The cells that those depend on.
    pub bits: u32,
    /// What computes them, whenever one of these has changed.
    pub before: Vec<Stmt>,
}

impl<'p> Gen<'p> {
    /// A component in a view.
    pub(super) fn comp_use(&mut self, usage: &'p CompUse, parent: Option<&NodeRef>) -> Part {
        self.frame().is_owner = true;
        let at = self.views.at.replace(usage.span);
        let plan = self.plan();
        let is_fixed = plan.is_fixed(usage.comp);
        let id = plan.use_at(usage);
        let around = self.theme_of_use(&usage.outer);
        let owner = self.frame().owner;
        let call = self.use_values(usage);
        let has_outer = plan.uses[id].outer.is_some();
        let mut args = call.args;
        let mut dress_bits = None;
        if !is_fixed {
            let (dress, bits) = self.dress(id, around);
            if let Some(dress) = dress {
                args.push(dress);
            }
            dress_bits = bits;
        }
        while matches!(args.last(), Some(js::Expr::Undefined)) {
            args.pop();
        }
        let maker = self.component_maker(usage.comp);
        args.insert(0, owner.into());
        let made = js::Expr::call(maker.into(), args, usage.span);
        let var = self.var("hole");
        let changes = !call.set.is_empty() && call.bits != 0;
        let is_loud = changes || self.frame().is_loud();
        let c = if is_loud {
            self.changing_var("c")
        } else {
            self.var("c")
        };
        let hole = Hole {
            parent: parent.cloned(),
            made: Some((c, is_fixed)),
            ..Hole::default()
        };
        self.frame().holes.push((var, hole.clone()));
        let put = self.call("put", vec![c.into(), var.into()], Span::default());
        let mut after = vec![Stmt::expr(put)];
        if is_fixed {
            after.extend(self.claim_root(id, Self::member(c, "_n")));
        }
        if self.view_facts().asks_focus.has(usage.comp) {
            // `focus.to` goes on in this one.
            let here = self.owner();
            let set = js::Expr::assign(Self::member(c, "_for"), here);
            after.push(Stmt::expr(set));
        }
        let make = if is_loud {
            self.make(Stmt::variable(c, None));
            Stmt::expr(js::Expr::assign(c.into(), made))
        } else {
            Stmt::constant(c, made)
        };
        if changes {
            let mut stmts = Vec::new();
            self.up_to(c, &mut stmts);
            stmts.extend(call.before);
            let update = js::Expr::call(Self::member(c, "_p"), call.set, usage.span);
            let test = self.is_new();
            after.insert(0, make);
            let (first, again) = (after, vec![Stmt::expr(update)]);
            stmts.push(Stmt::new(Js::If(test, first, again)));
            self.loud_piece(call.bits, stmts);
        } else {
            let mut stmts = call.before;
            stmts.push(make);
            stmts.append(&mut after);
            self.when_new(stmts);
        }
        if is_fixed {
            if has_outer {
                self.outer_of_fixed(id, c, around);
            }
            self.go_to(around);
            if self.frame().at_root {
                self.dress_root(What::Use(id), |_| Self::member(c, "_n"));
            }
        }
        if let Some((update, bits)) = dress_bits {
            let d = self.changed_cells();
            let call = js::Expr::Call(Box::new(js::tree::Call {
                callee: update.into(),
                args: vec![d],
                optional: true,
                at: Span::default(),
            }));
            self.piece(bits, vec![Stmt::expr(call)]);
        }
        self.go_to(around);
        self.views.at = at;
        Part::Hole(hole)
    }

    /// Lets whoever calls the component do something with a root that has just been made.
    pub(super) fn dress_root(&mut self, what: What, node: impl FnOnce(&mut Self) -> js::Expr) {
        let Some(dress) = self.body.cells.dress() else {
            return;
        };
        let comp = self.current_comp();
        let Some(i) = self.plan().root_index(comp, what) else {
            return;
        };
        let owner = self.frame().owner;
        let args = vec![owner.into(), node(self), js::Expr::int(i as i64)];
        self.frame()
            .last
            .push(Stmt::expr(js::Expr::Call(Box::new(js::tree::Call {
                callee: dress.into(),
                args,
                optional: true,
                at: Span::default(),
            }))));
    }

    /// `(b, n, i) => { … }`: what is done with each root that a component makes. The second is a function that brings it up to date.
    fn dress(&mut self, id: UseIx, outside: Around) -> (Option<js::Expr>, Option<(Var, u32)>) {
        let plan = self.plan();
        let of = &plan.uses[id];
        // A root of this component is one of the component around it too.
        let around = (self.body.cells.dress())
            .filter(|_| self.frame().at_root)
            .and_then(|dress| Some((dress, plan.root_index(of.comp, What::Use(id))?)));
        // The size of a component that shows one whose root can be another one later.
        let b = self.var("b");
        let n = self.var("n");
        let mut also = Vec::from_iter(self.claim_root(id, n.into()));
        if self.frame().at_root {
            also.extend(self.watch_root(b, n.into()));
        }
        if of.outer.is_none() {
            return match around {
                _ if !also.is_empty() => {
                    let i = self.var("i");
                    let mut body = also;
                    body.extend(around.map(|(dress, first)| dress_with(dress, b, n, i, first)));
                    (Some(js::Func::arrow(vec![b, n, i], body).into()), None)
                }
                None => (None, None),
                Some((dress, 0)) => (Some(dress.into()), None),
                Some((dress, first)) => {
                    let [b, n, i] = ["b", "n", "i"].map(|name| self.var(name));
                    let call = dress_with(dress, b, n, i, first);
                    (
                        Some(js::Func::arrow(vec![b, n, i], vec![call]).into()),
                        None,
                    )
                }
            };
        }
        let i = self.var("i");
        let update = self.changing_var("again");
        let next_bit = self.frame().next_bit;
        let block = self.frame().block;
        let mut all = 0;
        let mut choices = Vec::with_capacity(of.views.len());
        for at in 0..of.views.len() {
            let (mut frame, ()) = self.in_frame(block, b, next_bit, |g| {
                g.frame().is_root = false;
                g.outer(id, at, n.into(), outside);
            });
            let bits = frame.uses();
            all |= bits;
            let run = self.updater(b, &mut frame, Vec::new(), Vec::new(), Vec::new());
            let mut stmts = std::mem::take(&mut frame.first);
            stmts.append(&mut frame.make);
            // The function is this one's, and not that of the block.
            match run.map(|run| run.kind) {
                Some(Js::Expr(js::Expr::Call(mut call))) => {
                    if let js::Expr::Assign(_, sides) = &mut call.callee {
                        sides.0 = update.into();
                    }
                    stmts.push(Stmt::expr(js::Expr::Call(call)));
                }
                _ => stmts.push(Stmt::expr(js::Expr::assign(
                    update.into(),
                    js::Expr::Undefined,
                ))),
            }
            stmts.append(&mut frame.last);
            choices.push(stmts);
        }
        let mut body = Vec::new();
        let mut rest = Vec::new();
        for (at, stmts) in choices.into_iter().enumerate().rev() {
            if rest.is_empty() && at > 0 || at > 0 {
                let test = js::Expr::binary(Binary::Eq, i.into(), js::Expr::int(at as i64));
                rest = vec![Stmt::new(Js::If(test, stmts, rest))];
            } else if rest.is_empty() {
                rest = stmts;
            } else {
                let test = js::Expr::binary(Binary::Eq, i.into(), js::Expr::int(0));
                rest = vec![Stmt::new(Js::If(test, stmts, rest))];
            }
        }
        body.append(&mut rest);
        body.append(&mut also);
        if let Some((dress, first)) = around {
            body.push(dress_with(dress, b, n, i, first));
        }
        self.make(Stmt::variable(update, None));
        let func = js::Func::arrow(vec![b, n, i], body);
        (Some(func.into()), (all != 0).then_some((update, all)))
    }

    /// The values of the properties and events of a call.
    pub(super) fn use_values(&mut self, usage: &'p CompUse) -> UseValues {
        let program = self.program;
        let facts = self.view_facts();
        let of = &program.comps[usage.comp];
        let mut out = UseValues::default();
        // The cells that any of the moving properties depend on.
        for (cell, code) in &usage.props {
            if facts.moving.contains(&(usage.comp, *cell)) {
                out.bits |= self.bits_of(code);
            }
        }
        for prop in &of.props {
            let is_moving = facts.moving.contains(&(usage.comp, prop.cell));
            let given = usage.props.iter().find(|(cell, _)| *cell == prop.cell);
            let comp = self.body.cells.comp();
            let Some((_, code)) = given else {
                let value = match &prop.default {
                    Some(default) if !super::super::members::reads_cells(default) => {
                        self.apart(|g| g.code(None, default, Want::Keep))
                    }
                    _ => (Vec::new(), js::Expr::Null),
                };
                self.add_fixed(
                    &mut out,
                    of.cells[prop.cell].name.as_str(),
                    value,
                    is_moving,
                );
                continue;
            };
            let bits = self.bits_of(code);
            if bits == 0 || !is_moving || out.bits == 0 {
                let value = self.apart(|g| g.code(comp, code, Want::Keep));
                self.add_fixed(
                    &mut out,
                    of.cells[prop.cell].name.as_str(),
                    value,
                    is_moving,
                );
                continue;
            }
            let (stmts, value) = self.apart(|g| g.code(comp, code, Want::Keep));
            let is_simple = stmts.is_empty() && matches!(value, js::Expr::Var(_));
            let value = if is_simple {
                value
            } else if bits == out.bits {
                // It is computed exactly when it is needed.
                out.before.extend(stmts);
                let var = self.var("v");
                out.before.push(Stmt::constant(var, value));
                var.into()
            } else {
                let var = self.changing_var("v");
                self.make(Stmt::variable(var, None));
                let test = self.has_changed(bits);
                let mut then = stmts;
                then.push(Stmt::expr(js::Expr::assign(var.into(), value)));
                out.before.push(Stmt::new(Js::If(test, then, Vec::new())));
                var.into()
            };
            out.set.push(value.clone());
            out.args.push(value);
        }
        for i in 0..of.events.len() as u32 {
            let event = mosaic_ir::HandlerEvent::Comp(i);
            let mut handlers = usage
                .handlers
                .iter()
                .filter(|handler| handler.event == event);
            let value = match handlers.next() {
                Some(handler) => self.event_function(handler),
                None => js::Expr::Undefined,
            };
            out.args.push(value);
        }
        if out.set.is_empty() {
            out.bits = 0;
        }
        out
    }

    /// Adds a value that never changes, with the statements that it needs. Other calls of the component may have others, so if it is `moving`, the
    /// updates of this one have it too.
    fn add_fixed(
        &mut self,
        out: &mut UseValues,
        name: &str,
        (mut stmts, value): (Vec<Stmt>, js::Expr),
        is_moving: bool,
    ) {
        let owner = self.frame().owner;
        // It can ask its owner for the theme, and the call that comes later is in a block of its own.
        let is_late = self.frame().late_owners.contains(&owner);
        let is_named = is_moving && !self.can_repeat(&value) || is_late && !stmts.is_empty();
        let value = if is_named && is_late {
            let var = self.changing_var(name);
            self.make(Stmt::variable(var, None));
            stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
            self.piece(0, stmts);
            var.into()
        } else {
            self.frame().make.extend(stmts);
            if is_named {
                let var = self.var(name);
                self.make(Stmt::constant(var, value));
                var.into()
            } else {
                value
            }
        };
        if is_moving {
            out.set.push(value.clone());
        }
        out.args.push(value);
    }
}

/// `dress?.(b, n, i + first)`
fn dress_with(dress: Var, b: Var, n: Var, i: Var, first: usize) -> Stmt {
    let i = match first {
        0 => i.into(),
        first => js::Expr::binary(Binary::Add, i.into(), js::Expr::int(first as i64)),
    };
    Stmt::expr(js::Expr::Call(Box::new(js::tree::Call {
        callee: dress.into(),
        args: vec![b.into(), n.into(), i],
        optional: true,
        at: Span::default(),
    })))
}
