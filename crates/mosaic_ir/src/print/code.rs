//! Expressions, statements and patterns.

use super::*;

impl<'a> Printer<'a> {
    pub(super) fn code(&mut self, code: &'a Code) {
        if code.locals.is_empty() {
            self.expr(&code.expr);
        } else {
            self.with_locals(&code.locals, |p| p.expr(&code.expr));
        }
        self.cell_set(" deps", &code.deps);
    }

    /// An expression, in parentheses when it is made of several tokens that could be read differently.
    fn part(&mut self, e: &'a Expr) {
        let parens = matches!(
            e.kind,
            ExprKind::Binary(..)
                | ExprKind::And(..)
                | ExprKind::Or(..)
                | ExprKind::Unary(..)
                | ExprKind::Is(..)
                | ExprKind::If(..)
                | ExprKind::Match(..)
                | ExprKind::Quantifier(_)
                | ExprKind::SpecStateIs(..)
        ) || matches!(&e.kind, ExprKind::Convert(c, _) if is_cast(*c));
        if parens {
            self.out.push('(');
        }
        self.expr(e);
        if parens {
            self.out.push(')');
        }
    }

    fn call(&mut self, name: &str, args: &'a [Expr]) {
        put!(self, "{name}(");
        self.commas(args, |p, a| p.expr(a));
        self.out.push(')');
    }

