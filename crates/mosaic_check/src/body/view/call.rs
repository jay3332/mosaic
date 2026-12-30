//! Calls of components.

use std::sync::Arc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{
    CellId, Code, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, Handler, HandlerEvent, Node,
    Ty, TyId, TypeTable, View, ViewKind,
};
use mosaic_syntax::ast::{self, ArgKind, ArgMode};

use super::super::infer::{Arg, Callee, Defaults, Given};
use super::super::private::without;
use super::super::unnamed::Matched;
use super::super::{Body, Direct, Ret};
use super::args::{EventOf, Use};
use super::bind::Bound;
use super::carry::is_drop;
use super::command::COMMAND;
use super::dead::nones;
use super::fit::Fitter;
use super::guard::goes_on;
use super::handler::Handling;
use super::sheet::{Own, Styling, alone, moved};
use super::space::Holds;
use super::style::Ranked;
use super::template::{has_use, place_of};
use crate::checker::Checker;
use crate::comps::{EventSig, ViewSig, ViewTarget};
use crate::decl::{Def, OtherId};
use crate::effects::Asked;
use crate::templates::Used;

/// Whether `Router()` is written in these views, and not in another `Scroll` or a layer among them.
fn shows_router(views: &ast::Block) -> bool {
    use ast::{ExprKind, StmtKind};
    fn in_expr(e: &ast::Expr) -> bool {
        match &e.kind {
            ExprKind::Call(call) => match &call.callee.kind {
                ExprKind::Name(name) if name.as_str() == "Router" => true,
                ExprKind::Name(name) if matches!(name.as_str(), "Scroll" | "Layer") => false,
                _ => call.children.as_ref().is_some_and(shows_router),
            },
            ExprKind::If(when) => {
                shows_router(&when.then) || when.or_else.as_ref().is_some_and(shows_router)
            }
            ExprKind::Block(views) => shows_router(views),
            _ => false,
        }
    }
    views.stmts.iter().any(|stmt| match &stmt.kind {
        StmtKind::Expr(e) => in_expr(e),
        StmtKind::For { body, .. } | StmtKind::Provide { body, .. } => shows_router(body),
        _ => false,
    })
}

