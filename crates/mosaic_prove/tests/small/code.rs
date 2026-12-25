//! Expressions and statements.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    Arm, BinaryOp, CellId, CellKind, CompId, Const, Conversion, Expr, ExprKind, Pattern,
    PatternVar, Quantifier, StructId, Ty, TyId, TypeTable as T, UnaryOp, builder::make,
};
use mosaic_syntax::ast::{self, ExprKind as E};

use super::{Env, Small, at};

pub(super) fn boxed(e: Expr) -> Box<Expr> {
    Box::new(e)
}

impl Small {
    pub(super) fn base(&self, ty: TyId) -> &Ty {
        self.b.program.types.get(ty)
    }

    pub(super) fn optional_of(&self, ty: Option<TyId>) -> Option<TyId> {
        match self.base(ty?) {
            Ty::Optional(inner) => Some(*inner),
            _ => None,
        }
    }

    pub(super) fn named(&self, ty: TyId, name: &str) -> bool {
        self.types.get(&Symbol::new(name)) == Some(&ty)
    }

    /// An expression as a value of the type that is wanted, with the conversions that Mosaic makes by itself.
    pub(super) fn expr(&mut self, e: &ast::Expr, want: Option<TyId>, env: &mut Env) -> Expr {
        let value = self.plain(e, want, env);
        self.fit(value, want)
    }

    pub(super) fn fit(&mut self, value: Expr, want: Option<TyId>) -> Expr {
        let Some(want) = want else { return value };
        let have = value.ty;
        if have == want || have == T::NEVER || want == T::VOID {
            return value;
        }
        let span = value.span;
        if let Ty::Refined(id) = *self.base(want) {
            let value = self.fit(value, Some(self.b.program.refined[id].base));
            let kind = ExprKind::Convert(Conversion::Refine, boxed(value));
            return at(kind, want, span);
        }
        if let Some(inner) = self.optional_of(Some(want)) {
            let value = self.fit(value, Some(inner));
            return at(ExprKind::Some(boxed(value)), want, span);
        }
        let case = |tag, value| at(ExprKind::Variant(tag, vec![value]), want, span);
        if self.named(want, "Extent") {
            return match have {
                T::FR => case(2, value),
                T::PX => case(3, value),
                T::RATIO => case(4, value),
                _ => panic!("no extent: {value:?}"),
            };
        }
        if self.named(want, "Paint") && have == T::COLOR {
            return case(0, value);
        }
        if self.named(want, "Tracks") {
            return case(if have == T::INT { 0 } else { 2 }, value);
        }
        if want == T::VIEW && have == T::STR {
            return at(
                ExprKind::Convert(Conversion::TextView, boxed(value)),
                want,
                span,
            );
        }
        let ty = |ty| self.b.program.types.get(ty);
        panic!("{:?} where {:?} is wanted: {value:?}", ty(have), ty(want));
    }

    pub(super) fn number(&self, n: &ast::Number, want: Option<TyId>) -> (Const, TyId) {
        use ast::{NumberValue as N, Unit as U};
        let value = match n.value {
            N::Int(v) => v as f64,
            N::Float(v) => v,
        };
        let (value, ty) = match n.unit {
            None => {
                let ty = self.optional_of(want).or(want);
                match (n.value, ty) {
                    (N::Int(v), Some(ty)) if matches!(self.base(ty), Ty::Int(_)) => {
                        return (Const::Int(v.into()), ty);
                    }
                    (N::Int(_), Some(T::FLOAT)) => (value, T::FLOAT),
                    (N::Int(v), _) => return (Const::Int(v.into()), T::INT),
                    (N::Float(_), _) => (value, T::FLOAT),
                }
            }
            Some(U::Px) => (value, T::PX),
            Some(U::Fr) => (value, T::FR),
            Some(U::Deg) => (value, T::DEG),
            Some(U::Ms) => (value, T::DURATION),
            Some(U::S) => (value * 1000.0, T::DURATION),
            Some(U::Percent) => (value / 100.0, T::RATIO),
            Some(U::Times) => (value, T::RATIO),
            unit => panic!("unit {unit:?}"),
        };
        (Const::Float(value), ty)
    }

