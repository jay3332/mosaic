//! Views.

use mosaic_abi::{NodeKind, PropId, Role, ValueKind};
use mosaic_base::Symbol;
use mosaic_ir::builder::{boolean, make, string};
use mosaic_ir::{
    Attr, BinaryOp, BlockId, CellId, CellKind, Code, CompId, CompKind, CompUse, Const, Conversion,
    ExprKind, Node, Pattern, PatternVar, Provided, Rule, StyleCond, Ty, TyId, TypeTable as T, View,
    ViewArm,
};
use mosaic_syntax::ast::{self, ArgKind, StmtKind};

use super::expr::Bind;
use super::lower::{Env, Lower};

/// What stands between the parentheses of a view.
#[derive(Default)]
struct Args<'a> {
    values: Vec<(Option<Symbol>, &'a ast::Expr)>,
    handlers: Vec<&'a ast::Handler>,
    gestures: Vec<&'a ast::Use>,
    rules: Vec<(&'a ast::Expr, &'a [ast::Style])>,
}

fn sorted(args: Option<&Vec<ast::Arg>>) -> Args<'_> {
    let mut sorted = Args::default();
    for arg in args.into_iter().flatten() {
        match &arg.kind {
            ArgKind::Value { name, value, .. } => {
                sorted.values.push((name.map(|name| name.name), value))
            }
            ArgKind::On(handler) => sorted.handlers.push(handler),
            ArgKind::Use(gesture) => sorted.gestures.push(gesture),
            ArgKind::When(cond, rules) => sorted.rules.push((cond, rules)),
        }
    }
    sorted
}

impl Lower {
    pub fn views(&mut self, env: &Env, stmts: &[ast::Stmt]) -> Vec<View> {
        let mut env = env.clone();
        stmts
            .iter()
            .filter_map(|stmt| self.view(&mut env, stmt))
            .collect()
    }

    /// Views in a block of their own.
    pub fn view_block(
        &mut self,
        env: &Env,
        stmts: &[ast::Stmt],
        names: &[(Symbol, CellId)],
        block: BlockId,
    ) {
        let mut env = env.clone();
        env.block = block;
        env.names.extend(names);
        let views = self.views(&env, stmts);
        self.comp(env.comp.expect("views belong to a component"))
            .blocks[block]
            .views = views;
    }

    fn new_block(&mut self, env: &Env) -> BlockId {
        self.b
            .block(env.comp.expect("views belong to a component"), env.block)
    }