impl<'a> Body<'_, 'a> {
    /// Shows something that has a name: a built-in view, a component, a layout, a drawing or a platform view.
    pub(in crate::body) fn use_component(
        &mut self,
        id: OtherId,
        given: Given<'a>,
        out: &mut Vec<View>,
    ) {
        let id = self.around_router(id, given).unwrap_or(id);
        let declared = self.c.index.definitions[self.c.others[id].def].span;
        self.c.broken.used(declared, given.head());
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
        // It is reported together with what it should be.
        let binds_other = self.binds_other(&call);
        call.is_wrong |= binds_other;
        match call.sig.target {
            ViewTarget::Node(_) | ViewTarget::Every => {
                self.node_values(&mut call, &mut ranked, &mut children, &mut bounds);
            }
            ViewTarget::Comp(_) | ViewTarget::Canvas(..) | ViewTarget::Gesture(_) => {
                self.parts_given(&call);
                arguments.own = self.own_values(&mut call, &mut bounds);
            }
        }
        let is_thing = call.sig.shows() == ViewKind::Thing;
        for value in &call.universal.clone() {
            if is_thing && matches!(value.name.as_str(), "enter" | "exit") {
                self.way_of_thing(value.value);
            }
            let mut ty = call.every.sig.params[value.prop].ty;
            if value.mode == ArgMode::Bind {
                self.bound(&call, value, false);
                if binds_other {
                    // It is for another property, whose type isn't this one.
                    ty = TypeTable::ERROR;
                }
            }
            let raw = value.mode != ArgMode::Plain;
            let code = match value.name == PropId::Carry.name() {
                true => self.carried(value, &call),
                false => self.styled(value.name, raw, value.value, ty),
            };
            if let Some(code) = self.commanded(&mut call, value, code) {
                self.attrs(value.name, code, &mut ranked);
            }
        }
        self.attrs_of_command(&mut call, &mut arguments.own, &mut ranked);
        let gestures = self.gestures(&mut call);
        let mut styling = Styling::default();
        let has_templates = !call.templates.is_empty()
            || call.rules.iter().any(|(_, styles)| has_use(styles))
            || self.c.themes.uses.iter().any(|one| Some(one.on) == call.on);
        if has_templates {
            for own in &arguments.own {
                call.values[own.prop] = Some(own.value.clone());
            }
        }
        // What the last template says about properties, until another one asks for their values.
        let mut last = Styling::default();
        if has_templates {
            styling = self.theme_templates(&mut call, &mut last);
        }
        arguments.sheet = ranked.sheet(&self.c.program.types);
        let mut nones = nones(&arguments.sheet);
        for asked in std::mem::take(&mut call.templates) {
            // `gestures` took the others.
            if let Some(Used::Template(id)) = self.used(&call, asked) {
                self.weaker_values(&mut call, &std::mem::take(&mut last));
                let template = self.template(&call, id, asked, false);
                self.none_over_template(&mut nones, &template.sheet, place_of(&asked.name));
                last.own.clone_from(&template.own);
                styling.over(template, &self.c.program.types);
            }
        }
        styling.over(arguments, &self.c.program.types);
        if call.rules.iter().any(|(_, styles)| has_use(styles)) {
            self.weaker_values(&mut call, &last);
        }
        self.open_rules();
        for (cond, styles) in &call.rules {
            let rule = self.rule(&call, cond, styles, false);
            styling.over(rule, &self.c.program.types);
        }
        self.close_rules();
        let module = self.env.module;
        self.c
            .note_shades(&styling.sheet.attrs, &styling.sheet.rules, module);
        let in_text = self.takes_parts(&call.sig);
        let inside = self.inside_of(&call);
        let outer = (self.in_text, self.holds);
        (self.in_text, self.holds) = (in_text, inside);
        let slot = self.children(&mut call, &mut children);
        (self.in_text, self.holds) = outer;
        let handlers = self.handlers(&call, &bounds);
        self.must_have(&call, slot.is_some());
        self.unhandled(&call, &handlers);
        let (own_handlers, outer_handlers) = handlers
            .into_iter()
            .partition(|h: &Handler| matches!(h.event, HandlerEvent::Comp(_)));
        if let ViewTarget::Node(kind) = call.sig.target {
            if kind == NodeKind::TextInput {
                styling.sheet.hide_passwords(&self.c.program.types);
            }
            let mut node = self.node(kind, styling, outer_handlers, children, given.span);
            node.gestures = gestures;
            out.push(View::Node(Box::new(node)));
            return;
        }
        let Some(comp) = call.sig.comp() else {
            return;
        };
        self.c.uses_comp(comp);
        self.c.gives_types(&call.type_args);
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
            node.gestures = gestures;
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
        usage.outer_gestures = gestures;
        if has_templates {
            self.sized(&mut usage);
        }
        let view = View::Comp(Box::new(usage));
        let is_alone = !self.in_text && self.c.is_in_text(comp);
        out.push(match is_alone {
            true => self.text_of_its_own(view, given.span),
            false => view,
        });
    }

    pub(super) fn node(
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
            if ViewKind::of(ty).is_some() {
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
            if value.name == "origin" {
                self.point_of_shape(&code);
            }
            call.values[value.prop] = Some(code.clone());
            self.attrs(value.name, code, ranked);
        }
    }

    /// The own arguments of a component, which together say what its type parameters are.
    pub(super) fn own_values(
        &mut self,
        call: &mut Use<'a>,
        bounds: &mut Vec<Bound<'a>>,
    ) -> Vec<Own> {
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
        let shown = call.sig.sig.ret;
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
            b.infer(&callee, args, call.given, Some(shown), call.is_wrong)
        });
        for (param, span) in &found.lambdas {
            if let Some(Some(value)) = found.values.get(*param)
                && let Some(func) = super::super::infer::closure_in(value)
            {
                self.lambda_runs(func, Direct::No, &[shown], *span, call.given.name);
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
            let code = own.iter().find(|own| own.prop == value.prop);
            if value.mode == ArgMode::Plain
                && let Some(code) = code
            {
                self.written_out(value.name, value.value, &code.value.expr);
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

    /// What can stand in the braces of a call.
    fn inside_of(&self, call: &Use<'a>) -> Holds<'a> {
        let Some(block) = call.given.children else {
            return self.holds;
        };
        let slot = call.sig.prop(Symbol::new("children"));
        let slot = slot.map(|prop| self.c.below_optionals(call.types[prop]));
        let kind = match call.sig.target {
            ViewTarget::Node(node) => ViewKind::in_node(node),
            // Without a slot nothing can stand there. In a thing, things are meant.
            _ => slot.and_then(ViewKind::of).unwrap_or(call.sig.shows()),
        };
        self.holds.inside(kind, call.given.span, block)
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
                let mut slots = call.sig.sig.params.iter();
                let slot = slots.find_map(|p| {
                    let kind = ViewKind::of(self.c.below_optionals(p.ty))?;
                    Some((p.name, kind))
                });
                if let Some((slot, kind)) = slot {
                    let ty = kind.name();
                    diagnostic = diagnostic.note(format!(
                        "its views are given by name: `{name}({slot}: {{ … }})`; only a property `children: {ty}` gets what stands in braces behind the call"
                    ));
                }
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
        let shown = self.holds.kind.ty();
        let value = Expr::new(ExprKind::ViewBlock(id), shown, block.span);
        self.c.index.types.push((block.span, shown));
        let ty = call.types[prop];
        match self.try_convert(value, ty) {
            Ok(value) => Some((prop, value)),
            Err(_) => {
                let shown = self.show(ty);
                self.report(Diagnostic::error(
                    "component.no_children",
                    brace,
                    format!(
                        "the property `children` of `{}` is a `{shown}`, and braces hold views",
                        call.sig.sig.name
                    ),
                ));
                None
            }
        }
    }

    /// The values of all properties that have one here.
    pub(super) fn props(
        &mut self,
        call: &Use<'a>,
        own: &[Own],
        slot: Option<(usize, Expr)>,
    ) -> Vec<(CellId, Code)> {
        for given in &call.own {
            let ty = call.types[given.prop];
            if matches!(self.c.kind(ty), Ty::Func { .. }) && !self.c.is_action(ty) {
                let events = call.sig.events.iter().map(|event| event.sig.name);
                self.c.asked.push(Asked {
                    span: given.value.span,
                    name: given.name,
                    of: call.sig.sig.name,
                    events: events.collect(),
                });
            }
        }
        let mut values = vec![None; call.sig.cells.len()];
        // The default of a slot can come from a `command`. Without one, there is nothing in it.
        for prop in self.taken_from_command(call) {
            if call.types[prop] == TypeTable::VIEW && !call.own.iter().any(|v| v.prop == prop) {
                values[prop] = Some(self.empty_slot(TypeTable::VIEW, call.given.name));
            }
        }
        if let Some((at, value)) = slot {
            values[at] = Some(Code::constant(value));
        }
        let mut finals = Finals::new(values, own);
        for prop in 0..call.sig.cells.len() {
            self.final_value(call, &mut finals, prop);
        }
        let values = call.sig.cells.iter().zip(finals.values);
        values
            .filter_map(|(cell, value)| Some((*cell, value?)))
            .collect()
    }

    /// Notes what a template says about properties without an argument, for the templates after it.
    pub(super) fn weaker_values(&mut self, call: &mut Use<'a>, template: &Styling) {
        let mut own = template.own.clone();
        own.retain(|own| !call.own.iter().any(|v| v.prop == own.prop));
        if own.is_empty() {
            return;
        }
        let mut finals = Finals::new(std::mem::take(&mut call.values), &own);
        for one in &own {
            self.final_value(call, &mut finals, one.prop);
        }
        call.values = finals.values;
    }

    /// Puts everything that is said about a property together.
    fn final_value(&mut self, call: &Use<'a>, finals: &mut Finals<'_>, prop: usize) {
        if std::mem::replace(&mut finals.is_done[prop], true) {
            return;
        }
        let mut value = finals.values[prop].take();
        let said: Vec<&Own> = finals.own.iter().filter(|own| own.prop == prop).collect();
        // What is below a value without a condition never counts.
        let first = said.iter().rposition(|own| own.cond.is_none());
        for own in &said[first.unwrap_or(0)..] {
            let Some(cond) = &own.cond else {
                value = Some(own.value.clone());
                continue;
            };
            let base = value
                .take()
                .or_else(|| self.default_here(call, finals, own.value.expr.span, prop));
            let Some(base) = base else {
                break;
            };
            value = self.only_when(cond, &own.value, base);
        }
        finals.values[prop] = value;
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
            needs_size: false,
        })
    }

    /// The default of a property as the caller can compute it, for a rule that only sometimes sets the property.
    fn default_here(
        &mut self,
        call: &Use<'a>,
        finals: &mut Finals<'_>,
        at: Span,
        prop: usize,
    ) -> Option<Code> {
        let comp = call.sig.comp()?;
        let Some(default) = self.default_code(call, comp, prop) else {
            // That there is no value was reported, unless it is a slot.
            let ty = call.types[prop];
            return ViewKind::of(ty).map(|_| self.empty_slot(ty, at));
        };
        // It can depend on other properties, which are what this call makes them.
        let mut open = vec![default.clone()];
        let mut seen = vec![false; call.sig.cells.len()];
        while let Some(code) = open.pop() {
            for cell in self.c.cells_read(comp, &code) {
                let other = call.sig.cells.iter().position(|own| *own == cell);
                let Some(other) = other.filter(|other| !seen[*other]) else {
                    continue;
                };
                seen[other] = true;
                self.final_value(call, finals, other);
                if finals.values[other].is_none() {
                    open.extend(self.default_code(call, comp, other));
                }
            }
        }
        let to = self.here();
        let mut fitter = Fitter::new(self.c, comp, to, at);
        fitter.values(call, &finals.values);
        Some(fitter.fitted(&default))
    }

    /// The default of a property as the component says it.
    pub(super) fn default_code(
        &mut self,
        call: &Use<'a>,
        comp: CompId,
        prop: usize,
    ) -> Option<Code> {
        let cell = call.sig.cells[prop];
        self.c.cell_code(comp, cell, call.given.name);
        let props = &self.c.program.comps[comp].props;
        props.iter().find(|p| p.cell == cell)?.default.clone()
    }

    fn empty_slot(&mut self, ty: TyId, span: Span) -> Code {
        let id = self.inner_block();
        Code::constant(Expr::new(ExprKind::ViewBlock(id), ty, span))
    }

    /// Reports properties without a value.
    pub(super) fn must_have(&mut self, call: &Use<'a>, has_children: bool) {
        let children = Symbol::new("children");
        let of_command = self.taken_from_command(call);
        let missing: Vec<_> = call
            .sig
            .sig
            .params
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                !self.c.has_error(p.ty)
                    && (!p.has_default || p.ty != TypeTable::VIEW && of_command.contains(i))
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
            .map(|p| {
                let ty = match p.has_default {
                    // Without a command, it can't be `none`.
                    true => self.c.below_optionals(p.ty),
                    false => p.ty,
                };
                format!("`{}: {}`", p.name, self.show(ty))
            })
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
        let unbound = call.unbound();
        if let Some(unbound) = unbound {
            let (name, event) = (unbound.name, call.sig.events[unbound.event].sig.name);
            diagnostic = diagnostic.note(format!(
                "`{name}: bind …` passes a `state`, and stores what `{event}` brings in it"
            ));
        }
        // `href` is an argument of every view, and `to` the one that a `Link` has for it.
        let href = call.given.args.iter().find_map(|arg| match &arg.kind {
            ArgKind::Value { name, .. } => name.filter(|name| name.name == "href"),
            _ => None,
        });
        if let [one] = &missing[..]
            && one.name == "to"
            && let Some(href) = href
        {
            let title = format!("write `to`, which is where a `{}` leads", call.sig.sig.name);
            diagnostic = diagnostic.fix(FixStatus::Certain, title, href.span, "to");
        }
        // A state or a name with the same name and type is most likely what is meant.
        if let [one] = &missing[..]
            && self.has_value_called(one.name, one.ty)
        {
            let (at, before, after) = call.place_for_argument();
            let name = one.name;
            let bind = if unbound.is_some() { "bind " } else { "" };
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("pass `{name}`"),
                at,
                format!("{before}{name}: {bind}{name}{after}"),
            );
        }
        self.report(diagnostic);
    }

    /// `PageScroll` for a `Scroll` in which `Router()` is written: it scrolls the page, which begins at its top and is at its old place when
    /// somebody goes back. One that says itself where it is stays as it is.
    fn around_router(&self, id: OtherId, given: Given<'a>) -> Option<OtherId> {
        let sig = self.c.view_sig(id)?;
        if sig.target != ViewTarget::Node(NodeKind::Scroll)
            || !given.children.is_some_and(shows_router)
        {
            return None;
        }
        let says_more = |arg: &ast::Arg| match &arg.kind {
            ArgKind::Value { name, .. } => name.as_ref().is_none_or(|name| {
                matches!(name.name.as_str(), "position" | "stick_to_end" | "axis")
            }),
            ArgKind::Use(_) => true,
            ArgKind::On(_) | ArgKind::When(..) => false,
        };
        if given.args.iter().any(says_more) {
            return None;
        }
        match self.c.library_item("PageScroll")?.def {
            Def::Other(page) => Some(page),
            _ => None,
        }
    }

    // Events

    pub(super) fn handlers(&mut self, call: &Use<'a>, bounds: &[Bound<'a>]) -> Vec<Handler> {
        let mut out = Vec::new();
        for bound in bounds {
            let handled = call.handlers.iter().find(|h| h.event == bound.event);
            let handler = self.one_handler(call, bound.event, Some(bound), handled.map(|h| h.ast));
            out.extend(handler);
        }
        let mut drops = Vec::new();
        for handled in &call.handlers {
            if is_drop(call, handled.event) {
                out.extend(self.drop_handler(call, handled, &mut drops));
                continue;
            }
            if bounds.iter().any(|b| b.event == handled.event) {
                continue;
            }
            out.extend(self.one_handler(call, handled.event, None, Some(handled.ast)));
        }
        out.extend(self.led_away(call));
        out.extend(self.click_alone(call));
        out.extend(self.shortcut_handlers(call));
        out
    }

    /// The handler for a click that only has its command to do.
    fn click_alone(&mut self, call: &Use<'a>) -> Option<Handler> {
        call.commands.one.as_ref()?;
        let event = call.every.event(Symbol::new(EventId::Click.name()))?;
        let event = EventOf::Every(event);
        let is_handled = call.handlers.iter().any(|h| h.event == event);
        if is_handled {
            return None;
        }
        self.one_handler(call, event, None, None)
    }

    /// With an `href` or a `command`, a click has something to do already, so nobody has to handle `click`. An empty handler stands for it.
    fn led_away(&mut self, call: &Use<'a>) -> Option<Handler> {
        let mut values = call.own.iter().chain(&call.universal);
        if !values.any(|v| v.name == "href" || v.name == COMMAND) {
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
        let is_node = !matches!(
            call.sig.target,
            ViewTarget::Comp(_) | ViewTarget::Gesture(_)
        );
        let scene = || {
            // To the scene, `change` is something that a person can always do to a field, whatever else happens.
            let is_scroll = call.sig.target == ViewTarget::Node(NodeKind::Scroll)
                && matches!(event, EventOf::Own(_));
            let id = match of.sig.name.as_str() {
                "change" if is_scroll => EventId::Scroll,
                name => EventId::from_name(name)?,
            };
            Some(HandlerEvent::Scene(id))
        };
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
        let goes_on = matches!(event, EventOf::Every(_)) && goes_on(of.sig.name);
        let guarded = call.guarded.iter().copied();
        let guarded = guarded.filter(|h| goes_on && h.event.name == of.sig.name);
        let guarded: Vec<&'a ast::Handler> = guarded.collect();
        let is_click = matches!(event, EventOf::Every(_)) && of.sig.name == EventId::Click.name();
        let handling = Handling {
            command: call.commands.one.as_ref().filter(|_| is_click),
            guarded: &guarded,
            last: ast.filter(|h| !goes_on || h.guard.is_none()),
            is_asked: false,
        };
        let func = self.handler(&of, &types, is_key, bound, handling);
        let span = ast.map_or_else(|| bound.map_or(call.given.name, |b| b.span), |h| h.span);
        Some(Handler {
            event: to?,
            func,
            span,
        })
    }

    /// Reports events that somebody has to handle.
    pub(super) fn unhandled(&mut self, call: &Use<'a>, handlers: &[Handler]) {
        let is_node = matches!(call.sig.target, ViewTarget::Node(_));
        let unbound = call.unbound().map(|unbound| unbound.event);
        for (i, event) in call.sig.events.iter().enumerate() {
            let name = event.sig.name;
            let is_handled = handlers.iter().any(|h| match h.event {
                HandlerEvent::Comp(at) => !is_node && at as usize == i,
                HandlerEvent::Scene(id) => is_node && name == id.name(),
            }) || call.handlers.iter().any(|h| h.event == EventOf::Own(i));
            // Whoever has forgotten to `bind` a property misses both, and hears of the property.
            if event.optional || is_handled || call.is_wrong || unbound == Some(i) {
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
        sig: &Arc<ViewSig>,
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

    fn service_arguments(&mut self, sig: &Arc<ViewSig>, given: Given<'a>) -> Vec<(CellId, Expr)> {
        if let Some(comp) = sig.comp() {
            self.c.uses_comp(comp);
        }
        let Some(hidden) = self.hidden_properties(sig, given) else {
            return Vec::new();
        };
        let known = Arc::new(without(&sig.sig, &hidden));
        let callee = Callee {
            sig: known.clone(),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        let marks = self.c.diagnostics.len();
        let mut failed = false;
        let mut args = self.arguments(given, &mut failed);
        self.match_arguments(&known, &mut args, given, &mut failed);
        let found = self.infer(&callee, args, given, None, failed);
        self.missed_names(
            Matched {
                sig: &known,
                types: &found.types,
                defaults: callee.defaults,
                given,
                order: &found.order,
            },
            marks,
        );
        let cells = sig.cells.iter().copied().enumerate();
        let cells = cells.filter(|(i, _)| !hidden.contains(i)).map(|(_, c)| c);
        let values = cells.zip(found.values);
        values
            .filter_map(|(cell, value)| Some((cell, value?)))
            .collect()
    }

    /// An implementation of a service as a value, for tests and the app.
    pub(in crate::body) fn make_service(&mut self, sig: &Arc<ViewSig>, given: Given<'a>) -> Expr {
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

/// The values of the properties in a call, while they are put together.
struct Finals<'o> {
    values: Vec<Option<Code>>,
    is_done: Vec<bool>,
    /// What is said about them, the strongest last.
    own: &'o [Own],
}

impl<'o> Finals<'o> {
    fn new(values: Vec<Option<Code>>, own: &'o [Own]) -> Self {
        Self {
            is_done: vec![false; values.len()],
            values,
            own,
        }
    }
}

impl Checker<'_> {
    /// The cells of a component that code of it reads, also through its functions.
    pub(super) fn cells_read(&self, comp: CompId, code: &Code) -> Vec<CellId> {
        let mut read = Vec::new();
        let mut funcs: Vec<FuncId> = Vec::new();
        let mut look = |e: &Expr, funcs: &mut Vec<FuncId>| {
            each_expr(e, &mut |e| match &e.kind {
                ExprKind::Cell(cell) if !read.contains(cell) => read.push(*cell),
                ExprKind::Call(func, ..)
                | ExprKind::Closure(func, _)
                | ExprKind::Background(func, _) => {
                    let owner = self.program.funcs[*func].owner;
                    if owner.is_some_and(|(of, _)| of == comp) && !funcs.contains(func) {
                        funcs.push(*func);
                    }
                }
                _ => {}
            });
        };
        look(&code.expr, &mut funcs);
        let mut at = 0;
        while let Some(func) = funcs.get(at) {
            at += 1;
            if let FuncBody::Expr(body) = &self.program.funcs[*func].body {
                look(body, &mut funcs);
            }
        }
        read
    }
}