    pub(super) fn plain(&mut self, e: &ast::Expr, want: Option<TyId>, env: &mut Env) -> Expr {
        let span = e.span;
        let constant = |c: Const, ty| at(ExprKind::Const(c), ty, span);
        match &e.kind {
            E::Number(n) => {
                let (value, ty) = self.number(n, want);
                constant(value, ty)
            }
            E::Bool(b) => constant(Const::Bool(*b), T::BOOL),
            E::Color(c) => constant(Const::Color(*c), T::COLOR),
            E::Char(c) => constant(Const::Char(*c), T::CHAR),
            E::None => at(ExprKind::None, want.expect("a type for `none`"), span),
            E::Str(parts) => self.string(parts, env, span),
            E::Paren(inner) => self.plain(inner, want, env),
            E::Name(name) => self
                .variable(*name, env, span)
                .unwrap_or_else(|| panic!("nothing is called `{name}`")),
            E::SelfValue => self
                .variable("self".into(), env, span)
                .unwrap_or_else(|| at(ExprKind::SpecSelf, T::VIEW_REF, span)),
            E::Implied(name) => self.case(want.expect("a type"), name.name, None, env, span),
            E::List(items) => {
                let item = want.and_then(|ty| match *self.base(ty) {
                    Ty::List(item) | Ty::Set(item) => Some(item),
                    _ if self.named(ty, "Tracks") => self.types.get(&"Extent".into()).copied(),
                    _ => None,
                });
                let items: Vec<_> = items.iter().map(|i| self.expr(i, item, env)).collect();
                let item = item.unwrap_or_else(|| items[0].ty);
                let ty = match want {
                    Some(ty) if matches!(self.base(ty), Ty::Set(_)) => ty,
                    _ => self.b.list(item),
                };
                at(ExprKind::List(items), ty, span)
            }
            E::Tuple(parts) => {
                let parts: Vec<_> = parts.iter().map(|p| self.expr(p, None, env)).collect();
                let tys: Vec<_> = parts.iter().map(|p| p.ty).collect();
                let ty = self.b.tuple(&tys);
                at(ExprKind::Tuple(parts), ty, span)
            }
            E::Unary(op, value) => {
                let value = self.expr(value, want, env);
                let ty = value.ty;
                let op = match op {
                    ast::UnaryOp::Not => UnaryOp::Not,
                    ast::UnaryOp::Neg => UnaryOp::Neg,
                };
                at(ExprKind::Unary(op, boxed(value)), ty, span)
            }
            E::Binary(op, a, b) => self.binary(*op, a, b, want, env, span),
            E::Is(value, pattern) => {
                let value = self.expr(value, None, env);
                let pattern = self.pattern(pattern, value.ty, env);
                at(ExprKind::Is(boxed(value), Box::new(pattern)), T::BOOL, span)
            }
            E::Member { object, name, .. } => self.member(object, name.name, env, span),
            E::Index(list, index) => {
                let list = self.expr(list, None, env);
                let Ty::List(item) = *self.base(list.ty) else {
                    panic!("only lists have positions")
                };
                let index = self.expr(index, Some(T::INT), env);
                let get = self.intrinsic("list.at", &[list.ty, T::INT], item);
                at(
                    ExprKind::Call(get, Vec::new(), vec![list, index]),
                    item,
                    span,
                )
            }
            E::Call(call) => self.call(call, want, env, span),
            E::If(both) => self.if_else(both, want, env, span),
            E::Match(m) => {
                let value = self.expr(&m.value, None, env);
                let arms: Vec<_> = m
                    .arms
                    .iter()
                    .map(|arm| {
                        let names = env.names.len();
                        let pattern = self.pattern(&arm.pattern, value.ty, env);
                        let guard = arm.guard.as_ref();
                        let guard = guard.map(|g| self.expr(g, Some(T::BOOL), env));
                        let body = self.block(&arm.body, want, env, want == Some(T::VOID));
                        env.names.truncate(names);
                        Arm {
                            pattern,
                            guard,
                            body,
                        }
                    })
                    .collect();
                let ty = arms.iter().map(|a| a.body.ty).find(|ty| *ty != T::NEVER);
                let ty = ty.unwrap_or(T::NEVER);
                at(ExprKind::Match(boxed(value), arms), ty, span)
            }
            E::Block(block) => self.block(block, want, env, want == Some(T::VOID)),
            E::Quantifier(q) => {
                let domain = self.expr(&q.domain, None, env);
                let Ty::List(item) = *self.base(domain.ty) else {
                    panic!("a quantifier goes through a list")
                };
                let before = env.names.len();
                let names = q.names.iter().map(|n| env.local(n.name, item, false));
                let names = names.collect();
                let filter = q.filter.as_ref();
                let filter = filter.map(|f| self.expr(f, Some(T::BOOL), env));
                let body = self.expr(&q.body, Some(T::BOOL), env);
                env.names.truncate(before);
                let q = Quantifier {
                    exists: q.exists,
                    names,
                    domain,
                    filter,
                    body,
                };
                at(ExprKind::Quantifier(Box::new(q)), T::BOOL, span)
            }
            other => panic!("not supported: {other:?}"),
        }
    }

