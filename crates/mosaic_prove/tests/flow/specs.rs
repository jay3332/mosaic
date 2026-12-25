//! The statements of a `spec` about states and transitions.

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::builder::make;
use mosaic_ir::{
    BinaryOp, CellKind, Code, CompId, Const, Expr, ExprKind, FuncBody, FuncId, Local, LocalId,
    Pattern, Program, Quantifier, Spec, Ty, TyId, TypeTable as T, UnaryOp,
};
use mosaic_syntax::ast::{self, ItemKind, MemberKind, SpecClauseKind};

/// A component by name.
pub fn comp(program: &Program, name: &str) -> CompId {
    let mut comps = program.comps.iter_enumerated();
    let found = comps.find(|(_, comp)| comp.name == name);
    found.unwrap_or_else(|| panic!("no component {name}")).0
}

/// Adds the `spec`s of all components to a program that was compiled without them.
pub fn add(program: &mut Program, module: &ast::Module) {
    for item in &module.items {
        let ItemKind::Component(component) = &item.kind else {
            continue;
        };
        let comp = comp(program, component.name.name.as_str());
        for member in &component.members {
            let MemberKind::Spec(spec) = &member.kind else {
                continue;
            };
            let mut made = Spec {
                givens: Vec::new(),
                asserts: Vec::new(),
                budgets: Vec::new(),
                span: spec.span,
            };
            for clause in &spec.clauses {
                let mut lower = Lower {
                    program,
                    module,
                    comp,
                    locals: IndexVec::new(),
                    names: Vec::new(),
                };
                match &clause.kind {
                    SpecClauseKind::Given(e) => made.givens.push(lower.code(e)),
                    SpecClauseKind::Assert(e) => made.asserts.push(lower.code(e)),
                    SpecClauseKind::Budget(..) => {}
                }
            }
            program.comps[comp].specs.push(made);
        }
    }
}

struct Lower<'a> {
    program: &'a mut Program,
    module: &'a ast::Module,
    comp: CompId,
    locals: IndexVec<LocalId, Local>,
    names: Vec<(Symbol, LocalId)>,
}

