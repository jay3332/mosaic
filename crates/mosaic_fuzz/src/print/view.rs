//! Components and views.

use super::*;
use crate::ui::*;

impl<'p> Printer<'p> {
    pub(super) fn part(&mut self, part: &'p Part) {
        match &part.kind {
            PartKind::Context(ty, value) => {
                self.put("context ");
                self.name(part.name);
                self.put(": ");
                self.ty(ty);
                self.put(" = ");
                self.expr(value, 0);
                return;
            }
            PartKind::Component => self.put("component "),
            PartKind::Service(_) => self.put("service "),
        }
        self.name(part.name);
        if let PartKind::Service(Some(of)) = part.kind {
            self.put(" for ");
            self.name(self.program.parts[of].name);
        }
        self.put(" {");
        self.depth += 1;
        for prop in &part.props {
            self.line();
            self.put("property ");
            self.name(prop.name.expect("properties have names"));
            self.put(": ");
            self.ty(&prop.ty);
            self.default(&prop.default);
        }
        for event in &part.events {
            self.line();
            self.put("event ");
            self.name(event.name);
            self.put(if event.is_optional { "?(" } else { "(" });
            self.list(&event.params, |p, (name, ty)| {
                p.name(*name);
                p.put(": ");
                p.ty(ty);
            });
            self.put(")");
        }
        if !part.consumes.is_empty() {
            self.line();
            self.put("consume ");
            self.list(&part.consumes, |p, used| match used {
                Used::Clock => p.put("clock"),
                Used::Part(part) => p.name(p.program.parts[*part].name),
            });
        }
        for member in &part.members {
            self.line();
            self.part_member(member);
        }
        for view in &part.root {
            self.line();
            self.view(view);
        }
        self.depth -= 1;
        self.line();
        self.put("}");
    }

    fn cell(&mut self, word: &str, name: Id, ty: &Option<Type>, value: &'p Expr) {
        self.put(word);
        self.name(name);
        if let Some(ty) = ty {
            self.put(": ");
            self.ty(ty);
        }
        self.put(" = ");
        self.expr(value, 0);
    }

    fn part_member(&mut self, member: &'p Member) {
        match member {
            Member::State(name, ty, value) => self.cell("state ", *name, ty, value),
            Member::Computed(name, ty, value) => self.cell("computed ", *name, ty, value),
            Member::Load(name, ty, value) => self.cell("async computed ", *name, ty, value),
            Member::Watch(on, body) => {
                self.put("watch ");
                self.expr(on, 0);
                self.put(" ");
                self.block(body);
            }
            Member::Mount(body) => {
                self.put("mount ");
                self.block(body);
            }
            Member::Func(func) => self.func(&self.program.funcs[*func]),
            Member::Raw(text) => self.raw(text),
        }
    }

    fn views(&mut self, views: &'p [View]) {
        self.braces(";", views, Self::view);
    }