    pub(super) fn if_else(
        &mut self,
        both: &ast::If,
        want: Option<TyId>,
        env: &mut Env,
        span: Span,
    ) -> Expr {
        let names = env.names.len();
        let cond = self.condition(&both.cond, env);
        let is_step = want == Some(T::VOID) || both.or_else.is_none();
        let then = self.block(&both.then, want, env, is_step);
        env.names.truncate(names);
        let or_else = both.or_else.as_ref();
        let or_else = or_else.map(|b| boxed(self.block(b, want, env, is_step)));
        let ty = match &or_else {
            Some(e) if then.ty == T::NEVER => e.ty,
            Some(_) => then.ty,
            None => T::VOID,
        };
        at(ExprKind::If(boxed(cond), boxed(then), or_else), ty, span)
    }

    pub(super) fn condition(&mut self, cond: &ast::Condition, env: &mut Env) -> Expr {
        let mut all = None;
        for part in &cond.parts {
            let part = match part {
                ast::ConditionPart::Expr(e) => self.expr(e, Some(T::BOOL), env),
                ast::ConditionPart::Let(pattern, value) => {
                    let value = self.expr(value, None, env);
                    let is_name = matches!(pattern.kind, ast::PatternKind::Name(_));
                    let pattern = match self.optional_of(Some(value.ty)) {
                        Some(inner) if is_name => {
                            Pattern::Some(Box::new(self.pattern(pattern, inner, env)))
                        }
                        _ => self.pattern(pattern, value.ty, env),
                    };
                    make(ExprKind::Is(boxed(value), Box::new(pattern)), T::BOOL)
                }
            };
            all = Some(match all {
                None => part,
                Some(all) => make(ExprKind::And(boxed(all), boxed(part)), T::BOOL),
            });
        }
        all.expect("a condition")
    }

    pub(super) fn string(&mut self, parts: &[ast::StrPart], env: &mut Env, span: Span) -> Expr {
        let mut all: Vec<Expr> = parts
            .iter()
            .map(|part| match part {
                ast::StrPart::Text(text) => at(
                    ExprKind::Const(Const::Str(text.as_str().into())),
                    T::STR,
                    span,
                ),
                ast::StrPart::Expr(e) => {
                    let value = self.expr(e, None, env);
                    if value.ty == T::STR {
                        return value;
                    }
                    let to_text = ExprKind::Convert(Conversion::ToString, boxed(value));
                    at(to_text, T::STR, span)
                }
            })
            .collect();
        match all.len() {
            0 => at(ExprKind::Const(Const::Str("".into())), T::STR, span),
            1 => all.remove(0),
            _ => at(ExprKind::Concat(all), T::STR, span),
        }
    }

