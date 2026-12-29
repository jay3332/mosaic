//! Which variables a piece of code may assign, found before it is checked.

use mosaic_base::Symbol;
use mosaic_syntax::ast::{self, ArgKind, ExprKind, StmtKind, StrPart};

use crate::hash::Set;

/// What a piece of code may change.
#[derive(Default, Debug)]
pub(super) struct Assigned {
    /// The names of places: the variable, or nothing for `self`, and the fields that follow.
    pub places: Vec<(Option<Symbol>, Vec<Symbol>)>,
    /// All of `self`.
    pub is_self: bool,
    /// There is an `await`.
    pub waits: bool,
    /// There is a `spawn`.
    pub spawns: bool,
    /// There is a `return` with a value, or a `go`, which gives one in a handler for keys.
    pub returns: bool,
    /// Something may leave the function from here: `return`, `e?` or `go`.
    pub leaves: bool,
    /// There is a `go`.
    pub goes: bool,
    /// Names of what is called.
    pub calls: Vec<Symbol>,
    /// Something without a name is called, as in `acts[0]()`.
    pub calls_value: bool,
    /// Looks into lambdas too, because what gets one may call it.
    pub with_lambdas: bool,
    /// Every name that is used by itself, with that of what is called. Only [`Self::with_lambdas`].
    pub names: Vec<Symbol>,
    /// Two names with a dot between them, as in `books.sort`: it can be a function of another file. Only [`Self::with_lambdas`].
    pub members: Vec<(Symbol, Symbol)>,
}

impl Assigned {
    /// Whether it names or calls one of these functions. A function can also get another name first, as in `let act = zap`. `is_own` says
    /// which names are something else, because they belong to the component.
    pub fn uses(&self, functions: &Set<Symbol>, is_own: impl Fn(Symbol) -> bool) -> bool {
        let is_one = |name: Symbol| functions.contains(&name);
        self.calls.iter().any(|name| is_one(*name))
            || (self.names.iter()).any(|name| is_one(*name) && !is_own(*name))
            || (self.members.iter()).any(|(of, name)| is_one(*name) && !is_own(*of))
    }

    /// Looks through a block. `mutating` has the names of all mutating functions.
    pub fn in_block(&mut self, block: &ast::Block, mutating: &Set<Symbol>) {
        for stmt in &block.stmts {
            self.stmt(stmt, mutating);
        }
    }

    fn stmt(&mut self, stmt: &ast::Stmt, m: &Set<Symbol>) {
        match &stmt.kind {
            StmtKind::Let { value, or_else, .. } => {
                self.expr(value, m);
                if let Some(block) = or_else {
                    self.in_block(block, m);
                }
            }
            StmtKind::Assign { target, value, .. } => {
                self.place(target);
                self.expr(target, m);
                self.expr(value, m);
            }
            StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => self.expr(e, m),
            StmtKind::Return(value) => {
                self.leaves = true;
                if let Some(value) = value {
                    self.returns = true;
                    self.expr(value, m);
                }
            }
            StmtKind::While(condition, body) => {
                self.condition(condition, m);
                self.in_block(body, m);
            }
            StmtKind::For { iter, body, .. } => {
                self.expr(iter, m);
                self.in_block(body, m);
            }
            StmtKind::Provide { value, body, .. } => {
                self.expr(value, m);
                self.in_block(body, m);
            }
            StmtKind::Go(_) => (self.returns, self.leaves, self.goes) = (true, true, true),
            StmtKind::Break | StmtKind::Continue => {}
        }
    }

    /// Looks through the conditions of a loop.
    pub fn condition(&mut self, condition: &ast::Condition, m: &Set<Symbol>) {
        for part in &condition.parts {
            match part {
                ast::ConditionPart::Expr(e) | ast::ConditionPart::Let(_, e) => self.expr(e, m),
            }
        }
    }