    fn view(&mut self, env: &mut Env, stmt: &ast::Stmt) -> Option<View> {
        let span = stmt.span;
        let comp = env.comp.expect("views belong to a component");
        Some(match &stmt.kind {
            StmtKind::Expr(e) => match &e.kind {
                ast::ExprKind::Str(_) => {
                    let text = self.code(env, e, Some(T::STR));
                    node(
                        NodeKind::Text,
                        vec![Attr {
                            prop: PropId::Text,
                            value: text,
                        }],
                    )
                }
                ast::ExprKind::If(cond) => self.view_if(env, cond, span),
                ast::ExprKind::Match(matching) => {
                    let value = self.code(env, &matching.value, None);
                    let arms = matching.arms.iter().map(|arm| {
                        let body = self.new_block(env);
                        let mut bind = Bind::Cells(comp, body, Vec::new());
                        let pattern = self.pattern(&arm.pattern, value.expr.ty, &mut bind);
                        let names = bind.names();
                        let mut inner = env.clone();
                        inner.names.extend(&names);
                        let guard = arm
                            .guard
                            .as_ref()
                            .map(|guard| self.code(&mut inner, guard, Some(T::BOOL)));
                        self.view_block(env, &arm.body.stmts, &names, body);
                        ViewArm {
                            pattern,
                            guard,
                            body,
                        }
                    });
                    let arms = arms.collect();
                    View::Match { value, arms, span }
                }
                ast::ExprKind::Call(call) if self.names_view(call) => self.view_call(env, call),
                _ => {
                    let value = self.code(env, e, None);
                    let value = match value.expr.ty {
                        T::STR => Code {
                            expr: make(
                                ExprKind::Convert(Conversion::TextView, Box::new(value.expr)),
                                T::VIEW,
                            ),
                            ..value
                        },
                        _ => value,
                    };
                    View::Slot { value, span }
                }
            },
            StmtKind::For {
                pattern,
                iter,
                key,
                body,
            } => {
                let block = self.new_block(env);
                let (iter, range, item) = match &iter.kind {
                    ast::ExprKind::Range {
                        exclusive,
                        start,
                        end,
                    } => {
                        let mut inner = Env::new(env.comp, T::VOID);
                        inner.names.clone_from(&env.names);
                        let start = self.expr(&mut inner, start, None);
                        let of = start.ty;
                        let ends = vec![start, self.expr(&mut inner, end, Some(of))];
                        let ty = self.b.tuple(&[of, of]);
                        (
                            Code {
                                locals: inner.locals,
                                ..Code::constant(make(ExprKind::Tuple(ends), ty))
                            },
                            Some(*exclusive),
                            of,
                        )
                    }
                    _ => {
                        let iter = self.code(env, iter, None);
                        let Ty::List(item) = *self.b.program.types.get(iter.expr.ty) else {
                            panic!("a `for` goes through a list")
                        };
                        (iter, None, item)
                    }
                };
                let mut bind = Bind::Cells(comp, block, Vec::new());
                let pattern = self.pattern(pattern, item, &mut bind);
                let names = bind.names();
                for (_, cell) in &names {
                    self.comp(comp).cells[*cell].kind = CellKind::Item;
                }
                let mut inner = env.clone();
                inner.names.extend(&names);
                inner.block = block;
                let key = key.as_ref().map(|key| self.code(&mut inner, key, None));
                self.view_block(env, &body.stmts, &names, block);
                View::For {
                    iter,
                    range,
                    pattern,
                    key,
                    body: block,
                    span,
                }
            }
            StmtKind::Provide { name, value, body } => {
                let name = name.parts[0].name;
                let block = self.new_block(env);
                self.view_block(env, &body.stmts, &[], block);
                if let Some(context) = self.contexts.get(&name).copied() {
                    let ty = self.b.program.contexts[context].ty;
                    View::ProvideContext {
                        context,
                        value: self.code(env, value, Some(ty)),
                        body: block,
                    }
                } else {
                    let ast::ExprKind::Call(call) = &value.kind else {
                        panic!("a call makes a service")
                    };
                    let ast::ExprKind::Name(implementation) = call.callee.kind else {
                        panic!("a call makes a service")
                    };
                    let used = self.usage(
                        env,
                        self.comps[&implementation],
                        &sorted(call.args.as_ref()),
                        None,
                    );
                    View::ProvideService {
                        service: self.services[&name],
                        value: Provided {
                            comp: used.comp,
                            props: used.props,
                        },
                        body: block,
                    }
                }
            }
            StmtKind::Let {
                pattern, ty, value, ..
            } => {
                let ast::PatternKind::Name(name) = pattern.kind else {
                    panic!("a name")
                };
                let ty = ty.as_ref().map(|ty| self.ty(ty));
                let value = self.code(env, value, ty);
                let cell = self.b.block_cell(
                    comp,
                    env.block,
                    name.as_str(),
                    value.expr.ty,
                    CellKind::Let(value),
                );
                env.names.push((name, cell));
                return None;
            }
            other => panic!("not a view: {other:?}"),
        })
    }

