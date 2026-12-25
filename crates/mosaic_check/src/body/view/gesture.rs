//! Gestures: the handlers of their phases, and `use` among the arguments of a view.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{CompId, CompUse, FuncId, TyId, ViewKind};
use mosaic_syntax::ast::{self, ArgKind, Ident};

use super::super::Body;
use super::super::infer::Given;
use super::args::{Use, is_given};
use crate::checker::Checker;
use crate::comps::{EventSig, ViewSig, ViewTarget};
use crate::decl::{Def, OtherId};
use crate::text::{list_of_names, similar};
use crate::types::Wanted;

impl<'a> Checker<'a> {
    /// The function of a handler in a phase.
    pub fn phase_handler(
        &mut self,
        comp: CompId,
        event: &EventSig,
        ast: &'a ast::Handler,
    ) -> FuncId {
        let types: Vec<TyId> = event.sig.params.iter().map(|p| p.ty).collect();
        let is_key = event.sig.name == "key";
        let module = self.comps[comp].module;
        let mut body = self.comp_body(comp, module);
        body.handler(event, &types, is_key, None, Some(ast))
    }
}

impl<'a> Body<'_, 'a> {
    /// The gestures of a view, in the order in which they are written. What is left in `call` are templates.
    pub(super) fn gestures(&mut self, call: &mut Use<'a>) -> Vec<CompUse> {
        let mut found = Vec::new();
        for arg in call.given.args {
            let ArgKind::Use(one) = &arg.kind else {
                continue;
            };
            let Some(id) = self.gesture_named(&one.name) else {
                continue;
            };
            call.templates.retain(|other| !std::ptr::eq(*other, one));
            // Says whether it can be used here, and that it is.
            let module = self.env.module;
            if self
                .c
                .path_entry(&one.name, module, Wanted::Value)
                .is_none()
            {
                continue;
            }
            if call.sig.shows() == ViewKind::Thing {
                let of = call.sig.sig.name;
                self.report(
                    Diagnostic::error(
                        "space.argument",
                        span_of(&one.name),
                        format!("a gesture does nothing for `{of}`, which is a thing in space"),
                    )
                    .note("the `Scene3D` that it is in can have it"),
                );
                continue;
            }
            if call.sig.target == ViewTarget::Node(NodeKind::Span) {
                self.report(
                    Diagnostic::error(
                        "text.children",
                        span_of(&one.name),
                        "a gesture does nothing for a `Span`, which has no box of its own",
                    )
                    .note("the `Text` around it can have one"),
                );
                continue;
            }
            found.extend(self.attached(id, one, arg.span));
        }
        found
    }

    /// The gesture that a name stands for, if it is one.
    fn gesture_named(&mut self, name: &ast::Path) -> Option<OtherId> {
        let (first, rest) = name.parts.split_first()?;
        let mut def = self.c.lookup(self.env.module, first.name)?.def;
        for part in rest {
            let Def::Module(inside) = def else {
                return None;
            };
            def = self.c.modules[inside].names.get(&part.name)?.def;
        }
        match def {
            Def::Other(id) if self.c.others[id].is_gesture() => Some(id),
            _ => None,
        }
    }

    pub(super) fn is_gesture(&mut self, name: &ast::Path) -> bool {
        self.gesture_named(name).is_some()
    }

    /// `use G(…)`, which is checked like a call of a component.
    fn attached(&mut self, id: OtherId, one: &'a ast::Use, whole: Span) -> Option<CompUse> {
        let sig = self.c.view_sig(id)?;
        let comp = sig.comp()?;
        self.c.uses_comp(comp);
        let name = span_of(&one.name);
        let args = one.args.as_deref();
        let given = Given {
            type_args: &[],
            args: args.unwrap_or_default(),
            span: whole,
            name,
            children: None,
            parens: args.map(|_| Span::new(whole.file, name.end, whole.end)),
        };
        let mut call = self.sorted(id, sig, given);
        for arg in given.args {
            let what = match &arg.kind {
                ArgKind::Use(_) => "`use` is",
                ArgKind::When(..) => "a `when` is",
                _ => continue,
            };
            let of = call.sig.sig.name;
            self.report(
                Diagnostic::error(
                    "component.unknown_argument",
                    arg.span,
                    format!("{what} for views, and `{of}` is a gesture"),
                )
                .note("it can stand next to it, among the arguments of the view"),
            );
        }
        let mut bounds = Vec::new();
        let own = self.own_values(&mut call, &mut bounds);
        let handlers = self.handlers(&call, &bounds);
        self.must_have(&call, false);
        self.unhandled(&call, &handlers);
        self.c.uses_comp(comp);
        Some(CompUse {
            comp,
            type_args: Vec::new(),
            props: self.props(&call, &own, None),
            handlers,
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span: whole,
        })
    }

    /// Reports a gesture in a `when`, where only templates count.
    pub(super) fn gesture_in_rule(&mut self, name: &ast::Path) {
        let shown = self.c.text(span_of(name));
        self.report(
            Diagnostic::error(
                "template.unknown",
                span_of(name),
                format!("`{shown}` is a gesture, and a `when` can only use templates"),
            )
            .note(format!(
                "`use {shown}` stands directly among the arguments of the view: handlers can't come and go with a condition, but a parameter can say when it does something"
            )),
        );
    }

    /// Reports the name of a value that a gesture doesn't take.
    pub(super) fn unknown_parameter(&mut self, sig: &ViewSig, name: Ident, args: &[ast::Arg]) {
        let of = sig.sig.name;
        let diagnostic = Diagnostic::error(
            "component.unknown_argument",
            name.span,
            format!("the gesture `{of}` has no parameter `{}`", name.name),
        );
        if sig.event(name.name).is_some() {
            self.report(diagnostic.note(format!(
                "`{0}` is an event, which is handled with `on {0} => …`",
                name.name
            )));
            return;
        }
        let names = || sig.sig.params.iter().map(|p| p.name);
        let free = names().filter(|n| !is_given(sig, args, *n));
        let diagnostic = if let Some(better) = similar(name.name.as_str(), free.map(|n| n.as_str()))
        {
            let title = format!("use `{better}`");
            diagnostic.fix(FixStatus::Likely, title, name.span, better)
        } else if self.c.every(ViewKind::Flat).prop(name.name).is_some() {
            diagnostic.note(format!(
                "views have `{}`: it stands next to `use {of}`, not in it",
                name.name
            ))
        } else if sig.sig.params.is_empty() {
            diagnostic.note("it takes no values")
        } else {
            diagnostic.note(format!("it has {}", list_of_names(names())))
        };
        self.report(diagnostic);
    }

    /// Reports a handler for an event that a gesture doesn't have.
    pub(super) fn unknown_event_of_gesture(&mut self, call: &Use<'a>, name: Ident) {
        let sig = &call.sig;
        let of = sig.sig.name;
        let diagnostic = Diagnostic::error(
            "event.unknown",
            name.span,
            format!("the gesture `{of}` has no event `{}`", name.name),
        );
        let names = || sig.events.iter().map(|e| e.sig.name);
        let free = names().filter(|n| !is_given(sig, call.given.args, *n));
        let diagnostic = if let Some(better) = similar(name.name.as_str(), free.map(|n| n.as_str()))
        {
            let title = format!("use `{better}`");
            diagnostic.fix(FixStatus::Likely, title, name.span, better)
        } else if self.c.every(ViewKind::Flat).event(name.name).is_some() {
            diagnostic.note(format!(
                "views have `{}`: its handler stands next to `use {of}`, not in it",
                name.name
            ))
        } else if sig.events.is_empty() {
            diagnostic.note("it has no events")
        } else {
            diagnostic.note(format!("it has {}", list_of_names(names())))
        };
        self.report(diagnostic);
    }
}

fn span_of(name: &ast::Path) -> Span {
    let first = name.parts[0].span;
    name.parts.last().map_or(first, |last| first.to(last.span))
}
