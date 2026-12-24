//! Statements and functions.

use mosaic_base::Symbol;

use super::lexer::Kind;
use super::{Parser, Problem, Result};
use crate::js::tree::{Binding, Expr, For, ForOf, Func, FuncKind, Let, Prop, Stmt, StmtKind, Try};

impl Parser<'_> {
    /// What stands in braces.
    pub(super) fn block(&mut self) -> Result<Vec<Stmt>> {
        self.expect("{")?;
        let mut stmts = Vec::new();
        while !self.is("}") {
            if !self.take(";")? {
                stmts.push(self.statement()?);
            }
        }
        self.expect("}")?;
        Ok(stmts)
    }

    /// A block, or a single statement.
    pub(super) fn body(&mut self) -> Result<Vec<Stmt>> {
        if self.is("{") {
            self.block()
        } else if self.take(";")? {
            Ok(Vec::new())
        } else {
            Ok(vec![self.statement()?])
        }
    }

    pub(super) fn statement(&mut self) -> Result<Stmt> {
        if self.is("{") {
            return Ok(Stmt::new(StmtKind::Block(self.block()?)));
        }
        if self.token.kind != Kind::Word {
            return self.expression_statement();
        }
        let kind = match self.token.text {
            "const" | "let" => {
                let decl = self.declaration()?;
                self.end()?;
                decl
            }
            "return" => {
                self.next()?;
                let nothing = self.is(";") || self.is("}") || self.token.after_line;
                let value = if nothing {
                    None
                } else {
                    Some(self.expression()?)
                };
                self.end()?;
                StmtKind::Return(value)
            }
            "throw" => {
                self.next()?;
                let value = self.expression()?;
                self.end()?;
                StmtKind::Throw(value)
            }
            "if" => {
                self.next()?;
                let test = self.in_parens()?;
                let then = self.body()?;
                let or_else = if self.take_word("else")? {
                    self.body()?
                } else {
                    Vec::new()
                };
                StmtKind::If(test, then, or_else)
            }
            "for" => self.for_loop()?,
            "while" => {
                self.next()?;
                StmtKind::While(self.in_parens()?, self.body()?)
            }
            "do" => {
                self.next()?;
                let body = self.body()?;
                self.expect_word("while")?;
                let test = self.in_parens()?;
                self.take(";")?;
                StmtKind::DoWhile(body, test)
            }
            word @ ("break" | "continue") => {
                self.next()?;
                let label = if self.token.kind == Kind::Word && !self.token.after_line {
                    let name = self.name()?;
                    let label = self.labels.iter().rev().find(|(n, _)| *n == name);
                    Some(label.ok_or_else(|| self.problem("a label"))?.1)
                } else {
                    None
                };
                self.end()?;
                if word == "break" {
                    StmtKind::Break(label)
                } else {
                    StmtKind::Continue(label)
                }
            }
            "try" => self.try_statement()?,
            _ => return self.expression_statement(),
        };
        Ok(Stmt::new(kind))
    }

    pub(super) fn expression_statement(&mut self) -> Result<Stmt> {
        let e = self.expression()?;
        if let Expr::Global(name) = e
            && self.take(":")?
        {
            let label = self.vars.add(name);
            self.labels.push((name, label));
            let body = self.statement()?;
            self.labels.pop();
            return Ok(Stmt::new(StmtKind::Label(label, Box::new(body))));
        }
        self.end()?;
        Ok(Stmt::expr(e))
    }

    pub(super) fn in_parens(&mut self) -> Result<Expr> {
        self.expect("(")?;
        let e = self.expression()?;
        self.expect(")")?;
        Ok(e)
    }

    /// `const a = 1, b = 2`, without what follows.
    pub(super) fn declaration(&mut self) -> Result<StmtKind> {
        let kind = if self.next()?.text == "const" {
            Let::Const
        } else {
            Let::Let
        };
        let mut parts = Vec::new();
        loop {
            let name = self.primary()?;
            let name = self.binding(name)?;
            let value = if self.take("=")? {
                Some(self.assignment()?)
            } else {
                None
            };
            parts.push((name, value));
            if !self.take(",")? {
                return Ok(StmtKind::Let(kind, parts));
            }
        }
    }

    pub(super) fn for_loop(&mut self) -> Result<StmtKind> {
        self.next()?;
        let waits = self.take_word("await")?;
        self.expect("(")?;
        let first = if self.is(";") {
            None
        } else if self.is_word("const") || self.is_word("let") {
            // `in` would belong to the value.
            let start = self.lexer.clone();
            let token = self.token;
            let kind = if self.next()?.text == "const" {
                Let::Const
            } else {
                Let::Let
            };
            let name = self.primary()?;
            if self.is_word("of") || self.is_word("in") {
                let keys = self.next()?.text == "in";
                let item = self.binding(name)?;
                let items = self.expression()?;
                self.expect(")")?;
                return Ok(StmtKind::ForOf(Box::new(ForOf {
                    kind,
                    item,
                    items,
                    keys,
                    waits,
                    body: self.body()?,
                })));
            }
            self.lexer = start;
            self.token = token;
            Some(Stmt::new(self.declaration()?))
        } else {
            Some(Stmt::expr(self.expression()?))
        };
        self.expect(";")?;
        let test = if self.is(";") {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(";")?;
        let next = if self.is(")") {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(")")?;
        Ok(StmtKind::For(Box::new(For {
            first,
            test,
            next,
            body: self.body()?,
        })))
    }

    pub(super) fn try_statement(&mut self) -> Result<StmtKind> {
        self.next()?;
        let body = self.block()?;
        let catch = if self.take_word("catch")? {
            let name = if self.take("(")? {
                let name = self.primary()?;
                self.expect(")")?;
                Some(self.binding(name)?)
            } else {
                None
            };
            Some((name, self.block()?))
        } else {
            None
        };
        let finally = if self.take_word("finally")? {
            Some(self.block()?)
        } else {
            None
        };
        Ok(StmtKind::Try(Box::new(Try {
            body,
            catch,
            finally,
        })))
    }

    // Functions

    /// `async function* name(…) { … }`, from `function` on.
    pub(super) fn function(&mut self) -> Result<(Option<Symbol>, Func)> {
        self.expect_word("function")?;
        let kind = if self.take("*")? {
            FuncKind::Generator
        } else {
            FuncKind::Function
        };
        let name = if self.is("(") {
            None
        } else {
            Some(self.name()?)
        };
        let mut func = Func {
            kind,
            ..Func::default()
        };
        self.expect("(")?;
        let params = self.arguments()?;
        self.parameters(params, &mut func)?;
        func.body = self.block()?;
        Ok((name, func))
    }

    /// Turns what was read as arguments into parameters.
    pub(super) fn parameters(&mut self, params: Vec<Expr>, func: &mut Func) -> Result<()> {
        for param in params {
            match param {
                Expr::Spread(name) => match self.binding(*name)? {
                    Binding::Var(var) => func.rest = Some(var),
                    _ => return Err(self.problem("a name after `...`")),
                },
                Expr::Assign(None, sides) => {
                    let (name, default) = *sides;
                    func.params.push((self.binding(name)?, Some(default)));
                }
                name => func.params.push((self.binding(name)?, None)),
            }
        }
        Ok(())
    }

    /// Turns an expression into the names that it stands for in a declaration.
    pub(super) fn binding(&mut self, e: Expr) -> Result<Binding> {
        let with_default = |p: &mut Self, e: Expr| match e {
            Expr::Assign(None, sides) => {
                let (name, default) = *sides;
                Ok::<_, Problem>((p.binding(name)?, Some(default)))
            }
            name => Ok((p.binding(name)?, None)),
        };
        Ok(match e {
            Expr::Global(name) => Binding::Var(self.vars.add(name)),
            Expr::Array(items) => {
                let mut parts = Vec::new();
                let mut rest = None;
                for item in items {
                    match item {
                        Expr::Hole => parts.push(None),
                        Expr::Spread(name) => match self.binding(*name)? {
                            Binding::Var(var) => rest = Some(var),
                            _ => return Err(self.problem("a name after `...`")),
                        },
                        item => parts.push(Some(with_default(self, item)?)),
                    }
                }
                Binding::Array(parts, rest)
            }
            Expr::Object(props) => {
                let mut parts = Vec::new();
                for prop in props {
                    let Prop::Named(name, value) = prop else {
                        return Err(self.problem("names in `{ … }`"));
                    };
                    let (inner, default) = with_default(self, value)?;
                    parts.push((name, inner, default));
                }
                Binding::Object(parts)
            }
            _ => return Err(self.problem("something that can be declared")),
        })
    }

    /// What follows `=>`.
    pub(super) fn arrow(&mut self, params: Vec<Expr>, is_async: bool) -> Result<Expr> {
        let mut func = Func {
            is_async,
            ..Func::default()
        };
        self.parameters(params, &mut func)?;
        func.body = if self.is("{") {
            self.block()?
        } else {
            vec![Stmt::new(StmtKind::Return(Some(self.assignment()?)))]
        };
        Ok(func.into())
    }
}