impl Lower<'_> {
    fn code(&mut self, e: &ast::Expr) -> Code {
        let expr = self.expr(e, Some(T::BOOL));
        Code {
            locals: std::mem::take(&mut self.locals),
            expr,
            deps: Default::default(),
            needs_size: false,
        }
    }

    fn local(&mut self, name: Symbol, ty: TyId) -> LocalId {
        let id = self.locals.push(Local {
            name,
            ty,
            mutable: false,
            span: Span::default(),
        });
        self.names.push((name, id));
        id
    }

    fn expr(&mut self, e: &ast::Expr, want: Option<TyId>) -> Expr {
        let (kind, ty) = self.kind(e, want);
        let mut made = make(kind, ty);
        made.span = e.span;
        made
    }

    fn kind(&mut self, e: &ast::Expr, want: Option<TyId>) -> (ExprKind, TyId) {
        use ast::ExprKind as E;
        match &e.kind {
            E::Bool(value) => (ExprKind::Const(Const::Bool(*value)), T::BOOL),
            E::Number(n) => match n.value {
                ast::NumberValue::Int(value) if want.is_none_or(|ty| ty == T::INT) => {
                    (ExprKind::Const(Const::Int(value.into())), T::INT)
                }
                ast::NumberValue::Int(value) => (
                    ExprKind::Const(Const::Float(value as f64)),
                    want.expect("it isn't none"),
                ),
                ast::NumberValue::Float(value) => {
                    let ty = want.unwrap_or(T::FLOAT);
                    (ExprKind::Const(Const::Float(value)), ty)
                }
            },
            E::Str(parts) => match &parts[..] {
                [] => (ExprKind::Const(Const::Str("".into())), T::STR),
                [ast::StrPart::Text(text)] => {
                    (ExprKind::Const(Const::Str(text.as_str().into())), T::STR)
                }
                other => panic!("not known here: {other:?}"),
            },
            E::None => (ExprKind::None, want.expect("a type for `none`")),
            E::Name(name) => self.name(*name, e.span),
            E::Paren(inner) => self.kind(inner, want),
            E::Unary(ast::UnaryOp::Not, inner) => {
                let inner = self.expr(inner, Some(T::BOOL));
                (ExprKind::Unary(UnaryOp::Not, Box::new(inner)), T::BOOL)
            }
            E::Binary(op, a, b) => self.binary(*op, a, b),
            E::Block(block) => match &block.stmts[..] {
                [
                    ast::Stmt {
                        kind: ast::StmtKind::Expr(value),
                        ..
                    },
                ] => self.kind(value, want),
                other => panic!("not known here: {other:?}"),
            },
            E::Implied(name) => {
                let ty = want.expect("a type for the case");
                let case = self.case(ty, name.name);
                (ExprKind::Variant(case, Vec::new()), ty)
            }
            E::Is(value, pattern) => {
                let value = self.expr(value, None);
                let is_state = matches!(self.program.types.get(value.ty), Ty::StateRef(_));
                if is_state {
                    return (self.state_is(value, pattern), T::BOOL);
                }
                let pattern = self.pattern(pattern, value.ty);
                (ExprKind::Is(Box::new(value), Box::new(pattern)), T::BOOL)
            }
            E::Member { object, name, .. } => self.member(object, name.name),
            E::Call(call) => self.call(call),
            E::Quantifier(q) => {
                let domain = self.expr(&q.domain, None);
                let Ty::List(item) = *self.program.types.get(domain.ty) else {
                    panic!("a list")
                };
                let mark = self.names.len();
                let names = q.names.iter().map(|name| self.local(name.name, item));
                let names = names.collect();
                let filter = q.filter.as_ref();
                let filter = filter.map(|filter| self.expr(filter, Some(T::BOOL)));
                let body = self.expr(&q.body, Some(T::BOOL));
                self.names.truncate(mark);
                let q = Quantifier {
                    exists: q.exists,
                    names,
                    domain,
                    filter,
                    body,
                };
                (ExprKind::Quantifier(Box::new(q)), T::BOOL)
            }
            other => panic!("not known here: {other:?}"),
        }
    }

    fn name(&mut self, name: Symbol, _: Span) -> (ExprKind, TyId) {
        if let Some((_, id)) = self.names.iter().rev().find(|(known, _)| *known == name) {
            return (ExprKind::Local(*id), self.locals[*id].ty);
        }
        let cells = &self.program.comps[self.comp].cells;
        let mut cells = cells.iter_enumerated();
        let found = cells.find(|(_, cell)| cell.block.is_none() && cell.name == name);
        let (id, cell) = found.unwrap_or_else(|| panic!("no {name}"));
        (ExprKind::Cell(id), cell.ty)
    }

    fn binary(&mut self, op: ast::BinaryOp, a: &ast::Expr, b: &ast::Expr) -> (ExprKind, TyId) {
        use ast::BinaryOp as B;
        if let (
            B::In,
            ast::ExprKind::Range {
                exclusive,
                start,
                end,
            },
        ) = (op, &b.kind)
        {
            let value = self.expr(a, None);
            let (start, end) = (
                self.expr(start, Some(value.ty)),
                self.expr(end, Some(value.ty)),
            );
            let last = if *exclusive {
                BinaryOp::Lt
            } else {
                BinaryOp::Le
            };
            let compare = |op, a, b| make(ExprKind::Binary(op, Box::new(a), Box::new(b)), T::BOOL);
            let from = compare(BinaryOp::Ge, value.clone(), start);
            let to = compare(last, value, end);
            return (ExprKind::And(Box::new(from), Box::new(to)), T::BOOL);
        }
        let is_implied = |e: &ast::Expr| {
            matches!(
                e.kind,
                ast::ExprKind::Implied(_) | ast::ExprKind::None | ast::ExprKind::Number(_)
            )
        };
        let (a, b) = if is_implied(a) {
            let b = self.expr(b, None);
            (self.expr(a, Some(b.ty)), b)
        } else {
            let a = self.expr(a, None);
            let ty = a.ty;
            (a, self.expr(b, Some(ty)))
        };
        let number = a.ty;
        let (a, b, ty) = (Box::new(a), Box::new(b), T::BOOL);
        let op = match op {
            B::And => return (ExprKind::And(a, b), ty),
            B::Or => return (ExprKind::Or(a, b), ty),
            B::Eq => BinaryOp::Eq,
            B::Ne => BinaryOp::Ne,
            B::Lt => BinaryOp::Lt,
            B::Le => BinaryOp::Le,
            B::Gt => BinaryOp::Gt,
            B::Ge => BinaryOp::Ge,
            B::Add => return (ExprKind::Binary(BinaryOp::Add, a, b), number),
            B::Sub => return (ExprKind::Binary(BinaryOp::Sub, a, b), number),
            B::Mul => return (ExprKind::Binary(BinaryOp::Mul, a, b), number),
            other => panic!("not known here: {other:?}"),
        };
        (ExprKind::Binary(op, a, b), ty)
    }

    fn case(&self, ty: TyId, name: Symbol) -> u32 {
        let found = self.find_case(ty, name);
        found.unwrap_or_else(|| panic!("no case {name}"))
    }

    fn find_case(&self, ty: TyId, name: Symbol) -> Option<u32> {
        let Ty::Enum(id, _) = self.program.types.get(ty) else {
            return None;
        };
        let mut cases = self.program.enums[*id].cases.iter();
        Some(cases.position(|case| case.name == name)? as u32)
    }

    /// The state cell that has a case with this name.
    fn cell_with(&self, name: Symbol) -> mosaic_ir::CellId {
        let cells = self.program.comps[self.comp].cells.iter_enumerated();
        let states = cells.filter(|(_, cell)| {
            matches!(cell.kind, CellKind::State(_) | CellKind::Async { .. })
                && self.find_case(cell.ty, name).is_some()
        });
        let [cell] = states.map(|(id, _)| id).collect::<Vec<_>>()[..] else {
            panic!("{name} isn't a case of exactly one cell")
        };
        cell
    }

    fn state_is(&mut self, state: Expr, pattern: &ast::Pattern) -> ExprKind {
        let name = match &pattern.kind {
            ast::PatternKind::Name(name) => *name,
            ast::PatternKind::Case { name, .. } => name.name,
            other => panic!("not known here: {other:?}"),
        };
        let cell = self.cell_with(name);
        let ty = self.program.comps[self.comp].cells[cell].ty;
        let pattern = self.pattern(pattern, ty);
        ExprKind::SpecStateIs(Box::new(state), cell, Box::new(pattern))
    }

    fn pattern(&mut self, pattern: &ast::Pattern, ty: TyId) -> Pattern {
        let (name, args) = match &pattern.kind {
            ast::PatternKind::Any => return Pattern::Any,
            ast::PatternKind::Name(name) => (*name, None),
            ast::PatternKind::Case { name, args, .. } => (name.name, args.as_deref()),
            other => panic!("not known here: {other:?}"),
        };
        self.case_pattern(ty, name, |lower, types| {
            let args = args.unwrap_or_default();
            let parts = types.iter().enumerate();
            let parts = parts.map(|(i, ty)| match args.get(i) {
                Some(arg) => lower.pattern(arg, *ty),
                None => Pattern::Any,
            });
            parts.collect()
        })
    }

    fn case_pattern(
        &mut self,
        ty: TyId,
        name: Symbol,
        parts: impl FnOnce(&mut Self, &[TyId]) -> Vec<Pattern>,
    ) -> Pattern {
        let case = self.case(ty, name);
        let Ty::Enum(id, _) = self.program.types.get(ty) else {
            unreachable!()
        };
        let payload = &self.program.enums[*id].cases[case as usize].payload;
        let types: Vec<TyId> = payload.iter().map(|(_, ty)| *ty).collect();
        Pattern::Variant(case, parts(self, &types))
    }

    fn member(&mut self, object: &ast::Expr, name: Symbol) -> (ExprKind, TyId) {
        if let ast::ExprKind::SelfValue = object.kind {
            let types = &mut self.program.types;
            let mut list = |item| {
                let item = types.intern(item);
                types.intern(Ty::List(item))
            };
            let ty = match name.as_str() {
                "states" => list(Ty::StateRef(self.comp)),
                "transitions" => list(Ty::TransitionRef(self.comp)),
                "width" | "height" => T::PX,
                _ => panic!("not known here: self.{name}"),
            };
            let own = make(ExprKind::SpecSelf, T::VIEW_REF);
            return (ExprKind::SpecAttr(Box::new(own), name), ty);
        }
        let object = self.expr(object, None);
        let ty = match (self.program.types.get(object.ty), name.as_str()) {
            (Ty::TransitionRef(comp), "from" | "to") => {
                let state = Ty::StateRef(*comp);
                self.program.types.intern(state)
            }
            (Ty::TransitionRef(_), "event") => T::STR,
            (Ty::StateRef(_), _) => self.name(name, object.span).1,
            (Ty::Struct(id, _), _) => {
                let fields = &self.program.structs[*id].fields;
                let at = fields.iter().position(|field| field.name == name);
                let at = at.expect("a field");
                let ty = fields[at].ty;
                return (ExprKind::Field(Box::new(object), at as u32), ty);
            }
            (other, _) => panic!("not known here: {name} of {other:?}"),
        };
        (ExprKind::SpecAttr(Box::new(object), name), ty)
    }

    fn call(&mut self, call: &ast::Call) -> (ExprKind, TyId) {
        let args = call.args.as_deref().unwrap_or_default();
        let values = args.iter().map(|arg| match &arg.kind {
            ast::ArgKind::Value { value, .. } => value,
            other => panic!("not known here: {other:?}"),
        });
        let values: Vec<&ast::Expr> = values.collect();
        match &call.callee.kind {
            ast::ExprKind::Member { object, name, .. } => {
                let object = self.expr(object, None);
                let arg = match name.name.as_str() {
                    "reaches" => self.reached(&object, values[0]),
                    "handles" => {
                        let ast::ExprKind::Name(event) = values[0].kind else {
                            panic!("the name of an event")
                        };
                        make(ExprKind::Const(Const::Str(event)), T::STR)
                    }
                    "calls" => self.method(values[0]),
                    other => panic!("not known here: {other}"),
                };
                let kind = ExprKind::SpecCall(Box::new(object), name.name, vec![arg]);
                (kind, T::BOOL)
            }
            // A function about components, which is only known here.
            ast::ExprKind::Name(name) => {
                let mut items = self.module.items.iter();
                let func = items.find_map(|item| match &item.kind {
                    ItemKind::Func(func) if func.name.name == *name => Some(func),
                    _ => None,
                });
                let func = func.unwrap_or_else(|| panic!("no {name}"));
                let id = self.about_components(func);
                let own = make(ExprKind::SpecSelf, T::VIEW_REF);
                (ExprKind::Call(id, Vec::new(), vec![own]), T::BOOL)
            }
            other => panic!("not known here: {other:?}"),
        }
    }

    /// `func f(c: Component) -> bool = …`, for this component.
    fn about_components(&mut self, func: &ast::Func) -> FuncId {
        let Some(ast::FuncBody::Expr(body)) = &func.body else {
            panic!("one expression")
        };
        let mut of = Lower {
            program: self.program,
            module: self.module,
            comp: self.comp,
            locals: IndexVec::new(),
            names: Vec::new(),
        };
        let param = func.params[0].name.name;
        of.local(param, T::VIEW_REF);
        let body = of.with_self(body, param);
        let locals = of.locals;
        let span = Span::default();
        self.program.funcs.push(mosaic_ir::Func {
            name: func.name.name,
            locals,
            params: 1,
            defaults: vec![None],
            ret: T::BOOL,
            body: FuncBody::Expr(body),
            is_pure: true,
            span,
            ..self.program.funcs[FuncId(0)].clone()
        })
    }

    /// In a function about components, its parameter is what `self` is in a `spec`.
    fn with_self(&mut self, body: &ast::Expr, param: Symbol) -> Expr {
        let mut body = body.clone();
        replace(&mut body, param);
        self.expr(&body, Some(T::BOOL))
    }

    /// What `s.reaches(…)` is about, as a condition on `s`.
    fn reached(&mut self, state: &Expr, pattern: &ast::Expr) -> Expr {
        let (name, args): (Symbol, &[ast::Arg]) = match &pattern.kind {
            ast::ExprKind::Implied(name) => (name.name, &[]),
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Implied(name) => {
                    (name.name, call.args.as_deref().unwrap_or_default())
                }
                other => panic!("not known here: {other:?}"),
            },
            other => panic!("not known here: {other:?}"),
        };
        let cell = self.cell_with(name);
        let ty = self.program.comps[self.comp].cells[cell].ty;
        let pattern = self.case_pattern(ty, name, |lower, types| {
            let parts = types.iter().enumerate();
            let parts = parts.map(|(i, ty)| match args.get(i).map(|arg| &arg.kind) {
                Some(ast::ArgKind::Value { value, .. }) => match &value.kind {
                    ast::ExprKind::Implied(name) => {
                        lower.case_pattern(*ty, name.name, |_, types| {
                            vec![Pattern::Any; types.len()]
                        })
                    }
                    other => panic!("not known here: {other:?}"),
                },
                _ => Pattern::Any,
            });
            parts.collect()
        });
        let is = ExprKind::SpecStateIs(Box::new(state.clone()), cell, Box::new(pattern));
        make(is, T::BOOL)
    }

    /// `payments.charge`, as a value.
    fn method(&mut self, e: &ast::Expr) -> Expr {
        let ast::ExprKind::Member { object, name, .. } = &e.kind else {
            panic!("a function of a service")
        };
        let ast::ExprKind::Name(service) = object.kind else {
            panic!("a function of a service")
        };
        let mut services = self.program.services.iter();
        let service = services.find(|known| known.name == service);
        let methods = &service.expect("the service").methods;
        let mut methods = methods.iter().copied();
        let ending = format!(".{}", name.name);
        let method = methods.find(|id| self.program.funcs[*id].name.as_str().ends_with(&ending));
        let method = method.expect("the function");
        let func = &self.program.funcs[method];
        let ty = Ty::Func {
            is_async: func.is_async,
            params: func.locals.iter().map(|local| local.ty).collect(),
            ret: func.ret,
        };
        let ty = self.program.types.intern(ty);
        make(ExprKind::Closure(method, Vec::new()), ty)
    }
}

/// Writes `self` in the place of a name.
fn replace(e: &mut ast::Expr, param: Symbol) {
    use ast::ExprKind as E;
    match &mut e.kind {
        E::Name(name) if *name == param => e.kind = E::SelfValue,
        E::Quantifier(q) => {
            replace(&mut q.domain, param);
            q.filter
                .iter_mut()
                .for_each(|filter| replace(filter, param));
            replace(&mut q.body, param);
        }
        E::Member { object, .. } => replace(object, param),
        E::Binary(_, a, b) => {
            replace(a, param);
            replace(b, param);
        }
        E::Unary(_, a) | E::Paren(a) => replace(a, param),
        E::Block(block) => {
            for stmt in &mut block.stmts {
                if let ast::StmtKind::Expr(e) = &mut stmt.kind {
                    replace(e, param);
                }
            }
        }
        _ => {}
    }
}