    fn view_if(&mut self, env: &Env, e: &ast::If, span: mosaic_base::Span) -> View {
        let comp = env.comp.expect("views belong to a component");
        let then = self.new_block(env);
        let (cond, names) = match &e.cond.parts[..] {
            [ast::ConditionPart::Expr(cond)] => {
                (self.code(&mut env.clone(), cond, Some(T::BOOL)), Vec::new())
            }
            [ast::ConditionPart::Let(pattern, value)] => {
                let value = self.code(&mut env.clone(), value, None);
                let mut bind = Bind::Cells(comp, then, Vec::new());
                let pattern = self.unwrapping(pattern, value.expr.ty, &mut bind);
                let expr = make(
                    ExprKind::Is(Box::new(value.expr), Box::new(pattern)),
                    T::BOOL,
                );
                (Code { expr, ..value }, bind.names())
            }
            _ => panic!("one condition"),
        };
        self.view_block(env, &e.then.stmts, &names, then);
        let or_else = e.or_else.as_ref().map(|block| {
            let id = self.new_block(env);
            self.view_block(env, &block.stmts, &[], id);
            id
        });
        View::If {
            cond,
            then,
            or_else,
            span,
        }
    }

    fn names_view(&self, call: &ast::Call) -> bool {
        let ast::ExprKind::Name(name) = call.callee.kind else {
            return false;
        };
        matches!(name.as_str(), "Button" | "Router")
            || NodeKind::from_name(name.as_str()).is_some()
            || self.comps.contains_key(&name)
    }

    fn view_call(&mut self, env: &Env, call: &ast::Call) -> View {
        let mut view = self.view_of_call(env, call);
        match &mut view {
            View::Node(node) => node.span = call.callee.span,
            View::Comp(usage) => usage.span = call.callee.span,
            _ => {}
        }
        view
    }

    fn view_of_call(&mut self, env: &Env, call: &ast::Call) -> View {
        let ast::ExprKind::Name(name) = call.callee.kind else {
            unreachable!()
        };
        let args = sorted(call.args.as_ref());
        if name.as_str() == "Router" {
            let comp = self.router();
            return View::Comp(Box::new(self.usage(env, comp, &args, None)));
        }
        let comp = self.comps.get(&name).copied();
        let kind = match comp.map(|comp| &self.comp(comp).kind) {
            Some(CompKind::Layout(_)) => NodeKind::Custom,
            Some(CompKind::Draw(_)) => NodeKind::Canvas,
            Some(_) => {
                return View::Comp(Box::new(self.usage(
                    env,
                    comp.expect("it is there"),
                    &args,
                    call.children.as_ref(),
                )));
            }
            None => NodeKind::from_name(name.as_str()).unwrap_or(NodeKind::Box),
        };
        let mut attrs = Vec::new();
        if let Some(comp) = comp {
            // Arguments that aren't parameters are for the node.
            let mut used = self.usage(env, comp, &args, None);
            let children = call
                .children
                .as_ref()
                .map_or_else(Vec::new, |block| self.views(env, &block.stmts));
            let mut view = node(kind, std::mem::take(&mut used.outer));
            let View::Node(node) = &mut view else {
                unreachable!()
            };
            (node.handlers, node.gestures) = (
                std::mem::take(&mut used.outer_handlers),
                std::mem::take(&mut used.outer_gestures),
            );
            (node.rules, node.children, node.comp) = (
                std::mem::take(&mut used.outer_rules),
                children,
                Some(Box::new(used)),
            );
            return view;
        }
        if name.as_str() == "Button" {
            let role = make(
                ExprKind::Variant(Role::Button as u32, vec![]),
                self.named("Role"),
            );
            attrs.push(Attr::constant(PropId::Role, role));
            attrs.push(Attr::constant(PropId::Focusable, boolean(true)));
        }
        for (name, value) in &args.values {
            let name = match name {
                None => "text",
                Some(name) => name.as_str(),
            };
            attrs.extend(self.attrs(env, name, value));
        }
        let mut view = node(kind, attrs);
        let children = call
            .children
            .as_ref()
            .map_or_else(Vec::new, |block| self.views(env, &block.stmts));
        let View::Node(node) = &mut view else {
            unreachable!()
        };
        node.children = children;
        node.handlers = args
            .handlers
            .iter()
            .map(|handler| match handler.event.name.as_str() {
                // To the scene, `change` is something that a person can do to a field.
                "change" if node.kind == NodeKind::Scroll => {
                    self.handler_of(env, handler, None, "scroll".into())
                }
                _ => self.handler(env, handler, None),
            })
            .collect();
        node.gestures = args
            .gestures
            .iter()
            .map(|gesture| self.gesture(env, gesture))
            .collect();
        node.rules = args
            .rules
            .iter()
            .map(|(cond, rules)| self.rule(env, cond, rules))
            .collect();
        view
    }

