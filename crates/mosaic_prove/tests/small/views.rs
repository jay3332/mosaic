//! Components and their views.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::{Idx, Span, Symbol};
use mosaic_ir::{
    Attr, BlockId, CellKind, Code, CompId, CompUse, Const, Event, ExprKind, Handler, HandlerEvent,
    Node, Pattern, PatternVar, Prop, Rule, Spec, StyleCond, Ty, TyId, TypeTable as T, View,
    ViewArm, builder::make,
};
use mosaic_syntax::ast::{self, ExprKind as E, MemberKind, StmtKind as S};

use super::{Env, Small, at, calls::value_of};

/// What parentheses after a view can have besides properties of a component.
#[derive(Default)]
struct Extras {
    attrs: Vec<Attr>,
    rules: Vec<Rule>,
    handlers: Vec<Handler>,
    /// For events of the component itself.
    own_handlers: Vec<Handler>,
}

impl Small {
    /// Properties and events, so that others can use the component.
    pub(super) fn declare_component(&mut self, c: &ast::Component) {
        let comp = self.comps[&c.name.name];
        for member in &c.members {
            match &member.kind {
                MemberKind::Property(p) => {
                    let ty = self.ty(p.ty.as_ref().expect("a type"));
                    let cell = self.b.cell(comp, p.name.name.as_str(), ty, CellKind::Prop);
                    let mut env = Env::in_block(comp, BlockId::new(0));
                    let default = p.default.as_ref();
                    let default = default.map(|e| self.expr(e, Some(ty), &mut env));
                    let default = default.map(|e| env.finish(e));
                    let props = &mut self.b.program.comps[comp].props;
                    props.push(Prop { cell, default });
                }
                MemberKind::Event {
                    name,
                    optional,
                    params,
                } => {
                    let params = params
                        .iter()
                        .map(|p| (p.name.name, self.ty(p.ty.as_ref().expect("a type"))));
                    let params = params.collect();
                    self.b.program.comps[comp].events.push(Event {
                        name: name.name,
                        params,
                        optional: *optional,
                        span: member.span,
                    });
                }
                _ => {}
            }
        }
    }

    pub(super) fn component(&mut self, c: &ast::Component) {
        let comp = self.comps[&c.name.name];
        let root = BlockId::new(0);
        self.methods.clear();
        for member in &c.members {
            if let MemberKind::Func(func) = &member.kind {
                let mut callable = self.declare(func);
                callable.is_method = true;
                self.b.program.funcs[callable.id].owner = Some((comp, root));
                self.methods.insert(func.name.name, callable);
            }
        }
        for member in &c.members {
            let mut env = Env::in_block(comp, root);
            let (decl, is_state) = match &member.kind {
                MemberKind::State(decl) => (decl, true),
                MemberKind::Computed {
                    is_async: false,
                    decl,
                } => (decl, false),
                _ => continue,
            };
            let ty = decl.ty.as_ref().map(|ty| self.ty(ty));
            let value = self.expr(&decl.value, ty, &mut env);
            let (ty, code) = (value.ty, env.finish(value));
            let kind = if is_state {
                CellKind::State(code)
            } else {
                CellKind::Computed(code)
            };
            self.b.cell(comp, decl.name.name.as_str(), ty, kind);
        }
        for member in &c.members {
            match &member.kind {
                MemberKind::Func(func) => {
                    let id = self.methods[&func.name.name].id;
                    self.define(id, func, Env::in_block(comp, root));
                }
                MemberKind::View(stmt) => self.view(stmt, comp, root, true),
                _ => {}
            }
        }
        for member in &c.members {
            if let MemberKind::Spec(spec) = &member.kind {
                let mut out = Spec {
                    givens: Vec::new(),
                    asserts: Vec::new(),
                    budgets: Vec::new(),
                    span: spec.span,
                };
                for clause in &spec.clauses {
                    let mut env = Env::in_block(comp, root);
                    env.is_spec = true;
                    match &clause.kind {
                        ast::SpecClauseKind::Given(e) => {
                            let e = self.expr(e, Some(T::BOOL), &mut env);
                            out.givens.push(env.finish(e));
                        }
                        ast::SpecClauseKind::Assert(e) => {
                            let e = self.expr(e, Some(T::BOOL), &mut env);
                            out.asserts.push(env.finish(e));
                        }
                        ast::SpecClauseKind::Budget(e, device) => {
                            let e = self.expr(e, Some(T::BOOL), &mut env);
                            let device = device.as_ref().map(|e| match &e.kind {
                                E::Implied(name) => name.name,
                                other => panic!("not a device: {other:?}"),
                            });
                            out.budgets.push((env.finish(e), device));
                        }
                    }
                }
                self.b.program.comps[comp].specs.push(out);
            }
        }
    }