    /// What a name stands for. A value of a type with a condition is used as one of the type that it narrows.
    pub(super) fn variable(&mut self, name: Symbol, env: &mut Env, span: Span) -> Option<Expr> {
        let value = self.raw_variable(name, env, span)?;
        Some(match *self.base(value.ty) {
            Ty::Refined(id) => {
                let base = self.b.program.refined[id].base;
                let kind = ExprKind::Convert(Conversion::Refine, boxed(value));
                at(kind, base, span)
            }
            _ => value,
        })
    }

    fn raw_variable(&mut self, name: Symbol, env: &mut Env, span: Span) -> Option<Expr> {
        if let Some((_, id)) = env.names.iter().rev().find(|(n, _)| *n == name) {
            return Some(at(ExprKind::Local(*id), env.locals[*id].ty, span));
        }
        if let Some((comp, _)) = env.comp {
            if let Some(cell) = self.cell(name, env) {
                return Some(at(ExprKind::Cell(cell), self.cell_ty(comp, cell), span));
            }
            if matches!(name.as_str(), "dark" | "reduced_motion") {
                let kind = CellKind::Environment(name);
                let cell = self.made_cell(comp, name.as_str(), T::BOOL, kind);
                return Some(at(ExprKind::Cell(cell), T::BOOL, span));
            }
        }
        let mut themes = self.b.program.themes.iter();
        if let Some(theme) = themes.position(|theme| theme.name == name) {
            let ty = self.opaque(Symbol::new("Theme"));
            return Some(at(ExprKind::Const(Const::Int(theme as i128)), ty, span));
        }
        let global = *self.globals.get(&name)?;
        let ty = self.b.program.globals[global].ty;
        Some(at(ExprKind::Global(global), ty, span))
    }

    /// A cell by name: of the blocks around, the inner ones first, or a member.
    pub(super) fn cell(&self, name: Symbol, env: &Env) -> Option<CellId> {
        let (comp, block) = env.comp?;
        let comp = &self.b.program.comps[comp];
        let mut block = Some(block);
        while let Some(id) = block {
            let mut cells = comp.cells.iter_enumerated();
            let found = cells.rfind(|(_, c)| c.name == name && c.block == Some(id));
            if let Some((cell, _)) = found {
                return Some(cell);
            }
            block = comp.blocks[id].parent;
        }
        comp.member(name)
    }

    /// The cell for something that every component has.
    pub(super) fn made_cell(
        &mut self,
        comp: CompId,
        name: &str,
        ty: TyId,
        kind: CellKind,
    ) -> CellId {
        let known = self.b.program.comps[comp].member(name.into());
        known.unwrap_or_else(|| self.b.cell(comp, name, ty, kind))
    }

    /// `Type.name`, `space.lg`, `self.width`, `person.name`, `v.left`
    pub(super) fn member(
        &mut self,
        object: &ast::Expr,
        name: Symbol,
        env: &mut Env,
        span: Span,
    ) -> Expr {
        if let E::Name(of) = object.kind
            && self.variable(of, env, span).is_none()
        {
            if let Some(ty) = self.types.get(&of).copied() {
                return self.case(ty, name, None, env, span);
            }
            let token = format!("{of}.{name}");
            let tokens = &self.b.program.tokens;
            let known = tokens.iter_enumerated();
            let known = known.into_iter().find(|(_, t)| t.name == token.as_str());
            if let Some((id, ty)) = known.map(|(id, t)| (id, t.ty)) {
                return at(ExprKind::Token(id), ty, span);
            }
            if of == "window" {
                let kind = CellKind::Environment(token.as_str().into());
                let comp = env.comp.expect("a component").0;
                let cell = self.made_cell(comp, &token, T::PX, kind);
                return at(ExprKind::Cell(cell), T::PX, span);
            }
            panic!("nothing is called `{token}`");
        }
        if matches!(object.kind, E::SelfValue) && !env.is_spec {
            let kind = match name.as_str() {
                "width" => CellKind::SelfWidth,
                "height" => CellKind::SelfHeight,
                _ => panic!("self.{name}"),
            };
            let comp = env.comp.expect("a component").0;
            let cell = self.made_cell(comp, &format!("self.{name}"), T::PX, kind);
            return at(ExprKind::Cell(cell), T::PX, span);
        }
        let object = self.expr(object, None, env);
        match self.base(object.ty).clone() {
            Ty::ViewRef => {
                let ty = self.fact_ty(name.as_str());
                at(ExprKind::SpecAttr(boxed(object), name), ty, span)
            }
            Ty::Struct(id, _) => {
                let (index, ty) = self.field(id, name);
                at(ExprKind::Field(boxed(object), index), ty, span)
            }
            Ty::Tuple(parts) => {
                let index: usize = name.as_str().parse().expect("a position");
                let ty = parts[index];
                at(ExprKind::Field(boxed(object), index as u32), ty, span)
            }
            Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Str => {
                let kind = match self.base(object.ty) {
                    Ty::List(_) => "list",
                    Ty::Set(_) => "set",
                    Ty::Map(..) => "map",
                    _ => "string",
                };
                let count = self.intrinsic(&format!("{kind}.count"), &[object.ty], T::INT);
                let ty = object.ty;
                let count = at(
                    ExprKind::Call(count, Vec::new(), vec![object]),
                    T::INT,
                    span,
                );
                match name.as_str() {
                    "count" => count,
                    "is_empty" => {
                        let zero = make(ExprKind::Const(Const::Int(0)), T::INT);
                        let kind = ExprKind::Binary(BinaryOp::Eq, boxed(count), boxed(zero));
                        at(kind, T::BOOL, span)
                    }
                    _ => panic!("{:?}.{name}", self.base(ty)),
                }
            }
            other => panic!("{other:?}.{name}"),
        }
    }