    pub(super) fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Const(c) => self.constant(c, e.ty),
            ExprKind::Local(id) => self.local(*id),
            ExprKind::Cell(id) => self.cell(*id),
            ExprKind::Global(id) => put!(self, "{}#{}", self.program.globals[*id].name, id.0),
            ExprKind::Token(id) => put!(self, "{}", self.program.tokens[*id].name),
            ExprKind::Unary(op, a) => {
                self.out.push(match op {
                    UnaryOp::Not => '!',
                    UnaryOp::Neg => '-',
                });
                let negative = match &a.kind {
                    ExprKind::Const(Const::Int(i)) => *i < 0,
                    ExprKind::Const(Const::Float(f)) => f.is_sign_negative(),
                    _ => false,
                };
                if negative {
                    self.out.push('(');
                    self.expr(a);
                    self.out.push(')');
                } else {
                    self.part(a);
                }
            }
            ExprKind::Binary(op, a, b) => self.sides(a, operator(*op), b),
            ExprKind::And(a, b) => self.sides(a, "&&", b),
            ExprKind::Or(a, b) => self.sides(a, "||", b),
            ExprKind::Convert(c, a) if is_cast(*c) => {
                self.part(a);
                self.out.push_str(" as ");
                self.ty(e.ty);
            }
            ExprKind::Convert(c, a) => {
                self.call(
                    match c {
                        Conversion::FromNever => "never",
                        Conversion::ToString => "text",
                        Conversion::TextView => "view",
                        _ => "wrap",
                    },
                    std::slice::from_ref(a),
                );
            }
            ExprKind::Struct(fields) => {
                self.ty(e.ty);
                let names = match self.program.types.get(e.ty) {
                    Ty::Struct(id, _) => &self.program.structs[*id].fields[..],
                    _ => &[],
                };
                self.out.push('(');
                self.commas(fields.iter().enumerate(), |p, (i, value)| {
                    if let Some(field) = names.get(i) {
                        put!(p, "{}: ", field.name);
                    }
                    p.expr(value);
                });
                self.out.push(')');
            }
            ExprKind::Field(a, i) => {
                self.part(a);
                match self.program.types.get(a.ty) {
                    Ty::Struct(id, _) => match self.program.structs[*id].fields.get(*i as usize) {
                        Some(field) => put!(self, ".{}", field.name),
                        None => put!(self, ".?{i}"),
                    },
                    _ => put!(self, ".{i}"),
                }
            }
            ExprKind::Tuple(parts) => self.call("", parts),
            ExprKind::Variant(case, payload) => {
                self.case(e.ty, *case);
                if !payload.is_empty() {
                    self.call("", payload);
                }
            }
            ExprKind::None => self.out.push_str("none"),
            ExprKind::Some(a) => self.call("some", std::slice::from_ref(a)),
            ExprKind::List(items) => {
                if matches!(self.program.types.get(e.ty), Ty::Set(_)) {
                    self.out.push_str("set");
                }
                self.out.push('[');
                self.commas(items, |p, a| p.expr(a));
                self.out.push(']');
            }
            ExprKind::Map(entries) => {
                self.out.push('[');
                if entries.is_empty() {
                    self.out.push(':');
                }
                self.commas(entries, |p, (k, v)| {
                    p.expr(k);
                    p.out.push_str(": ");
                    p.expr(v);
                });
                self.out.push(']');
            }
            ExprKind::Concat(parts) => self.call("concat", parts),
            ExprKind::Call(func, args, values) => {
                self.func_name(*func);
                self.type_args(args);
                self.call("", values);
            }
            ExprKind::CallMut(func, args, place, values) => {
                self.func_name(*func);
                self.type_args(args);
                self.out.push_str("(inout ");
                self.place(place);
                for value in values {
                    self.out.push_str(", ");
                    self.expr(value);
                }
                self.out.push(')');
            }
            ExprKind::CallValue(callee, values) => {
                self.part(callee);
                self.call("", values);
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                self.out.push('<');
                self.ty(*self_ty);
                let of = &self.program.traits[*of];
                put!(self, " as {}", of.name);
                self.type_args(args);
                self.out.push_str(">.");
                match of.methods.get(*method as usize) {
                    Some(f) => self.func_name(*f),
                    None => put!(self, "?{method}"),
                }
                self.type_args(type_args);
                self.call("", values);
            }
            ExprKind::CallService(service, method, values) => {
                let service = &self.program.services[*service];
                put!(self, "{}.", service.name);
                match service.methods.get(*method as usize) {
                    Some(f) => self.func_name(*f),
                    None => put!(self, "?{method}"),
                }
                self.call("", values);
            }
            ExprKind::ServiceCell(service, i) => {
                let service = &self.program.services[*service];
                match service.cells.get(*i as usize) {
                    Some((name, _)) => put!(self, "{}.{name}", service.name),
                    None => put!(self, "{}.?{i}", service.name),
                }
            }
            ExprKind::Emit(event, values) => {
                let comp = self.comp.map(|c| &self.program.comps[c]);
                match comp.and_then(|c| c.events.get(*event as usize)) {
                    Some(event) => self.call(&format!("emit {}", event.name), values),
                    None => self.call(&format!("emit {event}"), values),
                }
            }
            ExprKind::Reload(cell) => {
                self.out.push_str("reload(");
                self.cell(*cell);
                self.out.push(')');
            }
            ExprKind::Known(cell) => {
                self.out.push_str("known(");
                self.cell(*cell);
                self.out.push(')');
            }
            ExprKind::Closure(func, captures) | ExprKind::Background(func, captures) => {
                let is_work = matches!(e.kind, ExprKind::Background(..));
                (self.out).push_str(if is_work { "background " } else { "closure " });
                self.func_name(*func);
                self.out.push('[');
                self.commas(captures, |p, a| p.expr(a));
                self.out.push(']');
            }
            ExprKind::Block(stmts, value) => {
                let items = stmts.iter().map(Ok).chain(value.iter().map(Err));
                self.braces(items, |p, item| match item {
                    Ok(stmt) => p.stmt(stmt),
                    Err(value) => p.expr(value),
                });
            }
            ExprKind::If(cond, then, or_else) => {
                self.out.push_str("if ");
                self.expr(cond);
                self.out.push_str(" then ");
                self.expr(then);
                if let Some(or_else) = or_else {
                    self.out.push_str(" else ");
                    self.expr(or_else);
                }
            }
            ExprKind::Match(value, arms) => {
                self.out.push_str("match ");
                self.expr(value);
                self.out.push(' ');
                self.braces(arms, |p, arm| {
                    p.pattern(&arm.pattern, value.ty);
                    if let Some(guard) = &arm.guard {
                        p.out.push_str(" if ");
                        p.expr(guard);
                    }
                    p.out.push_str(" => ");
                    p.expr(&arm.body);
                });
            }
            ExprKind::Is(value, pattern) => {
                self.part(value);
                self.out.push_str(" is ");
                self.pattern(pattern, value.ty);
            }
            ExprKind::Try { value, wrap } => {
                self.part(value);
                self.out.push('?');
                if let Some(wrap) = wrap {
                    put!(self, "[wrap {wrap}]");
                }
            }
            ExprKind::Await(a) => self.call("await", std::slice::from_ref(a)),
            ExprKind::Spawn(a) => self.call("spawn", std::slice::from_ref(a)),
            ExprKind::Panic(a) => self.call("panic", std::slice::from_ref(a)),
            ExprKind::CheckRefined(id, a) => {
                let name = format!("{}.from", self.program.refined[*id].name);
                self.call(&name, std::slice::from_ref(a));
            }
            ExprKind::ViewBlock(block) => put!(self, "block {}", block.0),
            ExprKind::MakeView(usage) => {
                self.out.push_str("make ");
                self.comp_use(usage);
            }
            ExprKind::MakeService(comp, props) => {
                put!(self, "make {}(", self.program.comps[*comp].path);
                self.props(*comp, props);
                self.out.push(')');
            }
            ExprKind::Json(op, a) => {
                self.out.push_str(match op {
                    JsonOp::Encode => "json.encode<",
                    JsonOp::Decode => "json.decode<",
                });
                self.ty(match op {
                    JsonOp::Encode => a.ty,
                    JsonOp::Decode => e.ty,
                });
                self.out.push('>');
                self.call("", std::slice::from_ref(a));
            }
            ExprKind::Render(render) => {
                put!(self, "render {}(", self.program.comps[render.comp].path);
                self.props(render.comp, &render.props);
                self.out.push(')');
                for (id, value) in &render.services {
                    put!(self, " with {} = ", self.program.services[*id].name);
                    self.expr(value);
                }
                for (id, value) in &render.contexts {
                    put!(self, " with {} = ", self.program.contexts[*id].name);
                    self.expr(value);
                }
                if let Some((width, height)) = &render.size {
                    self.out.push_str(" at (");
                    self.expr(width);
                    self.out.push_str(", ");
                    self.expr(height);
                    self.out.push(')');
                }
            }
            ExprKind::Quantifier(q) => {
                self.out
                    .push_str(if q.exists { "exists " } else { "forall " });
                self.commas(&q.names, |p, id| p.local(*id));
                self.out.push_str(" in ");
                self.expr(&q.domain);
                if let Some(filter) = &q.filter {
                    self.out.push_str(" where ");
                    self.expr(filter);
                }
                self.out.push_str(" { ");
                self.expr(&q.body);
                self.out.push_str(" }");
            }
            ExprKind::SpecAttr(a, name) => {
                self.part(a);
                put!(self, ".{name}");
            }
            ExprKind::SpecCall(a, name, args) => {
                self.part(a);
                self.call(&format!(".{name}"), args);
            }
            ExprKind::SpecSelf => self.out.push_str("self"),
            ExprKind::SpecStateIs(a, cell, pattern) => {
                self.part(a);
                self.out.push('.');
                self.cell(*cell);
                self.out.push_str(" is ");
                let ty = self.comp.map(|c| self.program.comps[c].cells[*cell].ty);
                self.pattern(pattern, ty.unwrap_or(TyId(0)));
            }
            ExprKind::Error => self.out.push_str("<error>"),
        }
    }

    fn props(&mut self, comp: CompId, props: &'a [(CellId, Expr)]) {
        self.commas(props, |p, (cell, value)| {
            p.cell_of(comp, *cell);
            p.out.push_str(": ");
            p.expr(value);
        });
    }

    fn sides(&mut self, a: &'a Expr, op: &str, b: &'a Expr) {
        self.part(a);
        put!(self, " {op} ");
        self.part(b);
    }

    fn case(&mut self, ty: TyId, case: u32) {
        match self.program.types.get(ty) {
            Ty::Enum(id, _) => match self.program.enums[*id].cases.get(case as usize) {
                Some(c) => put!(self, ".{}", c.name),
                None => put!(self, ".?{case}"),
            },
            _ => put!(self, ".{case}"),
        }
    }

    fn constant(&mut self, c: &Const, ty: TyId) {
        match c {
            Const::Bool(b) => put!(self, "{b}"),
            Const::Int(i) => {
                put!(self, "{i}");
                match self.program.types.get(ty) {
                    Ty::Int(IntTy::I32) | Ty::Error => {}
                    Ty::Int(int) => put!(self, ":{}", int.name()),
                    Ty::Dim(Dim::Bytes) => self.out.push('b'),
                    _ => {
                        self.out.push(':');
                        self.ty(ty);
                    }
                }
            }
            Const::Float(f) => {
                put!(self, "{f:?}");
                match self.program.types.get(ty) {
                    Ty::Float | Ty::Error => {}
                    Ty::Dim(Dim::Px) => self.out.push_str("px"),
                    Ty::Dim(Dim::Fr) => self.out.push_str("fr"),
                    Ty::Dim(Dim::Deg) => self.out.push_str("deg"),
                    Ty::Dim(Dim::Duration) => self.out.push_str("ms"),
                    Ty::Dim(Dim::Ratio) => self.out.push('x'),
                    _ => {
                        self.out.push(':');
                        self.ty(ty);
                    }
                }
            }
            Const::Char(c) => put!(self, "{c:?}"),
            Const::Str(s) => put!(self, "{:?}", s.as_str()),
            Const::Color(c) => put!(self, "#{c:08x}"),
            Const::Void => self.out.push_str("()"),
            Const::Bytes(bytes) => {
                self.out.push_str("bytes(");
                for byte in &**bytes {
                    put!(self, "{byte:02x}");
                }
                self.out.push(')');
            }
        }
    }

    fn place(&mut self, place: &'a Place) {
        match place.root {
            PlaceRoot::Local(id) => self.local(id),
            PlaceRoot::Cell(id) => self.cell(id),
        }
        for step in &place.path {
            match step {
                PlaceStep::Field(i) => put!(self, ".{i}"),
                PlaceStep::Index(e) => {
                    self.out.push('[');
                    self.expr(e);
                    self.out.push(']');
                }
                PlaceStep::Key(e) => {
                    self.out.push_str("[key ");
                    self.expr(e);
                    self.out.push(']');
                }
            }
        }
    }

    pub(super) fn pattern(&mut self, pattern: &Pattern, ty: TyId) {
        let inner = |i: usize| match self.program.types.get(ty) {
            Ty::Optional(t) => *t,
            Ty::Tuple(ts) => ts.get(i).copied().unwrap_or(TyId(0)),
            _ => TyId(0),
        };
        match pattern {
            Pattern::Any => self.out.push('_'),
            Pattern::Bind(PatternVar::Local(id)) => self.local(*id),
            Pattern::Bind(PatternVar::Cell(id)) => self.cell(*id),
            Pattern::Const(c) => self.constant(c, TyId(0)),
            Pattern::Range(a, b, exclusive) => {
                self.constant(a, TyId(0));
                self.out.push_str(if *exclusive { "..<" } else { ".." });
                self.constant(b, TyId(0));
            }
            Pattern::Variant(case, parts) => {
                self.case(ty, *case);
                if !parts.is_empty() {
                    let payload: Vec<TyId> = match self.program.types.get(ty) {
                        Ty::Enum(id, _) => self.program.enums[*id]
                            .cases
                            .get(*case as usize)
                            .map(|c| c.payload.iter().map(|(_, t)| *t).collect())
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    self.out.push('(');
                    self.commas(parts.iter().enumerate(), |p, (i, part)| {
                        p.pattern(part, payload.get(i).copied().unwrap_or(TyId(0)));
                    });
                    self.out.push(')');
                }
            }
            Pattern::None => self.out.push_str("none"),
            Pattern::Some(part) => {
                let ty = inner(0);
                self.out.push_str("some(");
                self.pattern(part, ty);
                self.out.push(')');
            }
            Pattern::Tuple(parts) => {
                let types: Vec<TyId> = (0..parts.len()).map(inner).collect();
                self.out.push('(');
                self.commas(parts.iter().zip(types), |p, (part, ty)| p.pattern(part, ty));
                self.out.push(')');
            }
            Pattern::Or(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(" | ");
                    }
                    self.pattern(part, ty);
                }
            }
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let(id, value) => {
                let mutable = self.locals.get(id.0 as usize).is_some_and(|l| l.mutable);
                self.out.push_str(if mutable { "var " } else { "let " });
                self.local(*id);
                self.out.push_str(" = ");
                self.expr(value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                self.out.push_str("let ");
                self.pattern(pattern, value.ty);
                self.out.push_str(" = ");
                self.expr(value);
                if let Some(or_else) = or_else {
                    self.out.push_str(" else ");
                    self.expr(or_else);
                }
            }
            StmtKind::Assign(place, value) => {
                self.place(place);
                self.out.push_str(" = ");
                self.expr(value);
            }
            StmtKind::AssignOp(op, place, value) => {
                self.place(place);
                put!(self, " {}= ", operator(*op));
                self.expr(value);
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Return(value) => {
                self.out.push_str("return");
                if let Some(value) = value {
                    self.out.push(' ');
                    self.expr(value);
                }
            }
            StmtKind::Break => self.out.push_str("break"),
            StmtKind::Continue => self.out.push_str("continue"),
            StmtKind::While(cond, body) => {
                self.out.push_str("while ");
                self.expr(cond);
                self.out.push(' ');
                self.expr(body);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.out.push_str("for ");
                self.pattern(pattern, TyId(0));
                self.out.push_str(" in ");
                match iter {
                    Iter::Value(value) => self.expr(value),
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    } => self.sides(start, if *exclusive { "..<" } else { ".." }, end),
                }
                self.out.push(' ');
                self.expr(body);
            }
            StmtKind::Defer(e) => {
                self.out.push_str("defer ");
                self.expr(e);
            }
            StmtKind::Expect(e) => {
                self.out.push_str("expect ");
                self.expr(e);
            }
        }
    }
}