    fn code(&mut self, e: &ast::Expr, want: Option<TyId>, comp: CompId, block: BlockId) -> Code {
        let mut env = Env::in_block(comp, block);
        let value = self.expr(e, want, &mut env);
        env.finish(value)
    }

    fn views(&mut self, block: &ast::Block, comp: CompId, id: BlockId, is_root: bool) {
        for stmt in &block.stmts {
            self.view(stmt, comp, id, is_root);
        }
    }

    fn view(&mut self, stmt: &ast::Stmt, comp: CompId, block: BlockId, is_root: bool) {
        if let S::Let { pattern, value, .. } = &stmt.kind {
            let ast::PatternKind::Name(name) = pattern.kind else {
                panic!("a name")
            };
            let code = self.code(value, None, comp, block);
            let ty = code.expr.ty;
            self.b
                .block_cell(comp, block, name.as_str(), ty, CellKind::Let(code));
            return;
        }
        let view = self.one_view(stmt, comp, block, is_root);
        self.b.view(comp, block, view);
    }

    fn one_view(&mut self, stmt: &ast::Stmt, comp: CompId, block: BlockId, is_root: bool) -> View {
        let span = stmt.span;
        match &stmt.kind {
            S::Expr(e) => self.view_of(e, comp, block, is_root),
            S::For {
                pattern,
                iter,
                key,
                body,
            } => {
                let inner = self.b.block(comp, block);
                let (iter, range, ty) = match &iter.kind {
                    E::Range {
                        exclusive,
                        start,
                        end,
                    } => {
                        let start = self.code(start, Some(T::INT), comp, block).expr;
                        let end = self.code(end, Some(T::INT), comp, block).expr;
                        let ty = self.b.tuple(&[T::INT, T::INT]);
                        let both = make(ExprKind::Tuple(vec![start, end]), ty);
                        (Code::constant(both), Some(*exclusive), T::INT)
                    }
                    _ => {
                        let list = self.code(iter, None, comp, block);
                        let (Ty::List(item) | Ty::Set(item)) = *self.base(list.expr.ty) else {
                            panic!("a list")
                        };
                        (list, None, item)
                    }
                };
                let ast::PatternKind::Name(name) = pattern.kind else {
                    panic!("a name")
                };
                let cell = self
                    .b
                    .block_cell(comp, inner, name.as_str(), ty, CellKind::Item);
                let key = key.as_ref().map(|k| self.code(k, None, comp, inner));
                self.views(body, comp, inner, false);
                View::For {
                    iter,
                    range,
                    pattern: Pattern::Bind(PatternVar::Cell(cell)),
                    key,
                    body: inner,
                    span,
                }
            }
            other => panic!("not a view: {other:?}"),
        }
    }

