//! Code.

use mosaic_base::{IndexVec, Symbol};
use mosaic_ir::builder::{self, boolean, cell, discard, make, ret, stmt, string};
use mosaic_ir::{
    Arm, BinaryOp, BlockId, CellId, CellKind, CompId, Const, Conversion, Expr, ExprKind, Iter,
    LocalId, Pattern, PatternVar, Place, PlaceRoot, PlaceStep, StmtKind, Ty, TyId, TypeTable as T,
    UnaryOp,
};
use mosaic_syntax::ast;

use super::lower::{Env, Lower, void};

/// Where names of a pattern go.
pub enum Bind<'e> {
    Locals(&'e mut Env),
    /// Cells of a block, which are listed.
    Cells(CompId, BlockId, Vec<(Symbol, CellId)>),
}

impl Bind<'_> {
    pub fn names(self) -> Vec<(Symbol, CellId)> {
        match self {
            Self::Locals(_) => Vec::new(),
            Self::Cells(_, _, names) => names,
        }
    }
}

fn number(n: ast::NumberValue) -> f64 {
    match n {
        ast::NumberValue::Int(n) => n as f64,
        ast::NumberValue::Float(f) => f,
    }
}

impl Lower {
    pub(super) fn kind(&self, ty: TyId) -> Ty {
        self.b.program.types.get(ty).clone()
    }

    pub fn case_number(&self, ty: TyId, name: Symbol) -> u32 {
        let Ty::Enum(id, _) = self.kind(ty) else {
            panic!("{name} isn't a case of {:?}", self.kind(ty))
        };
        let cases = &self.b.program.enums[id].cases;
        cases
            .iter()
            .position(|case| case.name == name)
            .unwrap_or_else(|| panic!("no case {name}")) as u32
    }

    /// Statements, with the value of the last one if somebody wants it.
    pub fn block(&mut self, env: &mut Env, block: &ast::Block, want: Option<TyId>) -> Expr {
        let mark = env.visible.len();
        let mut stmts = Vec::new();
        let mut value = None;
        let want = want.filter(|ty| *ty != T::VOID);
        for (i, s) in block.stmts.iter().enumerate() {
            match &s.kind {
                ast::StmtKind::Expr(e) if want.is_some() && i + 1 == block.stmts.len() => {
                    value = Some(self.expr(env, e, want))
                }
                _ => stmts.push(self.stmt(env, s)),
            }
        }
        env.visible.truncate(mark);
        if let Some(value) = value {
            return builder::block(stmts, value);
        }
        let leaves = stmts.last().is_some_and(|last| match &last.kind {
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => true,
            StmtKind::Expr(e) => e.ty == T::NEVER,
            _ => false,
        });
        make(
            ExprKind::Block(stmts, None),
            if leaves { T::NEVER } else { T::VOID },
        )
    }

