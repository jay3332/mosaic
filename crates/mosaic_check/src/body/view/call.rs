//! Calls of components.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, Code, CompUse, Expr, ExprKind, Handler, HandlerEvent, Node, Ty, TyId, TypeTable, View,
};
use mosaic_syntax::ast::{self, ArgMode};

use super::super::infer::{Arg, Callee, Defaults, Given};
use super::super::{Body, Direct, Ret};
use super::args::{EventOf, Use};
use super::bind::Bound;
use super::sheet::{Own, Styling, alone, moved};
use super::style::Ranked;
use super::template::has_use;
use crate::comps::{EventSig, ViewSig, ViewTarget};
use crate::decl::OtherId;

impl<'a> Body<'_, 'a> {
    /// Shows something that has a name: a built-in view, a component, a layout, a drawing or a platform view.
    pub(in crate::body) fn use_component(
        &mut self,
        id: OtherId,
        given: Given<'a>,
        out: &mut Vec<View>,
    ) {
        let Some(sig) = self.c.view_sig(id) else {
            self.enter(Ret::Nothing, false);
            self.quietly(given);
            self.leave();
            return;
        };
        if sig.target == ViewTarget::Every {
            self.not_shown(&sig, given);
        }
        self.text_and_spans(&sig, given);
        let mut call = self.sorted(id, sig, given);
        let mut bounds = Vec::new();
        let mut children = Vec::new();
        let mut arguments = Styling::default();
        let mut ranked = Ranked::default();
        match call.sig.target {
            ViewTarget::Node(_) | ViewTarget::Every => {
                self.node_values(&mut call, &mut ranked, &mut children, &mut bounds);
            }
            ViewTarget::Comp(_) | ViewTarget::Canvas(..) => {
                arguments.own = self.own_values(&mut call, &mut bounds);
            }
        }
        for value in &call.universal {
            if value.mode == ArgMode::Bind {
                self.bound(&call, value, false);
            }
            let ty = call.every.sig.params[value.prop].ty;
            let raw = value.mode != ArgMode::Plain;
            let code = self.styled(value.name, raw, value.value, ty);
            self.attrs(value.name, code, &mut ranked);
        }
        let mut styling = Styling::default();
        let has_templates = !call.templates.is_empty()
            || call.rules.iter().any(|(_, styles)| has_use(styles))
            || self.c.themes.uses.iter().any(|one| Some(one.on) == call.on);
        if has_templates {
            for own in &arguments.own {
                call.values[own.prop] = Some(own.value.clone());
            }
        }
        if has_templates {
            styling = self.theme_templates(&mut call);
        }
        for template in std::mem::take(&mut call.templates) {
            let template = self.template(&call, template, false);
            self.weaker_values(&mut call, &template);
            styling.over(template, &self.c.program.types);
        }
        arguments.sheet = ranked.sheet(&self.c.program.types);
        styling.over(arguments, &self.c.program.types);
        self.open_rules();
        for (cond, styles) in &call.rules {
            let rule = self.rule(&call, cond, styles, false);
            styling.over(rule, &self.c.program.types);
        }
        self.close_rules();
        let in_text = call.sig.target == ViewTarget::Node(NodeKind::Text);
        let outer = std::mem::replace(&mut self.in_text, in_text);
        let slot = self.children(&mut call, &mut children);
        self.in_text = outer;
        let handlers = self.handlers(&call, &bounds);
        self.must_have(&call, slot.is_some());
        self.unhandled(&call, &handlers);
        let (own_handlers, outer_handlers) = handlers
            .into_iter()
            .partition(|h: &Handler| matches!(h.event, HandlerEvent::Comp(_)));
        if let ViewTarget::Node(kind) = call.sig.target {
            let node = self.node(kind, styling, outer_handlers, children, given.span);
            out.push(View::Node(Box::new(node)));
            return;
        }
        let Some(comp) = call.sig.comp() else {
            return;
        };
        let props = self.props(&call, &styling.own, slot);
        let mut usage = CompUse {
            comp,
            type_args: call.type_args,
            props,
            handlers: own_handlers,
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span: given.span,
        };
        if let ViewTarget::Canvas(_, kind) = call.sig.target {
            let mut node = self.node(kind, styling, outer_handlers, children, given.span);
            node.comp = Some(Box::new(usage));
            out.push(View::Node(Box::new(node)));
            return;
        }
        if self.c.is_router(comp)
            && let Some(arg) = given.args.first()
        {
            self.report(
                Diagnostic::error(
                    "component.unknown_argument",
                    arg.span,
                    "`Router` has no view of its own that could take this",
                )
                .note(
                    "it shows what a route shows; say it there, or put `Router()` into a `Column`",
                ),
            );
        }
        usage.outer = styling.sheet.attrs;
        usage.outer_rules = styling.sheet.rules;
        usage.outer_handlers = outer_handlers;
        out.push(View::Comp(Box::new(usage)));
    }

    fn node(
        &mut self,
        kind: NodeKind,
        styling: Styling,
        handlers: Vec<Handler>,
        children: Vec<View>,
        span: Span,
    ) -> Node {
        Node {
            kind,
            comp: None,
            attrs: styling.sheet.attrs,
            rules: styling.sheet.rules,
            handlers,
            gestures: Vec::new(),
            is_root: false,
            children,
            span,
        }
    }

    // Values

    /// The own arguments of a built-in view, which become properties of its node.
    fn node_values(
        &mut self,
        call: &mut Use<'a>,
        ranked: &mut Ranked,
        children: &mut Vec<View>,
        bounds: &mut Vec<Bound<'a>>,
    ) {
        for value in &call.own.clone() {
            let ty = call.types[value.prop];
            if ty == TypeTable::VIEW {
                let span = value.value.span;
                if call.sig.target == ViewTarget::Node(NodeKind::Text) {
                    self.not_in_text(span, "a value of the type `View`");
                }
                let value = self.code(|b| b.check(value.value, ty));
                if !matches!(value.expr.kind, ExprKind::Error) {
                    children.push(View::Slot { value, span });
                }
                continue;
            }
            let code = if value.mode == ArgMode::Bind {
                let bound = self.bound(call, value, true);
                let is_right = bound.is_some();
                bounds.extend(bound);
                self.code(|b| {
                    let found = b.value(value.value, Some(ty));
                    b.value_of_bind(found, value.name, ty, is_right)
                })
            } else {
                self.styled(value.name, value.mode == ArgMode::Raw, value.value, ty)
            };
            call.values[value.prop] = Some(code.clone());
            self.attrs(value.name, code, ranked);
        }
    }

    /// The own arguments of a component, which together say what its type parameters are.
    fn own_values(&mut self, call: &mut Use<'a>, bounds: &mut Vec<Bound<'a>>) -> Vec<Own> {
        let callee = Callee {
            sig: call.sig.sig.clone(),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        let mut bound = vec![false; call.sig.sig.params.len()];
        let mut right = Vec::new();
        for value in &call.own {
            if value.mode == ArgMode::Bind {
                bound[value.prop] = true;
                if let Some(one) = self.bound(call, value, true) {
                    right.push(value.prop);
                    bounds.push(one);
                }
            }
        }
        self.enter(Ret::Nothing, false);
        let found = self.apart(|b| {
            let args: Vec<Arg<'a>> = call
                .own
                .iter()
                .map(|value| {
                    let arg = b.argument(value.value, value.prop);
                    if !bound[value.prop] {
                        return arg;
                    }
                    let ty = call.types[value.prop];
                    let has_params = b.c.has_params(ty);
                    let found = b.value(value.value, (!has_params).then_some(ty));
                    arg.bound(found, right.contains(&value.prop))
                })
                .collect();
            b.infer(
                &callee,
                args,
                call.given,
                Some(TypeTable::VIEW),
                call.is_wrong,
            )
        });
        for (param, span) in &found.lambdas {
            if let Some(Some(value)) = found.values.get(*param)
                && let Some(func) = super::super::infer::closure_in(value)
            {
                self.lambda_runs(func, Direct::No, TypeTable::VIEW, *span, call.given.name);
            }
        }
        // Each value is code of its own, but they are checked together.
        let whole = self.end_code(Expr::new(
            ExprKind::Error,
            TypeTable::ERROR,
            call.given.span,
        ));
        call.types = found.types;
        call.type_args = found.type_args;
        let mut own = Vec::with_capacity(found.order.len());
        let mut values = found.values;
        for prop in found.order {
            if let Some(value) = values[prop].take() {
                own.push(Own {
                    prop,
                    cond: None,
                    value: alone(&whole.locals, value),
                });
            }
        }
        for value in &call.own {
            if value.mode == ArgMode::Plain {
                self.written_out(value.name, value.value);
            }
        }
        own
    }

    /// The value of a property that is bound.
    pub(in crate::body) fn value_of_bind(
        &mut self,
        value: Expr,
        name: Symbol,
        ty: TyId,
        report: bool,
    ) -> Expr {
        let span = value.span;
        match self.try_convert(value, ty) {
            Ok(value) => value,
            Err(value) => {
                if report {
                    self.wrong_bind(span, value.ty, name, ty);
                }
                Expr::new(ExprKind::Error, ty, span)
            }
        }
    }

    /// What stands in the braces. A node has them as its children, and gets a value for a slot of a component.
    fn children(&mut self, call: &mut Use<'a>, out: &mut Vec<View>) -> Option<(usize, Expr)> {
        let block = call.given.children?;
        let brace = Span::new(block.span.file, block.span.start, block.span.start + 1);
        let prop = call.sig.prop(Symbol::new("children"));
        let target = call.sig.target;
        let is_layout = matches!(target, ViewTarget::Canvas(_, NodeKind::Custom));
        if prop.is_none() && !is_layout {
            if target != ViewTarget::Every {
                let name = call.sig.sig.name;
                let mut diagnostic = Diagnostic::error(
                    "component.no_children",
                    brace,
                    format!("`{name}` has no property `children`, so nothing can stand in it"),
                );
                if block.stmts.is_empty() {
                    let space = Span::new(brace.file, call.head_end(), block.span.end);
                    let parens = if call.given.parens.is_some() {
                        ""
                    } else {
                        "()"
                    };
                    diagnostic =
                        diagnostic.fix(FixStatus::Certain, "leave out the braces", space, parens);
                }
                self.report(diagnostic);
            }
            // What is in it is still looked at.
            let id = self.inner_block();
            self.fill(id, |b, out| b.views(block, out));
            return None;
        }
        if is_layout || matches!(target, ViewTarget::Node(_)) {
            if prop.is_some() && call.own.iter().any(|v| Some(v.prop) == prop) {
                out.clear();
            }
            self.views(block, out);
            return None;
        }
        let prop = prop?;
        let id = self.inner_block();
        self.fill(id, |b, out| b.views(block, out));
        let value = Expr::new(ExprKind::ViewBlock(id), TypeTable::VIEW, block.span);
        self.c.index.types.push((block.span, TypeTable::VIEW));
        let ty = call.types[prop];
        match self.try_convert(value, ty) {
            Ok(value) => Some((prop, value)),
            Err(_) => {
                let shown = self.show(ty);
                self.report(Diagnostic::error(
                    "component.no_children",
                    brace,
                    format!(
                        "the property `children` of `{}` is a `{shown}`, and braces hold a `View`",
                        call.sig.sig.name
                    ),
                ));
                None
            }
        }
    }

    /// The values of all properties that have one here.
    fn props(
        &mut self,
        call: &Use<'a>,
        own: &[Own],
        slot: Option<(usize, Expr)>,
    ) -> Vec<(CellId, Code)> {
        let mut props = Vec::new();
        for prop in 0..call.sig.cells.len() {
            let mut value = match &slot {
                Some((at, value)) if *at == prop => Some(Code::constant(value.clone())),
                _ => None,
            };
            for own in own.iter().filter(|own| own.prop == prop) {
                let Some(cond) = &own.cond else {
                    value = Some(own.value.clone());
                    continue;
                };
                let base = value.take().or_else(|| self.default_here(call, own, prop));
                let Some(base) = base else {
                    break;
                };
                value = self.only_when(cond, &own.value, base);
            }
            if let Some(value) = value {
                props.push((call.sig.cells[prop], value));
            }
        }
        props
    }

    /// Notes what a template says about properties without an argument, for the templates after it.
    pub(super) fn weaker_values(&mut self, call: &mut Use<'a>, template: &Styling) {
        for own in &template.own {
            if call.own.iter().any(|v| v.prop == own.prop) {
                continue;
            }
            let value = match &own.cond {
                None => Some(own.value.clone()),
                Some(cond) => {
                    let base = call.values[own.prop].take();
                    let base = base.or_else(|| self.default_here(call, own, own.prop));
                    base.and_then(|base| self.only_when(cond, &own.value, base))
                }
            };
            call.values[own.prop] = value;
        }
    }

    /// A value that only counts while a condition holds.
    fn only_when(&mut self, cond: &mosaic_ir::StyleCond, value: &Code, base: Code) -> Option<Code> {
        let span = value.expr.span;
        let ty = base.expr.ty;
        let mut locals = base.locals;
        let cond = self.cond_value(cond, &mut locals, span)?;
        let value = moved(&value.locals, value.expr.clone(), &mut locals);
        let kind = ExprKind::If(Box::new(cond), Box::new(value), Some(Box::new(base.expr)));
        Some(Code {
            locals,
            expr: Expr::new(kind, ty, span),
            deps: Default::default(),
        })
    }

    /// The default of a property as the caller can compute it, for a rule that only sometimes sets the property.
    fn default_here(&mut self, call: &Use<'a>, own: &Own, prop: usize) -> Option<Code> {
        let comp = call.sig.comp()?;
        let cell = call.sig.cells[prop];
        self.c.cell_code(comp, cell, call.given.name);
        let props = &self.c.program.comps[comp].props;
        let default = props.iter().find(|p| p.cell == cell)?.default.clone();
        let Some(default) = default else {
            // That there is no value was reported, unless it is a slot.
            let is_slot = call.types[prop] == TypeTable::VIEW;
            return is_slot.then(|| self.empty_slot(own.value.expr.span));
        };
        if self.c.is_movable(&default) {
            let mut default = default;
            if !call.type_args.is_empty() {
                self.c.fill_params(&mut default, &call.type_args);
            }
            return Some(default);
        }
        let name = call.sig.sig.params[prop].name;
        self.report(
            Diagnostic::error(
                "style.rule_property",
                own.value.expr.span,
                format!("the default of `{name}` depends on other values of `{}`, so there is nothing here to go back to when the condition doesn't hold", call.sig.sig.name),
            )
            .note(format!("give `{name}` a value in the arguments too")),
        );
        None
    }

    fn empty_slot(&mut self, span: Span) -> Code {
        let id = self.inner_block();
        Code::constant(Expr::new(ExprKind::ViewBlock(id), TypeTable::VIEW, span))
    }

    /// Reports properties without a value.
    pub(super) fn must_have(&mut self, call: &Use<'a>, has_children: bool) {
        let children = Symbol::new("children");
        let missing: Vec<_> = call
            .sig
            .sig
            .params
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                !p.has_default
                    && !call.own.iter().any(|v| v.prop == *i)
                    && !(p.name == children && (has_children || call.given.children.is_some()))
            })
            .map(|(_, p)| p)
            .collect();
        // An argument with a wrong name is most likely one of those.
        let Some(first) = missing.first().filter(|_| !call.is_wrong) else {
            return;
        };
        if let [one] = &missing[..]
            && one.name == "label"
            && call.sig.target == ViewTarget::Node(NodeKind::Image)
        {
            let (at, before, after) = call.place_for_argument();
            self.report(
                Diagnostic::error(
                    "access.no_label",
                    call.given.name,
                    "nobody who only hears the program knows what this picture shows",
                )
                .note(
                    "say it with `label: \"…\"`, or with `label: .decorative` that it adds nothing",
                )
                .fix(
                    FixStatus::Likely,
                    "say that it only decorates",
                    at,
                    format!("{before}label: .decorative{after}"),
                ),
            );
            return;
        }
        let shown: Vec<String> = missing
            .iter()
            .map(|p| format!("`{}: {}`", p.name, self.show(p.ty)))
            .collect();
        let shown = match &shown[..] {
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            [] => return,
        };
        let mut diagnostic = Diagnostic::error(
            "component.missing_property",
            call.given.name,
            format!("`{}` also needs {shown}", call.sig.sig.name),
        )
        .label(first.span, "declared here");
        // A state or a name with the same name and type is most likely what is meant.
        if let [one] = &missing[..]
            && self.has_value_called(one.name, one.ty)
        {
            let (at, before, after) = call.place_for_argument();
            let name = one.name;
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("pass `{name}`"),
                at,
                format!("{before}{name}: {name}{after}"),
            );
        }
        self.report(diagnostic);
    }

    // Events

    fn handlers(&mut self, call: &Use<'a>, bounds: &[Bound<'a>]) -> Vec<Handler> {
        let mut out = Vec::new();
        for bound in bounds {
            let handled = call.handlers.iter().find(|h| h.event == bound.event);
            let handler = self.one_handler(call, bound.event, Some(bound), handled.map(|h| h.ast));
            out.extend(handler);
        }
        for handled in &call.handlers {
            if bounds.iter().any(|b| b.event == handled.event) {
                continue;
            }
            out.extend(self.one_handler(call, handled.event, None, Some(handled.ast)));
        }
        out.extend(self.led_away(call));
        out
    }

    /// With an `href`, a click has something to do already, so nobody has to handle `click`. An empty handler stands for it.
    fn led_away(&mut self, call: &Use<'a>) -> Option<Handler> {
        let mut values = call.own.iter().chain(&call.universal);
        if !values.any(|v| v.name == "href") {
            return None;
        }
        let needs = |e: &EventSig| e.sig.name == "click" && e.sig.params.is_empty() && !e.optional;
        let event = EventOf::Own(call.sig.events.iter().position(needs)?);
        let is_handled = call.handlers.iter().any(|h| h.event == event);
        if is_handled {
            return None;
        }
        self.one_handler(call, event, None, None)
    }

    fn one_handler(
        &mut self,
        call: &Use<'a>,
        event: EventOf,
        bound: Option<&Bound<'a>>,
        ast: Option<&'a ast::Handler>,
    ) -> Option<Handler> {
        let of = call.event(event).clone();
        let is_node = !matches!(call.sig.target, ViewTarget::Comp(_));
        let scene = || EventId::from_name(of.sig.name.as_str()).map(HandlerEvent::Scene);
        let to = match event {
            EventOf::Own(i) if !matches!(call.sig.target, ViewTarget::Node(_)) => {
                Some(HandlerEvent::Comp(i as u32))
            }
            _ => scene(),
        };
        let types: Vec<TyId> = of.sig.params.iter().map(|p| p.ty).collect();
        let types = if matches!(event, EventOf::Own(_)) && !is_node {
            self.c.subst_all(&types, &call.type_args, None)
        } else {
            types
        };
        let is_key = matches!(event, EventOf::Every(_)) && of.sig.name == "key";
        let func = self.handler(&of, &types, is_key, bound, ast);
        let span = ast.map_or_else(|| bound.map_or(call.given.name, |b| b.span), |h| h.span);
        Some(Handler {
            event: to?,
            func,
            span,
        })
    }

    /// Reports events that somebody has to handle.
    fn unhandled(&mut self, call: &Use<'a>, handlers: &[Handler]) {
        let is_node = matches!(call.sig.target, ViewTarget::Node(_));
        for (i, event) in call.sig.events.iter().enumerate() {
            let name = event.sig.name;
            let is_handled = handlers.iter().any(|h| match h.event {
                HandlerEvent::Comp(at) => !is_node && at as usize == i,
                HandlerEvent::Scene(id) => is_node && name == id.name(),
            }) || call.handlers.iter().any(|h| h.event == EventOf::Own(i));
            if event.optional || is_handled || call.is_wrong {
                continue;
            }
            // A `bind` that was reported would have handled it.
            if call.own.iter().any(|v| v.mode == ArgMode::Bind) && name.as_str().ends_with("change")
            {
                continue;
            }
            let mut diagnostic = Diagnostic::error(
                "event.unhandled",
                call.given.name,
                format!(
                    "nothing here handles the event `{name}` of `{}`",
                    call.sig.sig.name
                ),
            )
            .label(self.c.index.definitions[event.def].span, "declared here");
            let params: Vec<&str> = event.sig.params.iter().map(|p| p.name.as_str()).collect();
            let changes = self.value_of_event(call, i).copied();
            if let Some(value) = &changes
                && self.is_bindable(call, value)
            {
                let place = self.shorten(value.value.span);
                self.report(
                    diagnostic
                        .note(format!(
                            "`{name}` brings the new value, and nothing stores it"
                        ))
                        .fix(
                            FixStatus::Likely,
                            format!("let it change `{place}`"),
                            value.value.span.at_start(),
                            "bind ",
                        ),
                );
                continue;
            }
            // An empty handler would keep the value as it is, whatever people do.
            let (title, body) = if changes.is_some() {
                diagnostic = diagnostic.note(format!(
                    "`{name}` brings the new value, and `{}` stays the same until something stores it",
                    params[0]
                ));
                ("store the new value", "=> …")
            } else {
                ("handle it", "{ }")
            };
            let handler = match &params[..] {
                [] => format!("on {name} {body}"),
                [new] if changes.is_some() => format!("on {name}({new}) {body}"),
                params => {
                    let blank = vec!["_"; params.len()].join(", ");
                    format!("on {name}({blank}) {body}")
                }
            };
            let (at, before, after) = call.place_for_argument();
            let text = format!("{before}{handler}{after}");
            self.report(diagnostic.fix(FixStatus::Likely, title, at, text));
        }
    }

    // Services

    /// `Payments(key: "…")`, with the values of its properties.
    pub(super) fn service_values(
        &mut self,
        sig: &Rc<ViewSig>,
        given: Given<'a>,
    ) -> Vec<(CellId, Code)> {
        self.enter(Ret::Nothing, false);
        let values = self.apart(|b| b.service_arguments(sig, given));
        let whole = self.end_code(Expr::new(ExprKind::Error, TypeTable::ERROR, given.span));
        values
            .into_iter()
            .map(|(cell, value)| (cell, alone(&whole.locals, value)))
            .collect()
    }

    fn service_arguments(&mut self, sig: &Rc<ViewSig>, given: Given<'a>) -> Vec<(CellId, Expr)> {
        let callee = Callee {
            sig: sig.sig.clone(),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        let mut failed = false;
        let mut args = self.arguments(given, &mut failed);
        self.match_arguments(&sig.sig, &mut args, given, &mut failed);
        let found = self.infer(&callee, args, given, None, failed);
        let values = sig.cells.iter().copied().zip(found.values);
        values
            .filter_map(|(cell, value)| Some((cell, value?)))
            .collect()
    }

    /// An implementation of a service as a value, for tests and the app.
    pub(in crate::body) fn make_service(&mut self, sig: &Rc<ViewSig>, given: Given<'a>) -> Expr {
        let values = self.service_arguments(sig, given);
        let Some(comp) = sig.comp() else {
            return self.error(given.span);
        };
        let implements = self.c.program.comps[comp].implements.as_ref();
        let Some(service) = implements.map(|i| i.service) else {
            return self.error(given.span);
        };
        let ty = self.c.ty(Ty::Service(service, comp));
        Expr::new(ExprKind::MakeService(comp, values), ty, given.span)
    }
}