    fn view_of(&mut self, e: &ast::Expr, comp: CompId, block: BlockId, is_root: bool) -> View {
        let span = e.span;
        match &e.kind {
            E::If(both) => {
                let then = self.b.block(comp, block);
                let mut env = Env::in_block(comp, then);
                env.binds = Some(then);
                let cond = self.condition(&both.cond, &mut env);
                self.views(&both.then, comp, then, is_root);
                let or_else = both.or_else.as_ref().map(|views| {
                    let inner = self.b.block(comp, block);
                    self.views(views, comp, inner, is_root);
                    inner
                });
                View::If {
                    cond: env.finish(cond),
                    then,
                    or_else,
                    span,
                }
            }
            E::Match(m) => {
                let value = self.code(&m.value, None, comp, block);
                let ty = value.expr.ty;
                let mut arms = Vec::new();
                for arm in &m.arms {
                    let body = self.b.block(comp, block);
                    let mut env = Env::in_block(comp, body);
                    env.binds = Some(body);
                    let pattern = self.pattern(&arm.pattern, ty, &mut env);
                    let guard = arm.guard.as_ref();
                    let guard = guard.map(|g| self.code(g, Some(T::BOOL), comp, body));
                    self.views(&arm.body, comp, body, is_root);
                    arms.push(ViewArm {
                        pattern,
                        guard,
                        body,
                    });
                }
                View::Match { value, arms, span }
            }
            E::Call(call) => self.called(call, comp, block, is_root, span),
            E::Name(name) if self.is_view_name(*name) => {
                let call = ast::Call {
                    callee: e.clone(),
                    type_args: Vec::new(),
                    args: None,
                    args_span: None,
                    children: None,
                };
                self.called(&call, comp, block, is_root, span)
            }
            _ => {
                let value = self.code(e, Some(T::VIEW), comp, block);
                View::Slot { value, span }
            }
        }
    }

    fn is_view_name(&self, name: Symbol) -> bool {
        NodeKind::from_name(name.as_str()).is_some() || self.comps.contains_key(&name)
    }

    fn called(
        &mut self,
        call: &ast::Call,
        comp: CompId,
        block: BlockId,
        is_root: bool,
        span: Span,
    ) -> View {
        let E::Name(name) = call.callee.kind else {
            panic!("a view")
        };
        let mut env = Env::in_block(comp, block);
        if self.comps.contains_key(&name) {
            let usage = self.usage(call, name, &mut env, span);
            return View::Comp(Box::new(usage));
        }
        let kind = NodeKind::from_name(name.as_str());
        let Some(kind) = kind else {
            let e = ast::Expr {
                span,
                kind: E::Call(Box::new(call.clone())),
            };
            let value = self.code(&e, Some(T::VIEW), comp, block);
            return View::Slot { value, span };
        };
        let mut extras = Extras::default();
        for arg in call.args.as_deref().unwrap_or_default() {
            self.extra(arg, Some(kind), None, &env, &mut extras);
        }
        let mut children = Vec::new();
        for stmt in call.children.iter().flat_map(|c| &c.stmts) {
            if matches!(stmt.kind, S::Let { .. }) {
                self.view(stmt, comp, block, false);
                continue;
            }
            children.push(self.one_view(stmt, comp, block, false));
        }
        View::Node(Box::new(Node {
            kind,
            comp: None,
            attrs: extras.attrs,
            rules: extras.rules,
            handlers: extras.handlers,
            gestures: Vec::new(),
            is_root,
            children,
            span,
        }))
    }

    /// A call of a component.
    pub(super) fn usage(
        &mut self,
        call: &ast::Call,
        name: Symbol,
        env: &mut Env,
        span: Span,
    ) -> CompUse {
        let used = self.comps[&name];
        let (comp, block) = env.comp.expect("a component");
        let cells: Vec<_> = self.b.program.comps[used]
            .props
            .iter()
            .map(|p| p.cell)
            .collect();
        let named: Vec<_> = cells
            .iter()
            .map(|c| {
                let cell = &self.b.program.comps[used].cells[*c];
                (*c, cell.name, cell.ty)
            })
            .collect();
        let mut props = Vec::new();
        let mut extras = Extras::default();
        let mut free = named.iter();
        for arg in call.args.as_deref().unwrap_or_default() {
            let prop = match &arg.kind {
                ast::ArgKind::Value {
                    name: Some(name), ..
                } => named.iter().find(|(_, n, _)| *n == name.name),
                ast::ArgKind::Value { name: None, .. } => free.next(),
                _ => None,
            };
            match prop {
                Some((cell, _, ty)) => {
                    let code = self.code(value_of(arg), Some(*ty), comp, block);
                    props.push((*cell, code));
                }
                None => self.extra(arg, None, Some(used), env, &mut extras),
            }
        }
        if let Some(children) = &call.children {
            let inner = self.b.block(comp, block);
            self.views(children, comp, inner, false);
            let slot = named.iter().find(|(_, n, _)| *n == "children");
            let slot = slot.expect("a component with `children`").0;
            let value = at(ExprKind::ViewBlock(inner), T::VIEW, span);
            props.push((slot, Code::constant(value)));
        }
        CompUse {
            comp: used,
            type_args: Vec::new(),
            props,
            handlers: extras.own_handlers,
            outer: extras.attrs,
            outer_rules: extras.rules,
            outer_handlers: extras.handlers,
            outer_gestures: Vec::new(),
            span,
        }
    }