    pub(super) fn field(&self, id: StructId, name: Symbol) -> (u32, TyId) {
        let fields = &self.b.program.structs[id].fields;
        let index = fields.iter().position(|f| f.name == name);
        let index = index.unwrap_or_else(|| panic!("no field {name}"));
        (index as u32, fields[index].ty)
    }

    /// The type of what a spec can ask a view.
    pub(super) fn fact_ty(&mut self, name: &str) -> TyId {
        match name {
            "left" | "top" | "right" | "bottom" | "width" | "height" | "natural_width"
            | "natural_height" => T::PX,
            "index" => T::INT,
            "parent" => T::VIEW_REF,
            "children" | "descendants" | "texts" | "images" | "controls" => {
                self.b.list(T::VIEW_REF)
            }
            "overflow" => self.types[&Symbol::new("Overflow")],
            "role" => {
                let role = self.types[&Symbol::new("Role")];
                self.b.optional(role)
            }
            "label" => T::STR,
            "contrast" => T::FLOAT,
            "visible" | "reachable_by_keyboard" => T::BOOL,
            "update_time" => T::DURATION,
            "memory" => T::BYTES,
            // What only the state graph knows.
            "states" | "transitions" => self.b.list(T::VIEW_REF),
            _ => panic!("views have no `{name}`"),
        }
    }

    /// A case of an enum, or a constant of a type.
    pub(super) fn case(
        &mut self,
        ty: TyId,
        name: Symbol,
        args: Option<&[ast::Arg]>,
        env: &mut Env,
        span: Span,
    ) -> Expr {
        let ty = self.optional_of(Some(ty)).unwrap_or(ty);
        let Ty::Enum(id, _) = *self.base(ty) else {
            panic!("`.{name}` of {:?}", self.base(ty))
        };
        if name == "fill" && self.named(ty, "Extent") {
            let one = make(ExprKind::Const(Const::Float(1.0)), T::FR);
            return at(ExprKind::Variant(2, vec![one]), ty, span);
        }
        if name == "clear" && self.named(ty, "Paint") {
            let clear = make(ExprKind::Const(Const::Color(0)), T::COLOR);
            return at(ExprKind::Variant(0, vec![clear]), ty, span);
        }
        // `Tracks.fit` and `Tracks.fill` are functions that make these cases.
        let is_tracks = self.named(ty, "Tracks");
        let name = match name.as_str() {
            "fit" if is_tracks => "fitting".into(),
            "fill" if is_tracks => "filling".into(),
            _ => name,
        };
        let cases = &self.b.program.enums[id].cases;
        let tag = cases.iter().position(|c| c.name == name);
        let tag = tag.unwrap_or_else(|| panic!("no case {name}"));
        let payload: Vec<TyId> = cases[tag].payload.iter().map(|(_, ty)| *ty).collect();
        let args = args.unwrap_or_default().iter();
        let args = args.zip(payload).map(|(arg, ty)| {
            let ast::ArgKind::Value { value, .. } = &arg.kind else {
                panic!("a value")
            };
            self.expr(value, Some(ty), env)
        });
        let mut args: Vec<Expr> = args.collect();
        // `most` can be left out.
        if is_tracks && args.len() == 1 && tag % 2 == 1 {
            args.push(at(ExprKind::Const(Const::Int(0)), T::INT, span));
        }
        at(ExprKind::Variant(tag as u32, args), ty, span)
    }

