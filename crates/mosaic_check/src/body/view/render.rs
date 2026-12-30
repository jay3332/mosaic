//! `render C(…) with { … } at (w, h)`: a live instance for a test.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, Edit, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::{
    BlockId, CellId, CompId, CompUse, Conversion, Event, Expr, ExprKind, FuncBody, FuncId, Handler,
    HandlerEvent, Local, LocalId, Render, Stmt, StmtKind, Ty, TyId, TypeTable, View, ViewKind,
};
use mosaic_syntax::ast::{self, ArgKind, ArgMode};

use super::super::infer::{Callee, Defaults, Given, closure_in};
use super::super::members::Target;
use super::super::{Body, Direct};
use super::space::Holds;
use crate::apps::plain_use;
use crate::comps::{ViewSig, ViewTarget};
use crate::decl::{Def, FuncInfo, OtherId, Owner, TypeDef};

/// What is rendered: a component with its values, and what its events are.
struct Shows {
    comp: CompId,
    props: Vec<(CellId, Expr)>,
    /// The type `C.Event`.
    events: TyId,
}

impl<'a> Body<'_, 'a> {
    /// Renders a component. `with` and `at` are evaluated after its arguments.
    pub(in crate::body) fn render(&mut self, render: &'a ast::Render, span: Span) -> Expr {
        let word = Span::new(span.file, span.start, span.start + "render".len() as u32);
        if self.test.is_none() || self.is_last_moment {
            self.outside_test("render", word);
        } else {
            self.effect(crate::effects::EffectKind::Action, word);
        }
        if self.reads_component(render, word) {
            return self.error(span);
        }
        let shows = self.apart(|b| b.rendered(&render.view));
        let given = self.apart(|b| {
            b.is_with_unclear = false;
            let given = b.given_to_render(&render.with);
            if b.is_with_unclear {
                b.c.unclear_with.insert(span);
            }
            given
        });
        let size = render.at.as_ref().map(|at| self.apart(|b| b.size(at)));
        let Some(shows) = shows else {
            return self.error(span);
        };
        let (mut before, size) = match size {
            Some((before, size)) => (before, Some(size)),
            None => (None, None),
        };
        let ty = self.c.ty(Ty::Rendered(shows.comp));
        let made = Render {
            comp: shows.comp,
            props: shows.props,
            services: given.services,
            contexts: given.contexts,
            size,
        };
        let made = Expr::new(ExprKind::Render(Box::new(made)), ty, span);
        let Some(view) = self.c.test_view(shows.events) else {
            return self.error(span);
        };
        let kind = ExprKind::Convert(Conversion::Retag, Box::new(made));
        let view = Expr::new(kind, view, span);
        match before.take() {
            Some(stmt) => {
                let ty = view.ty;
                Expr::new(ExprKind::Block(vec![stmt], Some(Box::new(view))), ty, span)
            }
            None => view,
        }
    }

    /// `render C().text`, where `text` is meant for what `render C()` gives.
    fn reads_component(&mut self, render: &'a ast::Render, word: Span) -> bool {
        let mut left = &render.view;
        let mut part = None;
        let call = loop {
            match &left.kind {
                ast::ExprKind::Member { object, name, .. } => (left, part) = (object, Some(*name)),
                ast::ExprKind::Index(object, _) => left = object,
                ast::ExprKind::Call(call) => match &call.callee.kind {
                    ast::ExprKind::Member { object, name, .. }
                        if !matches!(object.kind, ast::ExprKind::Name(_)) =>
                    {
                        (left, part) = (object, Some(*name));
                    }
                    _ => break call,
                },
                _ => return false,
            }
        };
        let Some(part) = part else {
            return false;
        };
        let mark = self.mark();
        let target = self.target_of(&call.callee);
        let is_view = matches!(target, Some(Target::Other(id)) if self.c.others[id].is_view());
        if !is_view {
            self.undo(mark, call.callee.span, &[]);
            return false;
        }
        let shown = self.shorten(call.callee.span);
        let mut diagnostic = Diagnostic::error(
            "view.type",
            part.span,
            format!(
                "`{part}` is read from `{shown}(…)` here, and not from what `render` gives",
                part = part.name
            ),
        );
        if render.with.is_empty() && render.at.is_none() {
            let edits = vec![
                Edit {
                    span: word.at_start(),
                    text: "(".into(),
                },
                Edit {
                    span: left.span.at_end(),
                    text: ")".into(),
                },
            ];
            let title = "render it first, in parentheses";
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, title, edits);
        }
        self.report(diagnostic);
        true
    }

    /// The width and height after `at`, with what must run before.
    fn size(&mut self, at: &'a ast::Expr) -> (Option<Stmt>, (Expr, Expr)) {
        if let ast::ExprKind::Tuple(sides) = &at.kind
            && let [width, height] = &sides[..]
        {
            let width = self.check(width, TypeTable::PX);
            return (None, (width, self.check(height, TypeTable::PX)));
        }
        let ty = self.c.ty(Ty::Tuple(vec![TypeTable::PX; 2]));
        let value = self.check(at, ty);
        let local = self.temporary(ty, at.span);
        let part = |i| {
            let of = Expr::new(ExprKind::Local(local), ty, at.span);
            Expr::new(ExprKind::Field(Box::new(of), i), TypeTable::PX, at.span)
        };
        let stmt = Stmt {
            kind: StmtKind::Let(local, value),
            span: at.span,
        };
        (Some(stmt), (part(0), part(1)))
    }

    fn rendered(&mut self, view: &'a ast::Expr) -> Option<Shows> {
        let mut inner = view;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let ast::ExprKind::Call(call) = &inner.kind else {
            let found = match &inner.kind {
                ast::ExprKind::Name(_) | ast::ExprKind::Member { .. } => {
                    let marks = self.c.diagnostics.len();
                    let target = self.target_of(inner);
                    match target {
                        Some(Target::Other(id)) if self.c.others[id].is_view() => Some(id),
                        Some(Target::Error) if self.c.diagnostics.len() > marks => return None,
                        _ => None,
                    }
                }
                ast::ExprKind::Error => return None,
                _ => None,
            };
            let mut diagnostic = Diagnostic::error(
                "view.type",
                inner.span,
                "`render` shows a component, as in `render Counter()`",
            );
            if let Some(found) = found {
                diagnostic = match self.needs_no_arguments(found) {
                    true => {
                        let end = inner.span.at_end();
                        diagnostic.fix(FixStatus::Certain, "call it", end, "()")
                    }
                    false => {
                        let text = self.c.text(inner.span);
                        diagnostic.note(format!("`{text}(…)` with what it needs makes one"))
                    }
                };
            }
            self.report(diagnostic);
            return None;
        };
        self.view_called = Some(call.callee.span);
        let (target, given) = self.call_head(call, inner.span, None);
        let id = match target {
            Target::Other(id) if self.c.others[id].is_view() => id,
            Target::Error => {
                self.quietly(given);
                return None;
            }
            Target::Func { func, .. } if ViewKind::of(self.c.sig(func).ret).is_some() => {
                let shows = self.view_value(inner.span, Holds::default(), |b, out| {
                    b.view(inner, out);
                });
                return self.shown_by_test(shows, TypeTable::NEVER);
            }
            Target::Other(id) if let ast::ItemKind::App(app) = &self.c.others[id].item.kind => {
                self.quietly(given);
                let what = format!(
                    "`render` shows a component, and `{}` is an app",
                    self.shorten(given.name)
                );
                let shown = app.windows.first().map(|window| {
                    let body = self.c.text(window.body.span);
                    body.trim_matches(['{', '}']).trim().to_owned()
                });
                let shown = shown.filter(|view| view.ends_with(')') && !view.contains(['\n', '{']));
                let note = match shown {
                    Some(view) => format!("`render {view}` shows what is in its window"),
                    None => {
                        "make a component of what is in its `window`, and render that".to_owned()
                    }
                };
                self.report(Diagnostic::error("view.type", given.name, what).note(note));
                return None;
            }
            _ => {
                self.quietly(given);
                self.report(Diagnostic::error(
                    "view.type",
                    given.name,
                    format!(
                        "`render` shows a component, and `{}` is none",
                        self.shorten(given.name)
                    ),
                ));
                return None;
            }
        };
        let sig = self.c.view_sig(id)?;
        self.c.index.types.push((inner.span, sig.shows().ty()));
        self.stands_here(sig.shows(), Some(given.name), inner.span);
        if let ViewTarget::Comp(comp) = sig.target
            && is_plain(&sig, given)
            && !self.c.has_parts(&sig)
            && self.c.covers().is_none()
        {
            return self.plain_render(id, comp, given);
        }
        self.wrapped_render(id, &sig, given, inner.span)
    }

    /// The meaning of a name that isn't called.
    fn target_of(&mut self, e: &'a ast::Expr) -> Option<Target<'a>> {
        match &e.kind {
            ast::ExprKind::Name(name) => Some(self.named(ast::Ident {
                name: *name,
                span: e.span,
            })),
            ast::ExprKind::Member { object, name, .. } => Some(self.member(e, object, *name)),
            _ => None,
        }
    }

    /// A component that gets nothing but values for its own properties.
    fn plain_render(&mut self, id: OtherId, comp: CompId, given: Given<'a>) -> Option<Shows> {
        let sig = self.c.view_sig(id)?;
        let call = self.sorted(id, sig.clone(), given);
        let callee = Callee {
            sig: sig.sig.clone(),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        let own = call.own.iter();
        let args = own.map(|v| self.argument(v.value, v.prop)).collect();
        let found = self.infer(&callee, args, given, None, call.is_wrong);
        for (param, span) in &found.lambdas {
            if let Some(Some(value)) = found.values.get(*param)
                && let Some(func) = closure_in(value)
            {
                self.lambda_runs(func, Direct::No, &[TypeTable::VIEW], *span, given.name);
            }
        }
        self.must_have(&call, false);
        self.c.uses_comp(comp);
        let mut values = found.values;
        let props = found.order.iter().filter_map(|prop| {
            let value = values[*prop].take()?;
            Some((sig.cells[*prop], value))
        });
        let props = props.collect();
        let events = self.event_type(id, found.type_args);
        Some(Shows {
            comp,
            props,
            events,
        })
    }

    /// Anything else that views can call is shown by a component that is made for it, and sends on its events.
    fn wrapped_render(
        &mut self,
        id: OtherId,
        sig: &ViewSig,
        given: Given<'a>,
        span: Span,
    ) -> Option<Shows> {
        let reported = self.c.diagnostics.len();
        let holds = Holds::of(sig.shows());
        // Also a component that is tested alone can open the windows of the app.
        let covers = self.c.covers();
        let made = self.view_value(span, holds, |b, out| {
            b.use_component(id, given, out);
            out.extend(covers.map(|c| View::Comp(Box::new(plain_use(c, Vec::new(), span)))));
        });
        // The test sees what the component sends.
        let mut new = self.c.diagnostics.split_off(reported);
        new.retain(|d| !(d.code == "event.unhandled" && d.span == given.name));
        self.c.diagnostics.append(&mut new);
        let ExprKind::MakeView(usage) = &made.kind else {
            return None;
        };
        let comp = usage.comp;
        let events = if self.c.is_event_type(id, Symbol::new("Event")) {
            let type_args = self.send_on(comp, sig, given.span);
            self.event_type(id, type_args)
        } else {
            TypeTable::NEVER
        };
        self.shown_by_test(made, events)
    }

    fn shown_by_test(&mut self, view: Expr, events: TyId) -> Option<Shows> {
        let ExprKind::MakeView(usage) = view.kind else {
            return None;
        };
        let props = usage.props.into_iter();
        Some(Shows {
            comp: usage.comp,
            // They only read variables.
            props: props.map(|(cell, code)| (cell, code.expr)).collect(),
            events,
        })
    }

    /// Lets a component that was made for a call send all events of what it shows. Gives the type arguments of the call.
    fn send_on(&mut self, made: CompId, sig: &ViewSig, span: Span) -> Vec<TyId> {
        let mut views = std::mem::take(&mut self.c.program.comps[made].blocks[BlockId(0)].views);
        let mut type_args = Vec::new();
        // Behind it are the other windows of the app.
        if let [view, ..] = &mut views[..] {
            let (handlers, args) = match view {
                View::Comp(usage) => {
                    let CompUse {
                        handlers,
                        type_args,
                        ..
                    } = &mut **usage;
                    (Some(handlers), type_args.clone())
                }
                View::Node(node) => (Some(&mut node.handlers), Vec::new()),
                _ => (None, Vec::new()),
            };
            type_args = args;
            if let Some(handlers) = handlers {
                let is_node = matches!(sig.target, ViewTarget::Node(_));
                for (i, event) in sig.events.iter().enumerate() {
                    let of = if is_node {
                        EventId::from_name(event.sig.name.as_str()).map(HandlerEvent::Scene)
                    } else {
                        Some(HandlerEvent::Comp(i as u32))
                    };
                    let Some(of) = of else {
                        continue;
                    };
                    let types: Vec<TyId> = event.sig.params.iter().map(|p| p.ty).collect();
                    let types = self.c.subst_all(&types, &type_args, None);
                    let own = &mut self.c.program.comps[made].events;
                    own.push(Event {
                        name: event.sig.name,
                        params: (event.sig.params.iter().map(|p| p.name))
                            .zip(types.iter().copied())
                            .collect(),
                        optional: true,
                        span: self.c.index.definitions[event.def].span,
                    });
                    let known = handlers.iter().position(|h| h.event == of);
                    let then = known.map(|at| handlers.remove(at).func);
                    let func = self.sender(made, i as u32, event.sig.name, &types, then, span);
                    handlers.push(Handler {
                        event: of,
                        func,
                        span,
                    });
                }
            }
        }
        self.c.program.comps[made].blocks[BlockId(0)].views = views;
        type_args
    }

    /// A handler that sends an event on, and then runs the one that is written.
    fn sender(
        &mut self,
        made: CompId,
        number: u32,
        name: Symbol,
        types: &[TyId],
        then: Option<FuncId>,
        span: Span,
    ) -> FuncId {
        let module = self.env.module;
        let names = self.scope.names.clone();
        let info = FuncInfo::made(module, Owner::Component(made), names);
        let name = Symbol::new(&format!("test.on_{name}"));
        let id = self.c.new_func(name, span, info);
        let values: Vec<Expr> = (types.iter().enumerate())
            .map(|(i, ty)| Expr::new(ExprKind::Local(LocalId(i as u32)), *ty, span))
            .collect();
        let sent = Expr::new(
            ExprKind::Emit(number, values.clone()),
            TypeTable::VOID,
            span,
        );
        let mut stmts = vec![sent];
        if let Some(then) = then {
            let of = &self.c.program.funcs[then];
            let (ret, is_async) = (of.ret, of.is_async);
            let ty = if is_async {
                self.c.ty(Ty::Task(ret))
            } else {
                ret
            };
            stmts.push(Expr::new(
                ExprKind::Call(then, Vec::new(), values),
                ty,
                span,
            ));
        }
        let stmts = stmts.into_iter().map(|e| Stmt {
            kind: StmtKind::Expr(e),
            span,
        });
        let body = ExprKind::Block(stmts.collect(), None);
        let func = &mut self.c.program.funcs[id];
        func.owner = Some((made, BlockId(0)));
        func.params = types.len() as u32;
        func.defaults = vec![None; types.len()];
        let locals = types.iter().map(|ty| Local {
            name: Symbol::EMPTY,
            ty: *ty,
            mutable: false,
            span,
        });
        func.locals = locals.collect::<IndexVec<LocalId, Local>>();
        func.body = FuncBody::Expr(Expr::new(body, TypeTable::VOID, span));
        id
    }

    /// `C.Event` with the type arguments of a call.
    fn event_type(&mut self, id: OtherId, type_args: Vec<TyId>) -> TyId {
        match self.c.event_enum(id) {
            Some(events) => self.c.ty(Ty::Enum(events, type_args)),
            None => TypeTable::NEVER,
        }
    }
}

impl crate::checker::Checker<'_> {
    /// `TestView<E>`
    pub fn test_view(&mut self, events: TyId) -> Option<TyId> {
        let entry = self.library_item("TestView")?;
        let Def::Type(TypeDef::Opaque(decl)) = entry.def else {
            return None;
        };
        Some(self.opaque(decl, vec![events]))
    }
}

/// Whether a call only gives values to properties that the component has itself. What stands in `<…>` may not follow from
/// them, and `Render` has no place for it.
fn is_plain(sig: &ViewSig, given: Given<'_>) -> bool {
    let is_own = |arg: &ast::Arg| match &arg.kind {
        ArgKind::Value {
            name,
            mode: ArgMode::Plain,
            ..
        } => name.is_none_or(|n| sig.prop(n.name).is_some()),
        _ => false,
    };
    given.children.is_none() && given.type_args.is_empty() && given.args.iter().all(is_own)
}