    fn extra(
        &mut self,
        arg: &ast::Arg,
        kind: Option<NodeKind>,
        used: Option<CompId>,
        env: &Env,
        out: &mut Extras,
    ) {
        let (comp, block) = env.comp.expect("a component");
        match &arg.kind {
            ast::ArgKind::Value { name, value, .. } => {
                let name = match name {
                    Some(name) => name.name.to_string(),
                    None => match kind.expect("a name") {
                        NodeKind::Text => "text".into(),
                        NodeKind::Image => "source".into(),
                        NodeKind::Span => "text".into(),
                        NodeKind::Icon => "data".into(),
                        kind => panic!("what is this for {kind:?}?"),
                    },
                };
                self.attribute(&name, value, comp, block, &mut out.attrs);
            }
            ast::ArgKind::On(handler) => {
                let mut env = Env::in_block(comp, block);
                let events = used.map(|c| &self.b.program.comps[c].events);
                let known = events
                    .and_then(|all| all.iter().find(|e| e.name == handler.event.name))
                    .map(|e| e.params.clone());
                for (i, param) in handler.params.iter().enumerate() {
                    // Of the scene's events only those that give a string are used with a name.
                    let ty = known.as_ref().map_or(T::STR, |params| params[i].1);
                    env.local(param.name.name, ty, false);
                }
                let body = self.block(&handler.body, None, &mut env, true);
                let func = self.b.func("on", &[], T::VOID, |_| body);
                let f = &mut self.b.program.funcs[func];
                f.locals = env.locals;
                f.params = handler.params.len() as u32;
                f.owner = Some((comp, block));
                let events = used.map(|c| &self.b.program.comps[c].events);
                let own =
                    events.and_then(|all| all.iter().position(|e| e.name == handler.event.name));
                let (event, list) = match own {
                    Some(index) => (HandlerEvent::Comp(index as u32), &mut out.own_handlers),
                    None => {
                        let event = EventId::from_name(handler.event.name.as_str());
                        let event = HandlerEvent::Scene(event.expect("an event"));
                        (event, &mut out.handlers)
                    }
                };
                list.push(Handler {
                    event,
                    func,
                    span: handler.span,
                });
            }
            ast::ArgKind::When(cond, styles) => {
                let cond = self.style_cond(cond, comp, block);
                let mut attrs = Vec::new();
                for style in styles {
                    let ast::StyleKind::Set { name, value, .. } = &style.kind else {
                        panic!("`set`")
                    };
                    self.attribute(name.name.as_str(), value, comp, block, &mut attrs);
                }
                out.rules.push(Rule { cond, attrs });
            }
            ast::ArgKind::Use(_) => panic!("`use` isn't supported"),
        }
    }