    pub(super) fn view(&mut self, view: &'p View) {
        match view {
            View::Text(e) => {
                // A string that begins a line is a view. Anything else needs no more either, but
                // reads better.
                if matches!(e.kind, Kind::If(_) | Kind::Match(_)) {
                    self.put("Text(");
                    self.expr(e, 0);
                    self.put(")");
                } else {
                    self.expr(e, 0);
                }
            }
            View::Let(pat, value) => {
                self.put("let ");
                self.pat(pat);
                self.put(" = ");
                self.expr(value, 0);
            }
            View::If(conds, then, other) => {
                self.put("if ");
                self.conds(conds);
                self.put(" ");
                self.views(then);
                if let Some(other) = other {
                    self.put(" else ");
                    match &other[..] {
                        [next @ View::If(..)] => self.view(next),
                        _ => self.views(other),
                    }
                }
            }
            View::Match(on, arms) => {
                self.put("match ");
                self.expr(on, 0);
                self.put(" ");
                self.braces(",", arms, |p, (pat, guard, body)| {
                    p.put("case ");
                    p.arm_pat(pat, &on.ty);
                    if let Some(guard) = guard {
                        p.put(" if ");
                        p.expr(guard, 1);
                    }
                    p.put(" => ");
                    match &body[..] {
                        [one @ (View::Text(_) | View::Node(_) | View::Use(_))] => p.view(one),
                        _ => p.views(body),
                    }
                });
            }
            View::For(Pat::Any, over, Some(key), body) if matches!(&over.kind, Kind::List(items) if items.len() == 1) =>
            {
                self.put("key ");
                self.expr(key, 0);
                self.put(" ");
                self.views(body);
            }
            View::For(pat, over, key, body) => {
                self.put("for ");
                self.pat(pat);
                self.put(" in ");
                self.expr(over, 0);
                if let Some(key) = key {
                    self.put(" key ");
                    self.expr(key, 0);
                }
                self.put(" ");
                self.views(body);
            }
            View::Provide(part, value, body) => {
                self.put("provide ");
                self.name(self.program.parts[*part].name);
                self.put(" = ");
                match value {
                    Provided::Value(value) => self.expr(value, 0),
                    Provided::Service(part, props) => {
                        let part = &self.program.parts[*part];
                        self.name(part.name);
                        self.put("(");
                        self.list(props, |p, prop| p.prop(prop, &part.props));
                        self.put(")");
                    }
                }
                self.put(" ");
                self.views(body);
            }
            View::Slot(name) => self.member(*name),
            View::Raw(text) => self.raw(text),
            View::Node(node) => {
                self.put(node.name);
                if !node.args.is_empty() || !node.handlers.is_empty() || node.children.is_none() {
                    self.put("(");
                    let all: Vec<_> = node
                        .args
                        .iter()
                        .map(Ok)
                        .chain(node.handlers.iter().map(Err))
                        .collect();
                    self.list(all, |p, one| match one {
                        Ok((name, value)) => {
                            if let Some(name) = name {
                                p.put(name);
                                p.put(": ");
                            }
                            p.node_arg(value);
                        }
                        Err(handler) => p.handler(handler, None),
                    });
                    self.put(")");
                }
                if let Some(children) = &node.children {
                    self.put(" ");
                    self.views(children);
                }
            }
            View::Use(call) => {
                let part = &self.program.parts[call.part];
                self.name(part.name);
                enum One<'p> {
                    Prop(&'p Prop),
                    Extra(&'p (&'static str, NodeArg)),
                    Handler(&'p Handler),
                }
                let all: Vec<_> = (call.props.iter().map(One::Prop))
                    .chain(call.extra.iter().map(One::Extra))
                    .chain(call.handlers.iter().map(One::Handler))
                    .collect();
                self.put("(");
                self.list(all, |p, one| match one {
                    One::Prop(prop) => p.prop(prop, &part.props),
                    One::Extra((name, value)) => {
                        p.put(name);
                        p.put(": ");
                        p.node_arg(value);
                    }
                    One::Handler(handler) => p.handler(handler, Some(part)),
                });
                self.put(")");
                if let Some(children) = &call.children {
                    self.put(" ");
                    self.views(children);
                }
            }
        }
    }

    fn node_arg(&mut self, value: &'p NodeArg) {
        match value {
            NodeArg::Value(value) => self.expr(value, 0),
            NodeArg::Bind(place) => {
                self.put("bind ");
                self.place(place);
            }
            NodeArg::Raw(text) => self.put(text),
        }
    }

    fn prop(&mut self, prop: &'p Prop, all: &[Field]) {
        if prop.named {
            self.name(all[prop.prop].name.expect("properties have names"));
            self.put(": ");
        }
        match &prop.value {
            PropValue::Value(value) => self.expr(value, 0),
            PropValue::Bind(place) => {
                self.put("bind ");
                self.place(place);
            }
        }
    }

    fn handler(&mut self, handler: &'p Handler, part: Option<&Part>) {
        self.put("on ");
        match (handler.event, part) {
            (EventName::Library(name), _) => self.put(name),
            (EventName::Own(event), Some(part)) => self.name(part.events[event].name),
            (EventName::Own(_), None) => {
                panic!("a view of the library has no events of the program")
            }
        }
        if !handler.params.is_empty() {
            self.put("(");
            self.list(&handler.params, |p, id| match id {
                Some(id) => p.name(*id),
                None => p.put("_"),
            });
            self.put(")");
        }
        if let Some(of) = &handler.key {
            self.put(" if ");
            if let (Some(named), Some(Some(key))) = (of.named, handler.params.first()) {
                self.name(*key);
                self.put(".is(.");
                self.put(named);
                self.put(")");
                self.put(if of.conds.is_empty() { "" } else { ", " });
            }
            self.conds(&of.conds);
        }
        match &handler.body[..] {
            [
                one @ (Stmt::Print(_)
                | Stmt::Assign(..)
                | Stmt::Expr(_)
                | Stmt::Mutate { into: None, .. }),
            ] => {
                self.put(" => ");
                self.stmt(one);
            }
            _ => {
                self.put(" ");
                self.block(&handler.body);
            }
        }
    }
}