    fn gesture(&mut self, env: &Env, gesture: &ast::Use) -> CompUse {
        self.usage(
            env,
            self.comps[&gesture.name.parts[0].name],
            &sorted(gesture.args.as_ref()),
            None,
        )
    }

    fn rule(&mut self, env: &Env, cond: &ast::Expr, rules: &[ast::Style]) -> Rule {
        let native = match cond.kind {
            ast::ExprKind::Name(name) => {
                mosaic_abi::Interaction::from_name(name.as_str()).map(StyleCond::Interaction)
            }
            _ => None,
        };
        let cond = native.unwrap_or_else(|| {
            let code = self.code(&mut env.clone(), cond, Some(T::BOOL));
            // `self.width < 500px`, which the scene can look at by itself, as the checker makes it.
            if let ExprKind::Binary(BinaryOp::Lt, width, most) = &code.expr.kind
                && let ExprKind::Cell(cell) = width.kind
                && let ExprKind::Const(Const::Float(most)) = most.kind
                && let Some(comp) = env.comp
                && matches!(
                    self.b.program.comps[comp].cells[cell].kind,
                    CellKind::SelfWidth
                )
            {
                return StyleCond::SelfWidth(None, Some(most));
            }
            StyleCond::Code(code)
        });
        let attrs = rules.iter().flat_map(|rule| match &rule.kind {
            ast::StyleKind::Set { name, value, .. } => self.attrs(env, name.name.as_str(), value),
            other => panic!("not only a property: {other:?}"),
        });
        let attrs = attrs.collect();
        Rule { cond, attrs }
    }

    /// What an argument with a name sets: some set several properties.
    fn attrs(&mut self, env: &Env, name: &str, value: &ast::Expr) -> Vec<Attr> {
        let props = match name {
            "pad" => vec![
                PropId::PadTop,
                PropId::PadEnd,
                PropId::PadBottom,
                PropId::PadStart,
            ],
            _ => vec![PropId::from_name(name).unwrap_or_else(|| panic!("no property {name}"))],
        };
        props
            .into_iter()
            .map(|prop| self.attr(env, prop, value))
            .collect()
    }

    fn attr(&mut self, env: &Env, prop: PropId, value: &ast::Expr) -> Attr {
        let mut env = env.clone();
        let want = match prop.kind() {
            ValueKind::Extent => {
                if let ast::ExprKind::Number(ast::Number {
                    value,
                    unit: Some(ast::Unit::Percent),
                }) = value.kind
                {
                    let ratio = match value {
                        ast::NumberValue::Int(n) => n as f64 / 100.0,
                        ast::NumberValue::Float(f) => f / 100.0,
                    };
                    let part = make(ExprKind::Const(Const::Float(ratio)), self.named("Ratio"));
                    let extent = self.named("Extent");
                    let case = self.case_number(extent, "part".into());
                    return Attr::constant(prop, make(ExprKind::Variant(case, vec![part]), extent));
                }
                let extent = self.named("Extent");
                if !matches!(value.kind, ast::ExprKind::Implied(_)) {
                    let px = self.named("px");
                    let mut value = self.code(&mut env, value, Some(px));
                    let case = self.case_number(extent, "length".into());
                    value.expr = make(ExprKind::Variant(case, vec![value.expr]), extent);
                    return Attr { prop, value };
                }
                extent
            }
            _ if prop.name() == "theme" => self.named("Theme"),
            ValueKind::F32 if matches!(prop, PropId::Opacity | PropId::Scale) => T::FLOAT,
            ValueKind::F32 => self.named("px"),
            ValueKind::Bool => T::BOOL,
            ValueKind::Str => T::STR,
            ValueKind::Color | ValueKind::Paint => T::COLOR,
            ValueKind::I32 => T::INT,
            // `align: Align`, `text_align: TextAlign`
            ValueKind::Enum => {
                let words = prop
                    .name()
                    .split('_')
                    .map(|word| word[..1].to_uppercase() + &word[1..]);
                self.named(&words.collect::<String>())
            }
            other => panic!("{prop:?} is a {other:?}"),
        };
        Attr {
            prop,
            value: self.code(&mut env, value, Some(want)),
        }
    }