    fn style_cond(&mut self, e: &ast::Expr, comp: CompId, block: BlockId) -> StyleCond {
        use ast::BinaryOp as B;
        match &e.kind {
            E::Paren(inner) => return self.style_cond(inner, comp, block),
            E::Name(name) => {
                if let Some(what) = Interaction::from_name(name.as_str()) {
                    return StyleCond::Interaction(what);
                }
                match name.as_str() {
                    "dark" => return StyleCond::Dark,
                    "reduced_motion" => return StyleCond::ReducedMotion,
                    "can_hover" => return StyleCond::CanHover,
                    _ => {}
                }
            }
            E::Unary(ast::UnaryOp::Not, inner) => {
                return StyleCond::Not(Box::new(self.style_cond(inner, comp, block)));
            }
            E::Binary(op @ (B::And | B::Or), a, b) => {
                let both = vec![
                    self.style_cond(a, comp, block),
                    self.style_cond(b, comp, block),
                ];
                return match op {
                    B::And => StyleCond::All(both),
                    _ => StyleCond::Any(both),
                };
            }
            E::Binary(op @ (B::Lt | B::Ge), a, b) => {
                if let E::Member { object, name, .. } = &a.kind
                    && name.name == "width"
                    && let E::Number(ast::Number {
                        value: ast::NumberValue::Int(v),
                        ..
                    }) = b.kind
                {
                    let v = Some(v as f64);
                    let (from, below) = if *op == B::Lt { (None, v) } else { (v, None) };
                    if matches!(object.kind, E::SelfValue) {
                        return StyleCond::SelfWidth(from, below);
                    }
                    return StyleCond::WindowWidth(from, below);
                }
            }
            _ => {}
        }
        StyleCond::Code(self.code(e, Some(T::BOOL), comp, block))
    }

    /// An argument of a view, as the properties that it stands for.
    fn attribute(
        &mut self,
        name: &str,
        value: &ast::Expr,
        comp: CompId,
        block: BlockId,
        out: &mut Vec<Attr>,
    ) {
        use PropId as P;
        if let "offset_x" | "offset_y" = name {
            let (length, part) = match name {
                "offset_x" => (P::OffsetX, P::OffsetXPart),
                _ => (P::OffsetY, P::OffsetYPart),
            };
            let positive = match &value.kind {
                E::Unary(_, inner) => inner,
                _ => value,
            };
            let set: Vec<(PropId, &ast::Expr)> = match &positive.kind {
                E::Number(ast::Number {
                    unit: Some(ast::Unit::Percent),
                    ..
                }) => vec![(part, value)],
                // `Offset(4px, 100%)`
                E::Call(call) => {
                    let args = call.args.iter().flatten().map(|arg| match &arg.kind {
                        ast::ArgKind::Value { value, .. } => value,
                        other => panic!("an `Offset` with {other:?}"),
                    });
                    [length, part].into_iter().zip(args).collect()
                }
                _ => vec![(length, value)],
            };
            for (prop, value) in set {
                let value = self.value_for(prop, value, comp, block);
                out.push(Attr { prop, value });
            }
            return;
        }
        let props: &[PropId] = match name {
            "pad" => &[P::PadTop, P::PadEnd, P::PadBottom, P::PadStart],
            "pad_x" => &[P::PadStart, P::PadEnd],
            "pad_y" => &[P::PadTop, P::PadBottom],
            "size" => &[P::Width, P::Height],
            "radius" => &[
                P::RadiusTopStart,
                P::RadiusTopEnd,
                P::RadiusBottomEnd,
                P::RadiusBottomStart,
            ],
            "border_width" => &[P::BorderTop, P::BorderEnd, P::BorderBottom, P::BorderStart],
            "border" => {
                self.attribute("border_width", &one_px(value.span), comp, block, out);
                &P::BORDER_COLORS
            }
            "border_x" => {
                for side in ["border_start", "border_end"] {
                    self.attribute(side, value, comp, block, out);
                }
                return;
            }
            "border_y" => {
                for side in ["border_top", "border_bottom"] {
                    self.attribute(side, value, comp, block, out);
                }
                return;
            }
            "border_top" | "border_bottom" | "border_start" | "border_end" => {
                let side = format!("{name}_width");
                self.attribute(&side, &one_px(value.span), comp, block, out);
                match name {
                    "border_top" => &[P::BorderTopColor],
                    "border_start" => &[P::BorderStartColor],
                    "border_end" => &[P::BorderEndColor],
                    _ => &[P::BorderBottomColor],
                }
            }
            _ => {
                let prop = PropId::from_name(name);
                &[prop.unwrap_or_else(|| panic!("no property {name}"))]
            }
        };
        // A limit that isn't a length is written down twice, as the checker does it: the number is none, and another property has the value.
        let is_length = !matches!(
            value.kind,
            E::Implied(_)
                | E::Number(ast::Number {
                    unit: Some(ast::Unit::Percent),
                    ..
                })
        );
        let size = match props {
            [P::MinWidth] => Some(P::MinWidthSize),
            [P::MaxWidth] => Some(P::MaxWidthSize),
            [P::MinHeight] => Some(P::MinHeightSize),
            [P::MaxHeight] => Some(P::MaxHeightSize),
            _ => None,
        };
        if let (Some(size), false) = (size, is_length) {
            let none = ExprKind::Const(Const::Float(f64::NAN));
            out.push(Attr::constant(props[0], at(none, T::PX, value.span)));
            let value = self.value_for(size, value, comp, block);
            out.push(Attr { prop: size, value });
            return;
        }
        for prop in props {
            let value = self.value_for(*prop, value, comp, block);
            out.push(Attr { prop: *prop, value });
        }
    }