    pub(super) fn binary(
        &mut self,
        op: ast::BinaryOp,
        a: &ast::Expr,
        b: &ast::Expr,
        want: Option<TyId>,
        env: &mut Env,
        span: Span,
    ) -> Expr {
        use ast::BinaryOp as B;
        if let B::And | B::Or = op {
            let a = self.expr(a, Some(T::BOOL), env);
            let b = self.expr(b, Some(T::BOOL), env);
            let kind = match op {
                B::And => ExprKind::And(boxed(a), boxed(b)),
                _ => ExprKind::Or(boxed(a), boxed(b)),
            };
            return at(kind, T::BOOL, span);
        }
        if op == B::In {
            let E::Range {
                exclusive,
                start,
                end,
            } = &b.kind
            else {
                panic!("`in` needs a range")
            };
            let end_op = if *exclusive { B::Lt } else { B::Le };
            let from = self.binary(B::Le, start, a, None, env, span);
            let to = self.binary(end_op, a, end, None, env, span);
            return at(ExprKind::And(boxed(from), boxed(to)), T::BOOL, span);
        }
        if op == B::Coalesce {
            // `match a { case some(x) => x  case none => b }`
            let a = self.expr(a, None, env);
            let ty = self.optional_of(Some(a.ty)).expect("an optional");
            let b = self.expr(b, Some(ty), env);
            let x = env.local("it".into(), ty, false);
            env.names.pop();
            let arms = vec![
                Arm {
                    pattern: Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(x)))),
                    guard: None,
                    body: make(ExprKind::Local(x), ty),
                },
                Arm {
                    pattern: Pattern::None,
                    guard: None,
                    body: b,
                },
            ];
            return at(ExprKind::Match(boxed(a), arms), ty, span);
        }
        let ir = match op {
            B::Eq => BinaryOp::Eq,
            B::Ne => BinaryOp::Ne,
            B::Lt => BinaryOp::Lt,
            B::Le => BinaryOp::Le,
            B::Gt => BinaryOp::Gt,
            B::Ge => BinaryOp::Ge,
            B::Add => BinaryOp::Add,
            B::Sub => BinaryOp::Sub,
            B::Mul => BinaryOp::Mul,
            B::Div => BinaryOp::Div,
            B::Rem => BinaryOp::Rem,
            B::BitAnd => BinaryOp::BitAnd,
            B::BitOr => BinaryOp::BitOr,
            B::BitXor => BinaryOp::BitXor,
            B::Shl => BinaryOp::Shl,
            B::Shr => BinaryOp::Shr,
            _ => panic!("{op:?}"),
        };
        let compares = op.precedence() == B::Eq.precedence();
        let is_number = |ty: &TyId| matches!(self.base(*ty), Ty::Int(_) | Ty::Float | Ty::Dim(_));
        let wanted = want.filter(|ty| !compares && is_number(ty));
        // A literal takes the type of the other side.
        let untyped = |e: &ast::Expr| {
            matches!(
                &e.kind,
                E::Number(ast::Number { unit: None, .. }) | E::Implied(_) | E::None | E::List(_)
            )
        };
        let (a, b) = if untyped(a) && !untyped(b) {
            let b = self.expr(b, wanted, env);
            (self.expr(a, Some(b.ty), env), b)
        } else {
            let a = self.expr(a, wanted, env);
            let is_dim = matches!(self.base(a.ty), Ty::Dim(_));
            let of_b = match op {
                B::Mul | B::Div if is_dim && untyped(b) => T::FLOAT,
                B::Shl | B::Shr => T::INT,
                _ => a.ty,
            };
            let keep = is_dim && matches!(op, B::Mul | B::Div) && !untyped(b);
            let b = self.expr(b, (!keep).then_some(of_b), env);
            (a, b)
        };
        let mut e = mosaic_ir::builder::binary(ir, a, b);
        e.span = span;
        e
    }

    pub(super) fn pattern(&mut self, p: &ast::Pattern, ty: TyId, env: &mut Env) -> Pattern {
        use ast::PatternKind as P;
        match &p.kind {
            P::Any => Pattern::Any,
            P::Name(name) => {
                if let Ty::Enum(id, _) = self.base(ty)
                    && let cases = &self.b.program.enums[*id].cases
                    && let Some(tag) = cases.iter().position(|c| c.name == *name)
                {
                    let parts = vec![Pattern::Any; cases[tag].payload.len()];
                    return Pattern::Variant(tag as u32, parts);
                }
                Pattern::Bind(match env.binds {
                    Some(block) => {
                        let comp = env.comp.expect("a component").0;
                        let cell =
                            self.b
                                .block_cell(comp, block, name.as_str(), ty, CellKind::Bound);
                        PatternVar::Cell(cell)
                    }
                    None => PatternVar::Local(env.local(*name, ty, false)),
                })
            }
            P::Case { name, args, .. } => {
                let args = args.as_deref();
                match (self.base(ty).clone(), name.name.as_str()) {
                    (Ty::Optional(_), "none") => Pattern::None,
                    (Ty::Optional(inner), "some") => {
                        let inner = args.map_or(Pattern::Any, |a| self.pattern(&a[0], inner, env));
                        Pattern::Some(Box::new(inner))
                    }
                    (Ty::Optional(inner), _) => {
                        Pattern::Some(Box::new(self.pattern(p, inner, env)))
                    }
                    (Ty::Enum(id, _), name) => {
                        let cases = &self.b.program.enums[id].cases;
                        let tag = cases.iter().position(|c| c.name == name);
                        let tag = tag.unwrap_or_else(|| panic!("no case {name}"));
                        let payload: Vec<_> = cases[tag].payload.iter().map(|p| p.1).collect();
                        let parts = payload.into_iter().enumerate().map(|(i, ty)| match args {
                            Some(args) => self.pattern(&args[i], ty, env),
                            None => Pattern::Any,
                        });
                        Pattern::Variant(tag as u32, parts.collect())
                    }
                    other => panic!("a case of {other:?}"),
                }
            }
            P::Literal(e) => match &e.kind {
                E::None => Pattern::None,
                _ => Pattern::Const(self.literal(e, ty)),
            },
            P::Range {
                exclusive,
                start,
                end,
            } => Pattern::Range(self.literal(start, ty), self.literal(end, ty), *exclusive),
            P::Tuple(parts) => {
                let Ty::Tuple(tys) = self.base(ty).clone() else {
                    panic!("a tuple")
                };
                let parts = parts.iter().zip(tys);
                Pattern::Tuple(parts.map(|(p, ty)| self.pattern(p, ty, env)).collect())
            }
            P::Or(all) => Pattern::Or(all.iter().map(|p| self.pattern(p, ty, env)).collect()),
            P::Error => panic!("a broken pattern"),
        }
    }

    pub(super) fn literal(&mut self, e: &ast::Expr, ty: TyId) -> Const {
        let value = self.expr(e, Some(ty), &mut Env::default());
        match value.kind {
            ExprKind::Const(c) => c,
            ExprKind::Unary(UnaryOp::Neg, inner) => match inner.kind {
                ExprKind::Const(Const::Int(v)) => Const::Int(-v),
                ExprKind::Const(Const::Float(v)) => Const::Float(-v),
                other => panic!("not a literal: {other:?}"),
            },
            other => panic!("not a literal: {other:?}"),
        }
    }
}