    fn usage(
        &mut self,
        env: &Env,
        comp: CompId,
        args: &Args<'_>,
        children: Option<&ast::Block>,
    ) -> CompUse {
        let mut props = Vec::new();
        let mut outer = Vec::new();
        let mut given = 0;
        for (name, value) in &args.values {
            let own = match name {
                None => {
                    given += 1;
                    Some(self.infos[comp].props[given - 1].1)
                }
                Some(name) => self.infos[comp]
                    .props
                    .iter()
                    .find(|(prop, _)| prop == name)
                    .map(|(_, cell)| *cell),
            };
            match own {
                Some(cell) => {
                    let ty = self.comp(comp).cells[cell].ty;
                    props.push((cell, self.code(&mut env.clone(), value, Some(ty))));
                }
                None => {
                    let name = name.expect("a name");
                    outer.extend(self.attrs(env, name.as_str(), value));
                }
            }
        }
        if let Some(children) = children {
            let cell = self.infos[comp].cells[&Symbol::from("children")];
            let block = self.new_block(env);
            self.view_block(env, &children.stmts, &[], block);
            props.push((
                cell,
                Code::constant(make(ExprKind::ViewBlock(block), T::VIEW)),
            ));
        }
        for prop in self.comp(comp).props.clone() {
            if props.iter().any(|(cell, _)| *cell == prop.cell) {
                continue;
            }
            if let Some(default) = prop.default {
                props.push((prop.cell, default));
            } else if self.comp(comp).cells[prop.cell].ty == T::VIEW {
                let block = self.new_block(env);
                props.push((
                    prop.cell,
                    Code::constant(make(ExprKind::ViewBlock(block), T::VIEW)),
                ));
            }
        }
        let is_own = |lower: &mut Self, handler: &&&ast::Handler| {
            lower
                .comp(comp)
                .events
                .iter()
                .any(|event| event.name == handler.event.name)
        };
        let mut handlers = Vec::new();
        let mut outer_handlers = Vec::new();
        for handler in &args.handlers {
            if is_own(self, &handler) {
                handlers.push(self.handler(env, handler, Some(comp)));
            } else {
                outer_handlers.push(self.handler(env, handler, None));
            }
        }
        CompUse {
            comp,
            type_args: Vec::new(),
            props,
            handlers,
            outer,
            outer_rules: args
                .rules
                .iter()
                .map(|(cond, rules)| self.rule(env, cond, rules))
                .collect(),
            outer_handlers,
            outer_gestures: args
                .gestures
                .iter()
                .map(|gesture| self.gesture(env, gesture))
                .collect(),
            span: Default::default(),
        }
    }

    /// A pattern for the condition of an `if let`, where a name stands for what is in an optional.
    pub fn unwrapping(&mut self, pattern: &ast::Pattern, ty: TyId, bind: &mut Bind<'_>) -> Pattern {
        match (&pattern.kind, self.b.program.types.get(ty)) {
            (ast::PatternKind::Name(name), Ty::Optional(inner)) => {
                let inner = *inner;
                let var: PatternVar = self.bind(*name, inner, bind);
                Pattern::Some(Box::new(Pattern::Bind(var)))
            }
            _ => self.pattern(pattern, ty, bind),
        }
    }
}

fn node(kind: NodeKind, attrs: Vec<Attr>) -> View {
    View::Node(Box::new(Node {
        kind,
        comp: None,
        attrs,
        rules: Vec::new(),
        handlers: Vec::new(),
        gestures: Vec::new(),
        is_root: false,
        children: Vec::new(),
        span: Default::default(),
    }))
}

/// Text for messages.
pub fn text(value: &str) -> mosaic_ir::Expr {
    string(value)
}