    fn value_for(&mut self, prop: PropId, value: &ast::Expr, comp: CompId, block: BlockId) -> Code {
        let known = |name: &str| self.types.get(&Symbol::new(name)).copied();
        let want = match prop.kind() {
            ValueKind::Color => Some(T::COLOR),
            ValueKind::Extent => known("Extent"),
            ValueKind::Str => Some(T::STR),
            ValueKind::Font => known("Font"),
            ValueKind::Paint => known("Paint"),
            ValueKind::Shadow => known("Shadow"),
            ValueKind::Motion => known("Motion"),
            ValueKind::Transition => known("Transition"),
            ValueKind::Tracks => known("Tracks"),
            ValueKind::Icon => known("IconData"),
            ValueKind::Loop => known("Loop"),
            ValueKind::Enum if prop == PropId::Theme => {
                let theme = self.opaque(Symbol::new("Theme"));
                Some(self.b.optional(theme))
            }
            ValueKind::Enum => known(match prop {
                PropId::Align | PropId::AlignSelf | PropId::TransformOrigin => "Align",
                PropId::Justify => "Justify",
                PropId::Axis | PropId::FocusGroup => "Axis",
                PropId::Sticky => "Sticky",
                PropId::Overflow => "Overflow",
                PropId::TextAlign => "TextAlign",
                PropId::Wrap => "TextWrap",
                PropId::TextDirection => "TextDirection",
                PropId::BorderTopStyle
                | PropId::BorderEndStyle
                | PropId::BorderBottomStyle
                | PropId::BorderStartStyle => "LineStyle",
                PropId::Cursor => "Cursor",
                PropId::Blend => "Blend",
                PropId::Fit => "Fit",
                PropId::Anchor => "Anchor",
                PropId::Role => "Role",
                PropId::Checked | PropId::Expanded => "Tristate",
                PropId::Live => "Live",
                PropId::Input => "InputKind",
                _ => panic!("the type of {prop:?}"),
            }),
            ValueKind::Bool => Some(T::BOOL),
            ValueKind::I32 => Some(T::INT),
            ValueKind::F32 | ValueKind::Image | ValueKind::Numbers => None,
        };
        let mut env = Env::in_block(comp, block);
        // An optional leaves the property out if it is `none`.
        let mut e = match &value.kind {
            E::Name(name) => {
                let cell = self.cell(*name, &env);
                let ty = cell.map(|c| self.cell_ty(comp, c));
                let is_optional = ty.is_some_and(|ty| matches!(self.base(ty), Ty::Optional(_)));
                self.expr(value, want.filter(|_| !is_optional), &mut env)
            }
            // `ColumnSpan.all`
            E::Implied(all) if prop == PropId::ColumnSpan && all.name == "all" => {
                let all = Const::Int(i32::MAX.into());
                at(ExprKind::Const(all), T::INT, value.span)
            }
            _ => self.expr(value, want, &mut env),
        };
        if prop.kind() == ValueKind::F32 {
            e = self.weight(e);
            assert!(
                self.is_number(e.ty) || matches!(self.base(e.ty), Ty::Optional(_)),
                "{prop:?} is a number"
            );
        }
        env.finish(e)
    }
}

fn one_px(span: Span) -> ast::Expr {
    ast::Expr {
        span,
        kind: E::Number(ast::Number {
            value: ast::NumberValue::Int(1),
            unit: Some(ast::Unit::Px),
        }),
    }
}