    pub(super) fn stmt(&mut self, env: &mut Env, s: &ast::Stmt) -> mosaic_ir::Stmt {
        match &s.kind {
            ast::StmtKind::Let {
                mutable,
                pattern,
                ty,
                value,
                ..
            } => {
                let ty = ty.as_ref().map(|ty| self.ty(ty));
                let value = self.expr(env, value, ty);
                match pattern.kind {
                    ast::PatternKind::Name(name) => {
                        let id = env.local(name, value.ty, *mutable);
                        stmt(StmtKind::Let(id, value))
                    }
                    _ => {
                        let pattern = self.pattern(pattern, value.ty, &mut Bind::Locals(env));
                        stmt(StmtKind::LetPattern(pattern, value, None))
                    }
                }
            }
            ast::StmtKind::Assign { target, op, value } => {
                let place = self.place(env, target);
                let value = self.expr(env, value, Some(place.ty));
                match op {
                    Some(ast::BinaryOp::Add) if place.ty == T::STR => {
                        let old = self.expr(env, target, None);
                        let both = make(ExprKind::Concat(vec![old, value]), T::STR);
                        stmt(StmtKind::Assign(place, both))
                    }
                    Some(op) => stmt(StmtKind::AssignOp(operator(*op), place, value)),
                    None => stmt(StmtKind::Assign(place, value)),
                }
            }
            ast::StmtKind::Expr(e) => discard(self.expr(env, e, None)),
            ast::StmtKind::Return(value) => {
                let want = env.ret;
                match value {
                    Some(value) => ret(self.expr(env, value, Some(want))),
                    None => stmt(StmtKind::Return(None)),
                }
            }
            ast::StmtKind::Break => stmt(StmtKind::Break),
            ast::StmtKind::Continue => stmt(StmtKind::Continue),
            ast::StmtKind::While(cond, body) => {
                let mark = env.visible.len();
                let cond = self.condition(env, cond);
                let body = self.block(env, body, None);
                env.visible.truncate(mark);
                stmt(StmtKind::While(cond, body))
            }
            ast::StmtKind::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let mark = env.visible.len();
                let (iter, item) = match &iter.kind {
                    ast::ExprKind::Range {
                        exclusive,
                        start,
                        end,
                    } => {
                        let (start, end) = (
                            self.expr(env, start, Some(T::INT)),
                            self.expr(env, end, Some(T::INT)),
                        );
                        (
                            Iter::Range {
                                start,
                                end,
                                exclusive: *exclusive,
                            },
                            T::INT,
                        )
                    }
                    _ => {
                        let value = self.expr(env, iter, None);
                        let Ty::List(item) = self.kind(value.ty) else {
                            panic!("a `for` goes through a list")
                        };
                        (Iter::Value(value), item)
                    }
                };
                let pattern = self.pattern(pattern, item, &mut Bind::Locals(env));
                let body = self.block(env, body, None);
                env.visible.truncate(mark);
                stmt(StmtKind::For {
                    pattern,
                    iter,
                    body,
                })
            }
            ast::StmtKind::Defer(e) => stmt(StmtKind::Defer(self.expr(env, e, None))),
            ast::StmtKind::Expect(e) => stmt(StmtKind::Expect(self.expr(env, e, Some(T::BOOL)))),
            ast::StmtKind::Go(phase) => {
                let comp = env.comp.expect("a gesture");
                let number = self.infos[comp]
                    .phases
                    .iter()
                    .position(|name| *name == phase.name)
                    .expect("a phase");
                let mosaic_ir::CompKind::Gesture { phase, .. } = self.comp(comp).kind else {
                    panic!("not a gesture")
                };
                builder::assign_cell(phase, builder::int(number as i32))
            }
            ast::StmtKind::Provide { .. } => panic!("not in code"),
        }
    }

    pub(super) fn condition(&mut self, env: &mut Env, cond: &ast::Condition) -> Expr {
        let parts = cond.parts.iter().map(|part| match part {
            ast::ConditionPart::Expr(e) => self.expr(env, e, Some(T::BOOL)),
            ast::ConditionPart::Let(pattern, value) => {
                let value = self.expr(env, value, None);
                let pattern = self.unwrapping(pattern, value.ty, &mut Bind::Locals(env));
                make(ExprKind::Is(Box::new(value), Box::new(pattern)), T::BOOL)
            }
        });
        let parts: Vec<Expr> = parts.collect();
        parts
            .into_iter()
            .reduce(|a, b| make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL))
            .expect("a condition")
    }

    pub fn bind(&mut self, name: Symbol, ty: TyId, bind: &mut Bind<'_>) -> PatternVar {
        match bind {
            Bind::Locals(env) => PatternVar::Local(env.local(name, ty, false)),
            Bind::Cells(comp, block, names) => {
                let cell = self
                    .b
                    .block_cell(*comp, *block, name.as_str(), ty, CellKind::Bound);
                names.push((name, cell));
                PatternVar::Cell(cell)
            }
        }
    }

    pub fn pattern(&mut self, pattern: &ast::Pattern, ty: TyId, bind: &mut Bind<'_>) -> Pattern {
        match &pattern.kind {
            ast::PatternKind::Any => Pattern::Any,
            ast::PatternKind::Name(name) => match self.kind(ty) {
                // A case without parts can stand alone.
                Ty::Enum(id, _)
                    if self.b.program.enums[id]
                        .cases
                        .iter()
                        .any(|case| case.name == *name) =>
                {
                    Pattern::Variant(self.case_number(ty, *name), Vec::new())
                }
                Ty::Optional(_) if name.as_str() == "none" => Pattern::None,
                _ => Pattern::Bind(self.bind(*name, ty, bind)),
            },
            ast::PatternKind::Case { name, args, .. } => {
                let args = args.as_deref().unwrap_or_default();
                if let Ty::Optional(inner) = self.kind(ty) {
                    return match name.name.as_str() {
                        "none" => Pattern::None,
                        _ => Pattern::Some(Box::new(self.pattern(&args[0], inner, bind))),
                    };
                }
                let case = self.case_number(ty, name.name);
                let Ty::Enum(id, _) = self.kind(ty) else {
                    unreachable!()
                };
                let parts: Vec<TyId> = self.b.program.enums[id].cases[case as usize]
                    .payload
                    .iter()
                    .map(|(_, ty)| *ty)
                    .collect();
                let parts = parts.iter().enumerate().map(|(i, ty)| match args.get(i) {
                    Some(arg) => self.pattern(arg, *ty, bind),
                    None => Pattern::Any,
                });
                Pattern::Variant(case, parts.collect())
            }
            ast::PatternKind::Literal(e) => match &e.kind {
                ast::ExprKind::None => Pattern::None,
                _ => match self.expr(&mut Env::new(None, T::VOID), e, Some(ty)).kind {
                    ExprKind::Const(c) => Pattern::Const(c),
                    other => panic!("not a constant: {other:?}"),
                },
            },
            ast::PatternKind::Tuple(parts) => {
                let Ty::Tuple(types) = self.kind(ty) else {
                    panic!("a pattern for a tuple")
                };
                Pattern::Tuple(
                    parts
                        .iter()
                        .zip(types)
                        .map(|(part, ty)| self.pattern(part, ty, bind))
                        .collect(),
                )
            }
            other => panic!("a pattern: {other:?}"),
        }
    }

    pub(super) fn place(&mut self, env: &mut Env, e: &ast::Expr) -> Place {
        match &e.kind {
            ast::ExprKind::Name(name) => {
                if let Some((_, id)) = env.visible.iter().rev().find(|(other, _)| other == name) {
                    return Place {
                        root: PlaceRoot::Local(*id),
                        path: Vec::new(),
                        ty: env.locals[*id].ty,
                    };
                }
                let comp = env.comp.expect("a cell");
                let id = self.infos[comp].cells[name];
                Place {
                    root: PlaceRoot::Cell(id),
                    path: Vec::new(),
                    ty: self.comp(comp).cells[id].ty,
                }
            }
            ast::ExprKind::Member { object, name, .. } => {
                if matches!(object.kind, ast::ExprKind::SelfValue) {
                    let own = ast::Expr {
                        kind: ast::ExprKind::Name(name.name),
                        span: e.span,
                    };
                    let mut outside = Env::new(env.comp, T::VOID);
                    return self.place(&mut outside, &own);
                }
                let mut place = self.place(env, object);
                let (i, ty) = self.field_of(place.ty, name.name);
                place.path.push(PlaceStep::Field(i));
                place.ty = ty;
                place
            }
            ast::ExprKind::Index(object, index) => {
                let mut place = self.place(env, object);
                let Ty::List(item) = self.kind(place.ty) else {
                    panic!("only lists")
                };
                place
                    .path
                    .push(PlaceStep::Index(self.expr(env, index, Some(T::INT))));
                place.ty = item;
                place
            }
            other => panic!("not a place: {other:?}"),
        }
    }

    pub(super) fn field_of(&self, ty: TyId, name: Symbol) -> (u32, TyId) {
        let Ty::Struct(id, _) = self.kind(ty) else {
            panic!("{name} of {:?}", self.kind(ty))
        };
        let fields = &self.b.program.structs[id].fields;
        let i = fields
            .iter()
            .position(|field| field.name == name)
            .unwrap_or_else(|| panic!("no field {name}"));
        (i as u32, fields[i].ty)
    }

    pub(super) fn name(&mut self, env: &Env, name: Symbol) -> Option<Expr> {
        if let Some((_, id)) = env.visible.iter().rev().find(|(other, _)| *other == name) {
            return Some(make(ExprKind::Local(*id), env.locals[*id].ty));
        }
        if let Some(comp) = env.comp {
            let in_block = env
                .names
                .iter()
                .rev()
                .find(|(other, _)| *other == name)
                .map(|(_, cell)| *cell);
            if let Some(id) = in_block.or_else(|| self.infos[comp].cells.get(&name).copied()) {
                return Some(cell(id, self.comp(comp).cells[id].ty));
            }
            if matches!(name.as_str(), "dark" | "reduced_motion" | "can_hover") {
                let id = self
                    .b
                    .cell(comp, name.as_str(), T::BOOL, CellKind::Environment(name));
                self.infos[comp].cells.insert(name, id);
                return Some(cell(id, T::BOOL));
            }
        }
        let themes = self.b.program.themes.iter();
        if let Some(theme) = themes.clone().position(|theme| theme.name == name) {
            let theme = ExprKind::Const(Const::Int(theme as i128));
            return Some(make(theme, self.named("Theme")));
        }
        let func = env
            .comp
            .and_then(|comp| self.infos[comp].funcs.get(&name))
            .or_else(|| self.funcs.get(&name))
            .copied()?;
        let mut body = builder::Body {
            program: &mut self.b.program,
            locals: IndexVec::new(),
        };
        Some(body.closure(func, Vec::new()))
    }

    /// An expression, as a value of this type if somebody wants one.
    pub fn expr(&mut self, env: &mut Env, e: &ast::Expr, want: Option<TyId>) -> Expr {
        let made = self.expr_as(env, e, want);
        // `T` where a `T?` is wanted
        if let Some(want) = want
            && want != made.ty
            && matches!(self.kind(want), Ty::Optional(inner) if inner == made.ty)
        {
            return make(ExprKind::Convert(Conversion::Wrap, Box::new(made)), want);
        }
        // A length where an `Offset` is wanted
        if want.is_some()
            && want == self.types.get(&"Offset".into()).copied()
            && want != Some(made.ty)
        {
            let part = make(ExprKind::Const(Const::Float(0.0)), self.named("Ratio"));
            return make(ExprKind::Struct(vec![made, part]), self.named("Offset"));
        }
        made
    }

    pub(super) fn expr_as(&mut self, env: &mut Env, e: &ast::Expr, want: Option<TyId>) -> Expr {
        let mut made = self.expr_of(env, e, want);
        made.span = e.span;
        made
    }

    pub(super) fn expr_of(&mut self, env: &mut Env, e: &ast::Expr, want: Option<TyId>) -> Expr {
        match &e.kind {
            ast::ExprKind::Number(n) => self.number(n, want),
            ast::ExprKind::Bool(value) => boolean(*value),
            ast::ExprKind::None => make(ExprKind::None, want.expect("a type for `none`")),
            ast::ExprKind::Color(color) => builder::color(*color),
            ast::ExprKind::Str(parts) => {
                let parts = parts.iter().map(|part| match part {
                    ast::StrPart::Text(text) => string(text),
                    ast::StrPart::Expr(e) => {
                        let value = self.expr(env, e, wants_some(e));
                        if value.ty == T::STR {
                            value
                        } else {
                            make(
                                ExprKind::Convert(Conversion::ToString, Box::new(value)),
                                T::STR,
                            )
                        }
                    }
                });
                let parts: Vec<Expr> = parts.collect();
                match <[Expr; 1]>::try_from(parts) {
                    Ok([only]) => only,
                    Err(parts) if parts.is_empty() => string(""),
                    Err(parts) => make(ExprKind::Concat(parts), T::STR),
                }
            }
            ast::ExprKind::Name(name) => {
                self.name(env, *name).unwrap_or_else(|| panic!("no {name}"))
            }
            ast::ExprKind::Implied(name) => {
                let ty = want.unwrap_or_else(|| panic!("a type for .{}", name.name));
                if let Ty::Struct(id, _) = self.kind(ty) {
                    let of = self.b.program.structs[id].name;
                    let value = self.consts[&(of, name.name)].clone();
                    return self.expr(&mut Env::new(None, T::VOID), &value, Some(ty));
                }
                make(
                    ExprKind::Variant(self.case_number(ty, name.name), Vec::new()),
                    ty,
                )
            }
            ast::ExprKind::List(items) => {
                let item = want.and_then(|ty| match self.kind(ty) {
                    Ty::List(item) => Some(item),
                    _ => None,
                });
                let items: Vec<Expr> = items.iter().map(|e| self.expr(env, e, item)).collect();
                let item = item.unwrap_or_else(|| items[0].ty);
                let ty = self.b.list(item);
                make(ExprKind::List(items), ty)
            }
            ast::ExprKind::Tuple(parts) => {
                let parts: Vec<Expr> = parts.iter().map(|e| self.expr(env, e, None)).collect();
                let types: Vec<TyId> = parts.iter().map(|part| part.ty).collect();
                let ty = self.b.tuple(&types);
                make(ExprKind::Tuple(parts), ty)
            }
            ast::ExprKind::Paren(inner) => self.expr(env, inner, want),
            ast::ExprKind::Unary(op, inner) => {
                let value = self.expr(env, inner, want);
                let ty = value.ty;
                let op = match op {
                    ast::UnaryOp::Not => UnaryOp::Not,
                    ast::UnaryOp::Neg => UnaryOp::Neg,
                };
                make(ExprKind::Unary(op, Box::new(value)), ty)
            }
            ast::ExprKind::Binary(op, a, b) => self.binary(env, *op, a, b),
            ast::ExprKind::Is(value, pattern) => {
                let value = self.expr(env, value, None);
                let pattern = self.pattern(pattern, value.ty, &mut Bind::Locals(env));
                make(ExprKind::Is(Box::new(value), Box::new(pattern)), T::BOOL)
            }
            ast::ExprKind::Member { object, name, .. } => self.member(env, object, name.name),
            ast::ExprKind::Index(list, index) => {
                let list = self.expr(env, list, None);
                let index = self.expr(env, index, Some(T::INT));
                let Ty::List(item) = self.kind(list.ty) else {
                    panic!("only lists")
                };
                let at = self.library("list.at", &[list.ty, T::INT], item);
                make(ExprKind::Call(at, vec![], vec![list, index]), item)
            }
            ast::ExprKind::Call(call) => self.call(env, call, want),
            ast::ExprKind::Await(inner) => {
                let task = self.expr(env, inner, None);
                let ty = match self.kind(task.ty) {
                    Ty::Task(result) => result,
                    Ty::Tuple(tasks) => {
                        let results: Vec<TyId> = tasks
                            .iter()
                            .map(|task| match self.kind(*task) {
                                Ty::Task(result) => result,
                                other => panic!("not a task: {other:?}"),
                            })
                            .collect();
                        self.b.tuple(&results)
                    }
                    other => panic!("not a task: {other:?}"),
                };
                make(ExprKind::Await(Box::new(task)), ty)
            }
            ast::ExprKind::Spawn(inner) => {
                let task = self.expr(env, inner, None);
                let ty = task.ty;
                make(ExprKind::Spawn(Box::new(task)), ty)
            }
            ast::ExprKind::Lambda(lambda) => {
                let (types, ret) = match want.map(|ty| self.kind(ty)) {
                    Some(Ty::Func { params, ret, .. }) => (params, Some(ret)),
                    _ => (Vec::new(), None),
                };
                self.lambda(env, lambda, &types, ret)
            }
            ast::ExprKind::If(e) => {
                let mark = env.visible.len();
                let cond = self.condition(env, &e.cond);
                let want = want.filter(|_| e.or_else.is_some());
                let then = self.block(env, &e.then, want);
                env.visible.truncate(mark);
                let or_else = e
                    .or_else
                    .as_ref()
                    .map(|block| Box::new(self.block(env, block, want)));
                let ty = match &or_else {
                    Some(other) if then.ty == T::NEVER => other.ty,
                    Some(_) => then.ty,
                    None => T::VOID,
                };
                make(ExprKind::If(Box::new(cond), Box::new(then), or_else), ty)
            }
            ast::ExprKind::Match(e) => {
                let value = self.expr(env, &e.value, None);
                let arms = e.arms.iter().map(|arm| {
                    let mark = env.visible.len();
                    let pattern = self.pattern(&arm.pattern, value.ty, &mut Bind::Locals(env));
                    let guard = arm
                        .guard
                        .as_ref()
                        .map(|guard| self.expr(env, guard, Some(T::BOOL)));
                    let body = self.block(env, &arm.body, want.or(Some(T::ERROR)));
                    env.visible.truncate(mark);
                    Arm {
                        pattern,
                        guard,
                        body,
                    }
                });
                let arms: Vec<Arm> = arms.collect();
                let ty = arms
                    .iter()
                    .map(|arm| arm.body.ty)
                    .find(|ty| *ty != T::NEVER)
                    .unwrap_or(T::NEVER);
                make(ExprKind::Match(Box::new(value), arms), ty)
            }
            ast::ExprKind::Block(block) => self.block(env, block, want),
            ast::ExprKind::Render(render) => self.render(env, render),
            other => panic!("not known here: {other:?}"),
        }
    }

    pub(super) fn number(&mut self, n: &ast::Number, want: Option<TyId>) -> Expr {
        let value = number(n.value);
        let (value, ty) = match n.unit {
            None => match (n.value, want.map(|ty| self.kind(ty))) {
                (_, Some(Ty::Float | Ty::Dim(_))) => (value, want.expect("it is there")),
                (ast::NumberValue::Float(_), _) => (value, T::FLOAT),
                (ast::NumberValue::Int(n), Some(Ty::Int(_))) => {
                    let ty = want.expect("it is there");
                    return make(ExprKind::Const(Const::Int(n as i128)), ty);
                }
                (ast::NumberValue::Int(n), _) => return builder::int(n as i32),
            },
            Some(ast::Unit::Px) => (value, self.named("px")),
            Some(ast::Unit::Deg) => (value, self.named("deg")),
            Some(ast::Unit::Percent) => (value / 100.0, self.named("Ratio")),
            Some(ast::Unit::B) => {
                return make(
                    ExprKind::Const(Const::Int(value as i128)),
                    self.named("ByteSize"),
                );
            }
            Some(unit) => {
                let ms = match unit {
                    ast::Unit::Ms => 1.0,
                    ast::Unit::S => 1000.0,
                    ast::Unit::Min => 60_000.0,
                    other => panic!("{other:?}"),
                };
                (value * ms, self.named("Duration"))
            }
        };
        make(ExprKind::Const(Const::Float(value)), ty)
    }

    pub(super) fn binary(
        &mut self,
        env: &mut Env,
        op: ast::BinaryOp,
        a: &ast::Expr,
        b: &ast::Expr,
    ) -> Expr {
        if op == ast::BinaryOp::Coalesce {
            let value = self.expr(env, a, None);
            let Ty::Optional(inner) = self.kind(value.ty) else {
                panic!("`??` is for optionals")
            };
            let name = env.local("_".into(), inner, false);
            let there = make(ExprKind::Local(name), inner);
            let or_else = self.expr(env, b, Some(inner));
            let some = Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(name))));
            return builder::match_on(value, vec![(some, there), (Pattern::Any, or_else)]);
        }
        let is_number = |e: &ast::Expr| {
            matches!(
                e.kind,
                ast::ExprKind::Number(ast::Number { unit: None, .. })
            )
        };
        let (a, b) = if is_number(a) && !is_number(b) {
            let b = self.expr(env, b, None);
            (self.expr(env, a, Some(b.ty)), b)
        } else {
            let a = self.expr(env, a, None);
            let scales = matches!(op, ast::BinaryOp::Mul | ast::BinaryOp::Div)
                && matches!(self.kind(a.ty), Ty::Dim(_));
            let want = if scales && is_number(b) {
                T::FLOAT
            } else {
                a.ty
            };
            let mut b = self.expr(
                env,
                b,
                if scales && !is_number(b) {
                    None
                } else {
                    Some(want)
                },
            );
            if scales && b.ty == T::INT {
                b = make(
                    ExprKind::Convert(Conversion::IntToFloat, Box::new(b)),
                    T::FLOAT,
                );
            }
            (a, b)
        };
        let both = |a, b| (Box::new(a), Box::new(b));
        match op {
            ast::BinaryOp::And => {
                let (a, b) = both(a, b);
                make(ExprKind::And(a, b), T::BOOL)
            }
            ast::BinaryOp::Or => {
                let (a, b) = both(a, b);
                make(ExprKind::Or(a, b), T::BOOL)
            }
            ast::BinaryOp::Add if a.ty == T::STR => make(ExprKind::Concat(vec![a, b]), T::STR),
            _ => {
                use ast::BinaryOp as B;
                let ty = match op {
                    B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge => T::BOOL,
                    B::Div if a.ty == b.ty && matches!(self.kind(a.ty), Ty::Dim(_)) => T::FLOAT,
                    _ => a.ty,
                };
                let (a, b) = both(a, b);
                make(ExprKind::Binary(operator(op), a, b), ty)
            }
        }
    }

    pub(super) fn member(&mut self, env: &mut Env, object: &ast::Expr, name: Symbol) -> Expr {
        if let (ast::ExprKind::SelfValue, Some(comp)) = (&object.kind, env.comp) {
            let px = self.named("px");
            let special = match name.as_str() {
                "width" => CellKind::SelfWidth,
                "height" => CellKind::SelfHeight,
                _ => {
                    return self
                        .name(&Env::new(env.comp, T::VOID), name)
                        .expect("a member");
                }
            };
            return cell(self.special(comp, &format!("self.{name}"), px, special), px);
        }
        if let ast::ExprKind::Name(object) = object.kind {
            // The last value of a `Load`
            if let (Some(comp), "value") = (env.comp, name.as_str())
                && let Some(load) = self.infos[comp].cells.get(&object).copied()
                && let Ty::Enum(id, _) = self.kind(self.b.program.comps[comp].cells[load].ty)
                && self.b.program.enums[id].name.as_str() == "Load"
            {
                let result = self.b.program.enums[id].cases[2].payload[0].1;
                let ty = self.b.optional(result);
                return cell(
                    self.special(
                        comp,
                        &format!("{object}.value"),
                        ty,
                        CellKind::LastValue(load),
                    ),
                    ty,
                );
            }
            // A cell of a service
            if let Some(service) = self.service_named(env, object) {
                let cells = &self.b.program.services[service].cells;
                let at = cells
                    .iter()
                    .position(|(cell, _)| *cell == name)
                    .unwrap_or_else(|| panic!("no {object}.{name}"));
                let ty = cells[at].1;
                let Some(comp) = env.comp else {
                    return make(ExprKind::ServiceCell(service, at as u32), ty);
                };
                return cell(
                    self.special(
                        comp,
                        &format!("{object}.{name}"),
                        ty,
                        CellKind::Service(service, at as u32),
                    ),
                    ty,
                );
            }
            if let Some(comp) = env.comp
                && object.as_str() == "route"
            {
                let id = self.infos[comp].cells[&Symbol::from(format!("route.{name}").as_str())];
                return cell(id, T::STR);
            }
            if let Some(token) = self.token(object, name) {
                return token;
            }
            // A constant or a case of a type
            if let Some(ty) = self.types.get(&object).copied() {
                if let Some(value) = self.consts.get(&(object, name)).cloned() {
                    return self.expr(&mut Env::new(None, T::VOID), &value, Some(ty));
                }
                return make(
                    ExprKind::Variant(self.case_number(ty, name), Vec::new()),
                    ty,
                );
            }
        }
        let value = self.expr(env, object, None);
        if let Some(built_in) = self.built_in(value.ty, name) {
            return self.call_built_in(env, &built_in, value, &[]);
        }
        if let (Ty::List(_), "count") = (self.kind(value.ty), name.as_str()) {
            let count = self.library("list.count", &[value.ty], T::INT);
            return make(ExprKind::Call(count, vec![], vec![value]), T::INT);
        }
        if let (Ty::List(_), "is_empty") = (self.kind(value.ty), name.as_str()) {
            let count = self.library("list.count", &[value.ty], T::INT);
            let count = make(ExprKind::Call(count, vec![], vec![value]), T::INT);
            return builder::eq(count, builder::int(0));
        }
        if let (Ty::Str, "is_empty") = (self.kind(value.ty), name.as_str()) {
            return builder::eq(value, builder::string(""));
        }
        if let (Ty::List(item), "last") = (self.kind(value.ty), name.as_str()) {
            let count = self.library("list.count", &[value.ty], T::INT);
            let count = make(ExprKind::Call(count, vec![], vec![value.clone()]), T::INT);
            let last = builder::binary(BinaryOp::Sub, count, builder::int(1));
            let found = self.b.ty(Ty::Optional(item));
            let get = self.library("list.get", &[value.ty, T::INT], found);
            return make(ExprKind::Call(get, vec![], vec![value, last]), found);
        }
        if let Ty::Service(_, comp) = self.kind(value.ty) {
            let id = self.infos[comp].cells[&name];
            let ty = self.comp(comp).cells[id].ty;
            return make(ExprKind::Field(Box::new(value), id.0), ty);
        }
        let (i, ty) = self.field_of(value.ty, name);
        make(ExprKind::Field(Box::new(value), i), ty)
    }
}