    /// Notes a place with the variable that it starts with.
    fn place(&mut self, mut e: &ast::Expr) {
        let mut fields = Vec::new();
        let root = loop {
            match &e.kind {
                ExprKind::Member {
                    object,
                    name,
                    optional,
                } => {
                    // What is in an optional value isn't a field of it.
                    if *optional {
                        fields.clear();
                    } else {
                        fields.push(name.name);
                    }
                    e = object;
                }
                ExprKind::Index(object, _) => {
                    // A new item changes the whole list.
                    fields.clear();
                    e = object;
                }
                ExprKind::Paren(object) => e = object,
                ExprKind::Name(name) => break Some(*name),
                ExprKind::SelfValue => break None,
                _ => return,
            }
        };
        fields.reverse();
        self.places.push((root, fields));
    }

    /// Looks through an expression.
    pub fn expr(&mut self, e: &ast::Expr, m: &Set<Symbol>) {
        match &e.kind {
            ExprKind::Number(_)
            | ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Char(_)
            | ExprKind::Color(_)
            | ExprKind::SelfValue
            | ExprKind::Implied(_)
            // What a view does happens later.
            | ExprKind::Views(_)
            | ExprKind::Render(_)
            | ExprKind::Error => {}
            ExprKind::Name(name) => {
                if self.with_lambdas {
                    self.names.push(*name);
                }
            }
            // This happens later, too, and to copies, if nothing calls it before.
            ExprKind::Lambda(lambda) => {
                if self.with_lambdas {
                    self.waits |= lambda.is_async;
                    self.expr(&lambda.body, m);
                }
            }
            ExprKind::Str(parts) => {
                for part in parts {
                    if let StrPart::Expr(e) = part {
                        self.expr(e, m);
                    }
                }
            }
            ExprKind::List(items) | ExprKind::Tuple(items) => {
                items.iter().for_each(|e| self.expr(e, m));
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    self.expr(k, m);
                    self.expr(v, m);
                }
            }
            ExprKind::Paren(a)
            | ExprKind::Raw(a)
            | ExprKind::Unary(_, a)
            | ExprKind::Is(a, _) => self.expr(a, m),
            ExprKind::Member { object, name, .. } => {
                if let ExprKind::Name(of) = &object.kind
                    && self.with_lambdas
                {
                    self.members.push((*of, name.name));
                }
                self.expr(object, m);
            }
            ExprKind::Try(a) => {
                self.leaves = true;
                self.expr(a, m);
            }
            ExprKind::Await(a) => {
                self.waits = true;
                self.expr(a, m);
            }
            ExprKind::Spawn(a) => {
                self.spawns = true;
                self.expr(a, m);
            }
            ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
                self.expr(a, m);
                self.expr(b, m);
            }
            ExprKind::Range { start, end, .. } => {
                self.expr(start, m);
                self.expr(end, m);
            }
            ExprKind::Call(call) => {
                match &call.callee.kind {
                    ExprKind::Member { object, name, .. } => {
                        if m.contains(&name.name) {
                            self.place(object);
                        }
                        self.calls.push(name.name);
                        self.expr(object, m);
                        if let ExprKind::Name(service) = &object.kind {
                            self.calls.push(*service);
                        }
                    }
                    ExprKind::Name(name) => {
                        self.is_self |= m.contains(name);
                        self.calls.push(*name);
                        self.expr(&call.callee, m);
                    }
                    callee => {
                        self.calls_value |= !matches!(callee, ExprKind::Implied(_));
                        self.expr(&call.callee, m);
                    }
                }
                for arg in call.args.iter().flatten() {
                    if let ArgKind::Value { value, mode, .. } = &arg.kind {
                        if *mode == ast::ArgMode::Lent {
                            self.place(value);
                        }
                        self.expr(value, m);
                    }
                }
            }
            ExprKind::If(i) => {
                self.condition(&i.cond, m);
                self.in_block(&i.then, m);
                if let Some(block) = &i.or_else {
                    self.in_block(block, m);
                }
            }
            ExprKind::Match(ma) => {
                self.expr(&ma.value, m);
                for arm in &ma.arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, m);
                    }
                    self.in_block(&arm.body, m);
                }
            }
            ExprKind::Block(block) => self.in_block(block, m),
            ExprKind::Quantifier(q) => {
                self.expr(&q.domain, m);
                if let Some(filter) = &q.filter {
                    self.expr(filter, m);
                }
                self.expr(&q.body, m);
            }
        }
    }
}
