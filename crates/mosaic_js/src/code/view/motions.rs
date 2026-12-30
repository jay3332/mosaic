//! What moves: `enter`, `exit`, `animate` for a new place among siblings, and `shared`. Everything else that `animate` moves is in the style sheet.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::style::{Layer, Source, Style, StyleValue};

use super::attrs::{Asked, Given, Host, given};
use super::element::has;
use super::events::Listener;
use super::plan::{NodeIx, UseIx};
use super::space::is_boxless;
use crate::code::Gen;
use crate::css::{Played, ViewCss, can_spring, is_animation, may_go_with_parent};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, read, scope};
use crate::runtime::Part as Of;

impl<'p> Gen<'p> {
    /// `enter`, `exit`, `animate` and `shared` of a node, or what a call adds to one that is the root of its component.
    pub(super) fn motions(
        &mut self,
        css: &ViewCss,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        node: NodeIx,
        call: Option<UseIx>,
    ) {
        // Things in space are moved by the module that paints them.
        if is_boxless(host.kind) {
            return;
        }
        let mut moves = false;
        for (prop, played, name) in [
            (PropId::Enter, &css.enter, "_enter"),
            (PropId::Exit, &css.exit, "_exit"),
            (PropId::Animate, &css.animate, "_motion"),
        ] {
            let has_conditions = given(style, prop).iter().any(|(cond, _)| cond.is_some());
            if played.is_none() && !has_conditions {
                continue;
            }
            // Its place in the picture is that of a thing.
            if name == "_motion" && host.kind == NodeKind::Pin {
                continue;
            }
            match name {
                "_enter" => self.uses(Of::ENTER),
                "_exit" => {
                    self.uses(Of::EXIT);
                    if self.plan().nodes[node].node.kind != NodeKind::Layer {
                        self.uses(Of::STAGE);
                    }
                }
                _ if self.is_beside_changes(node, call) => self.uses(Of::PLACES),
                // The style sheet does all the rest, but only the script can go on with the speed of a spring.
                _ if !self.may_spring(layer, played.as_ref()) && !self.plan().is_shared(node) => {
                    continue;
                }
                _ => {}
            }
            moves |= name == "_motion";
            if has_conditions {
                self.moved_when(prop, name, style, layer, host);
                continue;
            }
            let Some(played) = played else { continue };
            let n = self.node_var(&host.outer);
            let to = Self::member(n.clone(), name);
            match played {
                Played::Script { text, with_parent } => {
                    if name == "_motion" && self.may_spring(layer, Some(played)) {
                        self.hears(Listener::Springs);
                    }
                    let value = self.played(text, name);
                    self.once(vec![Stmt::expr(js::Expr::assign(to, value))]);
                    if *with_parent && name == "_exit" {
                        self.goes_with_parent(n);
                    }
                }
                Played::Slot(slot) => {
                    if let (Source::Code { expr, .. }, "_exit") =
                        (self.slot(layer, *slot).0.source, name)
                        && may_go_with_parent(expr)
                    {
                        self.goes_with_parent(n.clone());
                    }
                    let usual = (name != "_motion").then(|| self.usual_motion(name));
                    let (stmts, value, bits) = self.slot_with(layer, *slot);
                    let (more, value) = self.apart(|g| g.stable("v", value));
                    let is_none = js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Undefined);
                    let made = match usual {
                        Some(usual) => {
                            self.call("transitionOf", vec![value, usual], Span::default())
                        }
                        None => {
                            if self.may_spring(layer, Some(played)) {
                                self.hears(Listener::Springs);
                            }
                            self.call("motionsOf", vec![value], Span::default())
                        }
                    };
                    let value = js::Expr::cond(is_none, js::Expr::Undefined, made);
                    let mut stmts = stmts;
                    stmts.extend(more);
                    stmts.push(Stmt::expr(js::Expr::assign(to, value)));
                    if name == "_exit" && bits != 0 {
                        // The runtime does it once more when the view leaves, because no piece runs any more then.
                        let goes = Self::member(n, "_goes");
                        let work = js::Func::arrow(Vec::new(), stmts);
                        self.once(vec![Stmt::expr(js::Expr::assign(
                            goes.clone(),
                            work.into(),
                        ))]);
                        let call = js::Expr::call(goes, Vec::new(), Span::default());
                        stmts = vec![Stmt::expr(call)];
                    }
                    self.piece(bits, stmts);
                }
            }
        }
        if has(style, PropId::Shared) {
            self.share_place(style, layer, host, moves);
        }
    }

    /// Whether something can come, go or change its place beside a node, or beside what a call shows. Then `animate` moves it from where it was.
    fn is_beside_changes(&mut self, node: NodeIx, call: Option<UseIx>) -> bool {
        let (plan, beside) = (self.plan(), self.beside());
        let at = match call {
            Some(call) => beside.usage(&plan, call, node),
            None => beside.node(node),
        };
        at.is_some()
    }

    /// One of these with conditions around it, as in `when far { set exit = … }`. The program finds out which one holds: for `enter` as the view is
    /// made, for `animate` whenever something changes, and for `exit` as it leaves. For the first two, `hovered` and its like never hold.
    fn moved_when(
        &mut self,
        prop: PropId,
        name: &str,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
    ) {
        let n = self.node_var(&host.outer);
        let mut given = given(style, prop);
        let is_always = given.iter().any(|(cond, _)| cond.is_none());
        if name == "_exit" {
            let may = given.iter().any(|(_, value)| match value {
                Some(StyleValue::Const(value)) => may_go_with_parent(value.expr()),
                Some(StyleValue::Slot(index)) => match self.slot(layer, *index).0.source {
                    Source::Code { expr, .. } => may_go_with_parent(expr),
                    Source::SelfWidth(_) => false,
                },
                _ => false,
            });
            if may {
                self.goes_with_parent(n.clone());
            }
            let work = self.transition_when(given, layer, name, Asked::Leaving(&n));
            let (stmts, value, bits) = work;
            let mut body = stmts;
            body.push(Stmt::new(Js::Return(Some(value))));
            let work = js::Func::arrow(Vec::new(), body);
            let set = self.call("goesBy", vec![n.clone(), work.into()], Span::default());
            self.once(vec![Stmt::expr(set)]);
            let goes = js::Expr::call(Self::member(n, "_goes"), Vec::new(), Span::default());
            self.piece(bits, vec![Stmt::expr(goes)]);
            return;
        }
        if name == "_enter" {
            // The style sheet plays these, with the same conditions.
            for (_, value) in &mut given {
                if matches!(value, Some(StyleValue::Const(value)) if is_animation(value.expr())) {
                    *value = None;
                }
            }
        }
        let to = Self::member(n, name);
        // What the component itself says, if a call has only conditions.
        let own = if host.is_made && !is_always {
            let own = self.var("own");
            self.make(Stmt::constant(own, to.clone()));
            own.into()
        } else {
            js::Expr::Undefined
        };
        let (mut stmts, value, bits) = self.transition_when(given, layer, name, Asked::Now);
        let value = if is_always {
            value
        } else {
            let (more, value) = self.apart(|g| g.stable("t", value));
            stmts.extend(more);
            let is_missing = js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Null);
            js::Expr::cond(is_missing, own, value)
        };
        stmts.push(Stmt::expr(js::Expr::assign(to, value)));
        self.piece(bits, stmts);
    }

    /// What the runtime plays, `undefined` for `none`, or `null` if no condition holds.
    fn transition_when(
        &mut self,
        given: Given<'_>,
        layer: &Layer<'p>,
        name: &str,
        asked: Asked<'_>,
    ) -> (Vec<Stmt>, js::Expr, u32) {
        let is_always = given.iter().any(|(cond, _)| cond.is_none());
        let found = self.found_when(given, layer, js::Expr::Null, asked);
        let (mut stmts, value, bits) = found.parts();
        let (more, value) = self.apart(|g| g.stable("v", value));
        stmts.extend(more);
        let made = if name == "_motion" {
            self.hears(Listener::Springs);
            self.call("motionsOf", vec![value.clone()], Span::default())
        } else {
            let usual = self.usual_motion(name);
            self.call("transitionOf", vec![value.clone(), usual], Span::default())
        };
        let is = |what| js::Expr::binary(Binary::Eq, value.clone(), what);
        let made = js::Expr::cond(is(js::Expr::Undefined), js::Expr::Undefined, made);
        let made = if is_always {
            made
        } else {
            js::Expr::cond(is(js::Expr::Null), js::Expr::Null, made)
        };
        (stmts, made, bits)
    }

    /// The `exit` of a node can run together with what is around it.
    fn goes_with_parent(&mut self, n: js::Expr) {
        self.uses(Of::DEEP);
        let args = vec![js::Expr::str("data-leave"), js::Expr::str("")];
        let set = js::Expr::method(n, "setAttribute", args);
        self.once(vec![Stmt::expr(set)]);
    }

    /// `shared: name`
    fn share_place(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, moves: bool) {
        let Some(found) = self.found(style, layer, PropId::Shared) else {
            return;
        };
        self.uses(Of::SHARED);
        let n = self.node_var(&host.outer);
        let motion = if moves {
            Self::member(n.clone(), "_motion")
        } else {
            self.usual_motion("_enter")
        };
        self.frame().is_owner = true;
        let owner = self.frame().owner;
        let (mut stmts, name, bits) = found.parts();
        let share = self.call("shareView", vec![n, name, motion], Span::default());
        if bits == 0 {
            let undo = self.call("undo", vec![owner.into(), share], Span::default());
            stmts.push(Stmt::expr(undo));
            self.once_owned(stmts);
            return;
        }
        let end = self.changing_var("end");
        self.make(Stmt::variable(end, None));
        let stop = js::Expr::Call(Box::new(js::tree::Call {
            callee: end.into(),
            args: Vec::new(),
            optional: true,
            at: Span::default(),
        }));
        stmts.insert(0, Stmt::expr(stop));
        stmts.push(Stmt::expr(js::Expr::assign(end.into(), share)));
        self.piece(bits, stmts);
        let call = js::Expr::call(end.into(), Vec::new(), Span::default());
        let f = js::Func::arrow(Vec::new(), vec![Stmt::expr(call)]);
        let undo = self.call("undo", vec![owner.into(), f.into()], Span::default());
        self.once_owned(vec![Stmt::expr(undo)]);
    }

    /// The motion of the theme for transitions that don't say their own.
    pub(super) fn usual_motion(&mut self, name: &str) -> js::Expr {
        let token = match name {
            "_exit" => "motion.exit",
            "_carry" => "motion.settle",
            _ => "motion.enter",
        };
        let program = self.program;
        let value = crate::css::named_token(program, token)
            .and_then(|token| program.themes.raw.first()?.values.get(token));
        let text = match value {
            Some(value) => crate::css::motion_script(value),
            None => "{_ease:'linear',_ms:0,_wait:0,_spring:void 0}".to_owned(),
        };
        self.played(&text, "motion")
    }

    /// Something for the runtime, given as text, which equal ones share.
    fn played(&mut self, text: &str, name: &str) -> js::Expr {
        if let Some(var) = self.views.scripts.get(text) {
            return (*var).into();
        }
        // Whatever comes or goes begins without a speed.
        if !matches!(name, "_enter" | "_exit") && text.contains("_spring:[") {
            self.uses(Of::SPRING);
        }
        if name != "_motion" {
            if text.contains("_collapse:true") {
                self.uses(Of::COLLAPSE);
            }
            if text.contains("_parts:[") {
                self.uses(Of::MOTIONS);
            }
        }
        let var = self.var(name.trim_start_matches('_'));
        self.views.scripts.insert(text.to_owned(), var);
        let mut e = read::own_expression(text, &mut self.script.vars)
            .unwrap_or_else(|(_, what)| panic!("{text}: {what}"));
        scope::resolve(&mut e, &std::collections::HashMap::new(), &self.script.vars);
        self.constant_item(var, e);
        var.into()
    }

    /// Whether a motion can be a spring. One with conditions can be anything.
    fn may_spring(&self, layer: &Layer<'p>, played: Option<&Played>) -> bool {
        match played {
            Some(Played::Script { text, .. }) => text.contains("_spring:["),
            Some(Played::Slot(slot)) => match self.slot(layer, *slot).0.source {
                Source::Code { expr, .. } => can_spring(expr),
                Source::SelfWidth(_) => true,
            },
            None => true,
        }
    }
}