/// Lets `if` give a value where nothing says of which type.
pub fn wants_some(e: &ast::Expr) -> Option<TyId> {
    matches!(e.kind, ast::ExprKind::If(_)).then_some(T::ERROR)
}

fn operator(op: ast::BinaryOp) -> BinaryOp {
    use ast::BinaryOp as B;
    match op {
        B::Eq => BinaryOp::Eq,
        B::Ne => BinaryOp::Ne,
        B::Lt => BinaryOp::Lt,
        B::Gt => BinaryOp::Gt,
        B::Le => BinaryOp::Le,
        B::Ge => BinaryOp::Ge,
        B::BitOr => BinaryOp::BitOr,
        B::BitXor => BinaryOp::BitXor,
        B::BitAnd => BinaryOp::BitAnd,
        B::Shl => BinaryOp::Shl,
        B::Shr => BinaryOp::Shr,
        B::Add => BinaryOp::Add,
        B::Sub => BinaryOp::Sub,
        B::Mul => BinaryOp::Mul,
        B::Div => BinaryOp::Div,
        B::Rem => BinaryOp::Rem,
        B::Coalesce | B::Or | B::And | B::In => panic!("{op:?} isn't one operation"),
    }
}

/// Nothing, for functions whose value nobody wants.
pub fn nothing() -> Expr {
    void()
}

/// A local that patterns can use.
pub fn local(id: LocalId, ty: TyId) -> Expr {
    make(ExprKind::Local(id), ty)
}
