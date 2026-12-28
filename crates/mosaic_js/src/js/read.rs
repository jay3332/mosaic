//! Reads JavaScript: the sources of the runtime, which are written with this in mind. It knows the parts of the language that they use, and says so when it
//! finds another one.

mod lexer;
mod stmt;

use std::collections::HashMap;

use mosaic_base::{Span, Symbol};

use super::scope;
use super::tree::{Binary, Call, Expr, Func, FuncKind, Name, Prop, Stmt, Unary, Var, Vars};
use lexer::{Kind, Lexer, Token};

/// What is wrong, and where: a byte of the text.
pub type Problem = (usize, String);

type Result<T> = std::result::Result<T, Problem>;

/// A statement at the top of a module.
#[derive(Debug)]
pub struct TopLevel {
    /// The name that it declares.
    pub name: Symbol,
    /// Its value. Variables of the module and names of the browser are [`Expr::Global`] until they are [resolved](super::scope).
    pub value: Expr,
}

/// What a program by hand has at its top.
#[derive(Debug, Default)]
pub struct Program {
    /// `const a = …`
    pub items: Vec<TopLevel>,
    /// All else.
    pub stmts: Vec<Stmt>,
}

/// Reads a program: declarations and other statements. `import`s are skipped here too.
pub fn program(text: &str, vars: &mut Vars) -> Result<Program> {
    let mut p = Parser::new(text, vars)?;
    let mut found = Program::default();
    while p.token.kind != Kind::End {
        if p.take_word("import")? {
            while !p.is(";") {
                p.next()?;
            }
            p.expect(";")?;
            continue;
        }
        if !p.is_word("const") {
            let stmt = p.statement()?;
            found.stmts.push(stmt);
            continue;
        }
        p.next()?;
        loop {
            let name = p.name()?;
            p.expect("=")?;
            let value = p.assignment()?;
            found.items.push(TopLevel { name, value });
            if !p.take(",")? {
                break;
            }
        }
        p.expect(";")?;
    }
    Ok(found)
}

/// Reads the functions and constants of a module. `import`s are skipped, since all names of the runtime are different.
pub fn module(text: &str, vars: &mut Vars) -> Result<Vec<TopLevel>> {
    let mut p = Parser::new(text, vars)?;
    let mut found = Vec::new();
    while p.token.kind != Kind::End {
        if p.take_word("import")? {
            while !p.is(";") {
                p.next()?;
            }
            p.expect(";")?;
            continue;
        }
        // What only its own module uses needs no `export`.
        p.take_word("export")?;
        if p.is_word("function") {
            let (name, func) = p.function()?;
            let name = name.ok_or_else(|| p.problem("a name"))?;
            found.push(TopLevel {
                name,
                value: func.into(),
            });
            continue;
        }
        p.expect_word("const")?;
        let name = p.name()?;
        p.expect("=")?;
        let value = p.assignment()?;
        p.expect(";")?;
        found.push(TopLevel { name, value });
    }
    Ok(found)
}

/// Reads an expression that somebody else has written: names in it that aren't declared there are [`Expr::Global`], and all properties belong to
/// others.
pub fn expression(text: &str, vars: &mut Vars) -> Result<Expr> {
    single(text, vars, true)
}

/// Reads an expression that this crate has written: its properties are those of the runtime.
pub fn own_expression(text: &str, vars: &mut Vars) -> Result<Expr> {
    single(text, vars, false)
}

fn single(text: &str, vars: &mut Vars, is_foreign: bool) -> Result<Expr> {
    let mut p = Parser::new(text, vars)?;
    p.is_foreign = is_foreign;
    let mut found = p.assignment()?;
    if p.token.kind != Kind::End {
        return Err(p.problem("the end"));
    }
    scope::resolve(&mut found, &HashMap::new(), p.vars);
    Ok(found)
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    token: Token<'a>,
    /// Where the last token ended.
    before: usize,
    vars: &'a mut Vars,
    labels: Vec<(Symbol, Var)>,
    /// None of the properties are ours.
    is_foreign: bool,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, vars: &'a mut Vars) -> Result<Self> {
        let mut lexer = Lexer::new(text);
        let token = lexer.token()?;
        Ok(Self {
            lexer,
            token,
            before: 0,
            vars,
            labels: Vec::new(),
            is_foreign: false,
        })
    }

    fn prop_name(&self, text: &str) -> Name {
        let name = Name::new(text);
        Name {
            ours: name.ours && !self.is_foreign,
            ..name
        }
    }

    fn problem(&self, wanted: &str) -> Problem {
        (
            self.token.start,
            format!("expected {wanted}, found `{}`", self.token.text),
        )
    }

    fn next(&mut self) -> Result<Token<'a>> {
        self.before = self.lexer.at();
        let next = self.lexer.token()?;
        Ok(std::mem::replace(&mut self.token, next))
    }

    fn is(&self, sign: &str) -> bool {
        self.token.kind == Kind::Sign && self.token.text == sign
    }

    fn take(&mut self, sign: &str) -> Result<bool> {
        let found = self.is(sign);
        if found {
            self.next()?;
        }
        Ok(found)
    }

    fn expect(&mut self, sign: &str) -> Result<()> {
        if self.take(sign)? {
            Ok(())
        } else {
            Err(self.problem(&format!("`{sign}`")))
        }
    }

    fn is_word(&self, word: &str) -> bool {
        self.token.kind == Kind::Word && self.token.text == word
    }

    fn take_word(&mut self, word: &str) -> Result<bool> {
        let found = self.is_word(word);
        if found {
            self.next()?;
        }
        Ok(found)
    }

    fn expect_word(&mut self, word: &str) -> Result<()> {
        if self.take_word(word)? {
            Ok(())
        } else {
            Err(self.problem(&format!("`{word}`")))
        }
    }

    fn name(&mut self) -> Result<Symbol> {
        if self.token.kind != Kind::Word {
            return Err(self.problem("a name"));
        }
        Ok(Symbol::new(self.next()?.text))
    }

    /// The end of a statement: `;`, or nothing before `}` and at the end of a line.
    fn end(&mut self) -> Result<()> {
        if self.is("}") || self.token.kind == Kind::End || self.token.after_line {
            self.take(";")?;
            return Ok(());
        }
        self.expect(";")
    }

    // Expressions

    fn expression(&mut self) -> Result<Expr> {
        let first = self.assignment()?;
        if !self.is(",") {
            return Ok(first);
        }
        let mut parts = vec![first];
        while self.take(",")? {
            parts.push(self.assignment()?);
        }
        Ok(Expr::Seq(parts))
    }

    fn assignment(&mut self) -> Result<Expr> {
        if self.is_word("yield") {
            self.next()?;
            if self.take("*")? {
                return Ok(Expr::YieldAll(Box::new(self.assignment()?)));
            }
            let nothing = [")", "]", "}", ",", ";"].iter().any(|s| self.is(s));
            let value = if nothing {
                None
            } else {
                Some(Box::new(self.assignment()?))
            };
            return Ok(Expr::Yield(value));
        }
        let left = self.conditional()?;
        if self.token.kind != Kind::Sign {
            return Ok(left);
        }
        let op = match self.token.text {
            "=" => None,
            text => match text.strip_suffix('=').and_then(operator) {
                Some((op, _)) if !op.compares() => Some(op),
                _ => return Ok(left),
            },
        };
        self.next()?;
        let right = self.assignment()?;
        Ok(Expr::Assign(op, Box::new((left, right))))
    }

    fn conditional(&mut self) -> Result<Expr> {
        let test = self.binary(0)?;
        if !self.take("?")? {
            return Ok(test);
        }
        let then = self.assignment()?;
        self.expect(":")?;
        let or_else = self.assignment()?;
        // Not `Expr::cond`: here a value can be `null`.
        Ok(Expr::Cond(Box::new((test, then, or_else))))
    }

    fn binary(&mut self, least: u8) -> Result<Expr> {
        let mut left = self.unary()?;
        loop {
            let Some((op, level)) = operator(self.token.text) else {
                return Ok(left);
            };
            if level < least || self.token.kind == Kind::Text || self.token.kind == Kind::End {
                return Ok(left);
            }
            self.next()?;
            // `**` goes from right to left.
            let right = self.binary(if op == Binary::Pow { level } else { level + 1 })?;
            left = Expr::binary(op, left, right);
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        let op = match (self.token.kind, self.token.text) {
            (Kind::Sign, "!") => Unary::Not,
            (Kind::Sign, "-") => Unary::Neg,
            (Kind::Sign, "+") => Unary::Plus,
            (Kind::Sign, "~") => Unary::BitNot,
            (Kind::Word, "typeof") => Unary::Typeof,
            (Kind::Word, "void") => Unary::Void,
            (Kind::Word, "delete") => Unary::Delete,
            (Kind::Sign, sign @ ("++" | "--")) => {
                self.next()?;
                let of = Box::new(self.unary()?);
                return Ok(Expr::Update {
                    up: sign == "++",
                    prefix: true,
                    of,
                });
            }
            (Kind::Word, "await") => {
                self.next()?;
                return Ok(Expr::Await(Box::new(self.unary()?)));
            }
            _ => {
                let e = self.postfix()?;
                let sign = self.token.text;
                if self.token.kind == Kind::Sign && matches!(sign, "++" | "--") {
                    self.next()?;
                    return Ok(Expr::Update {
                        up: sign == "++",
                        prefix: false,
                        of: Box::new(e),
                    });
                }
                return Ok(e);
            }
        };
        self.next()?;
        let of = self.unary()?;
        Ok(match (op, of) {
            (Unary::Neg, Expr::Num(x)) => Expr::Num(-x),
            (Unary::Neg, Expr::Big(digits)) => {
                Expr::Big(Symbol::new(&format!("-{}", digits.as_str())))
            }
            (op, of) => Expr::Unary(op, Box::new(of)),
        })
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.token.kind != Kind::Sign {
                return Ok(e);
            }
            match self.token.text {
                "." => {
                    self.next()?;
                    e = e.named({
                        let text = self.next()?.text;
                        self.prop_name(text)
                    });
                }
                "?." => {
                    self.next()?;
                    if self.take("(")? {
                        let args = self.arguments()?;
                        e = Expr::Call(Box::new(Call {
                            callee: e,
                            args,
                            optional: true,
                            at: Span::default(),
                        }));
                    } else if self.take("[")? {
                        let index = self.expression()?;
                        self.expect("]")?;
                        e = Expr::Index(Box::new((e, index)), true);
                    } else {
                        e = Expr::Member(
                            Box::new(e),
                            {
                                let text = self.next()?.text;
                                self.prop_name(text)
                            },
                            true,
                        );
                    }
                }
                "[" => {
                    self.next()?;
                    let index = self.expression()?;
                    self.expect("]")?;
                    e = e.index(index);
                }
                "(" => {
                    self.next()?;
                    let args = self.arguments()?;
                    e = Expr::call(e, args, Span::default());
                }
                _ => return Ok(e),
            }
        }
    }

    /// Up to `)`.
    fn arguments(&mut self) -> Result<Vec<Expr>> {
        let mut args = Vec::new();
        while !self.is(")") {
            args.push(self.maybe_spread()?);
            if !self.take(",")? {
                break;
            }
        }
        self.expect(")")?;
        Ok(args)
    }

    fn maybe_spread(&mut self) -> Result<Expr> {
        if self.take("...")? {
            return Ok(Expr::Spread(Box::new(self.assignment()?)));
        }
        self.assignment()
    }

    fn primary(&mut self) -> Result<Expr> {
        match self.token.kind {
            Kind::Number => {
                let token = self.next()?;
                let problem = || (token.start, format!("`{}` isn't a number", token.text));
                let base = match token.text.get(..2) {
                    Some("0x" | "0X") => 16,
                    Some("0b" | "0B") => 2,
                    Some("0o" | "0O") => 8,
                    _ => 10,
                };
                let is_big = token.text.ends_with('n');
                let digits = &token.text[if base == 10 { 0 } else { 2 }..];
                let digits = digits.strip_suffix('n').unwrap_or(digits).replace('_', "");
                Ok(if is_big && base == 10 {
                    Expr::Big(Symbol::new(&digits))
                } else if base == 10 {
                    Expr::Num(digits.parse().map_err(|_| problem())?)
                } else {
                    let value = u128::from_str_radix(&digits, base).map_err(|_| problem())?;
                    if is_big {
                        Expr::Big(Symbol::new(&value.to_string()))
                    } else {
                        Expr::Num(value as f64)
                    }
                })
            }
            Kind::Text => {
                let token = self.next()?;
                let text = lexer::unescape(&token.text[1..token.text.len() - 1]);
                Ok(Expr::str(&text.ok_or((token.start, "a text".into()))?))
            }
            Kind::Template => self.template(),
            Kind::Word => self.word(),
            Kind::Sign => match self.token.text {
                "(" => {
                    self.next()?;
                    // Either something in brackets, or parameters.
                    let mut parts = Vec::new();
                    while !self.is(")") {
                        parts.push(self.maybe_spread()?);
                        if !self.take(",")? {
                            break;
                        }
                    }
                    self.expect(")")?;
                    if self.take("=>")? {
                        return self.arrow(parts, false);
                    }
                    if parts.is_empty() {
                        return Err(self.problem("`=>`"));
                    }
                    Ok(Expr::seq(parts))
                }
                "[" => {
                    self.next()?;
                    let mut items = Vec::new();
                    while !self.is("]") {
                        if self.take(",")? {
                            items.push(Expr::Hole);
                            continue;
                        }
                        items.push(self.maybe_spread()?);
                        if !self.is("]") {
                            self.expect(",")?;
                        }
                    }
                    self.expect("]")?;
                    Ok(Expr::Array(items))
                }
                "{" => self.object(),
                "/" | "/=" => {
                    let regex = self.lexer.regex(self.token.start)?;
                    self.token = self.lexer.token()?;
                    Ok(Expr::Regex(Symbol::new(regex)))
                }
                _ => Err(self.problem("an expression")),
            },
            Kind::End => Err(self.problem("an expression")),
        }
    }

    fn word(&mut self) -> Result<Expr> {
        let text = self.token.text;
        if text == "function" {
            return Ok(self.function()?.1.into());
        }
        if text == "new" {
            self.next()?;
            let mut callee = self.primary()?;
            while self.take(".")? {
                callee = callee.named({
                    let text = self.next()?.text;
                    self.prop_name(text)
                });
            }
            let args = if self.take("(")? {
                self.arguments()?
            } else {
                Vec::new()
            };
            return Ok(Expr::New(Box::new(Call {
                callee,
                args,
                optional: false,
                at: Span::default(),
            })));
        }
        self.next()?;
        if text == "async" && !self.token.after_line {
            if self.is_word("function") {
                let (_, mut func) = self.function()?;
                func.is_async = true;
                return Ok(func.into());
            }
            let params = if self.take("(")? {
                self.arguments()?
            } else {
                vec![Expr::Global(self.name()?)]
            };
            self.expect("=>")?;
            return self.arrow(params, true);
        }
        Ok(match text {
            "true" => Expr::Bool(true),
            "false" => Expr::Bool(false),
            "null" => Expr::Null,
            "undefined" => Expr::Undefined,
            "this" => Expr::This,
            _ => {
                let name = Expr::global(text);
                if self.take("=>")? {
                    return self.arrow(vec![name], false);
                }
                name
            }
        })
    }

    fn object(&mut self) -> Result<Expr> {
        self.expect("{")?;
        let mut props = Vec::new();
        while !self.is("}") {
            props.push(self.property()?);
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        self.expect("}")?;
        Ok(Expr::Object(props))
    }

    fn property(&mut self) -> Result<Prop> {
        if self.take("...")? {
            return Ok(Prop::Spread(self.assignment()?));
        }
        if self.take("[")? {
            let name = self.assignment()?;
            self.expect("]")?;
            self.expect(":")?;
            return Ok(Prop::Computed(name, self.assignment()?));
        }
        let token = self.next()?;
        if token.kind == Kind::Text || token.kind == Kind::Number {
            let text = if token.kind == Kind::Text {
                lexer::unescape(&token.text[1..token.text.len() - 1])
                    .ok_or((token.start, "a text".to_owned()))?
            } else {
                token.text.to_owned()
            };
            self.expect(":")?;
            return Ok(Prop::Text(Symbol::new(&text), self.assignment()?));
        }
        if token.kind != Kind::Word {
            return Err((token.start, "expected the name of a property".into()));
        }
        if token.text == "get" && self.token.kind == Kind::Word {
            let name = {
                let text = self.next()?.text;
                self.prop_name(text)
            };
            self.expect("(")?;
            self.expect(")")?;
            let func = Func {
                kind: FuncKind::Function,
                body: self.block()?,
                ..Func::default()
            };
            return Ok(Prop::Getter(name, func));
        }
        let name = self.prop_name(token.text);
        if self.take(":")? {
            return Ok(Prop::Named(name, self.assignment()?));
        }
        if self.take("(")? {
            // `{ a() { … } }`
            let mut func = Func {
                kind: FuncKind::Function,
                ..Func::default()
            };
            let params = self.arguments()?;
            self.parameters(params, &mut func)?;
            func.body = self.block()?;
            return Ok(Prop::Named(name, func.into()));
        }
        // `{ a }`, or `{ a = 1 }` where names are declared.
        let mut value = Expr::Global(name.text);
        if self.take("=")? {
            value = Expr::assign(value, self.assignment()?);
        }
        Ok(Prop::Named(name, value))
    }

    fn template(&mut self) -> Result<Expr> {
        let mut texts = Vec::new();
        let mut parts = Vec::new();
        self.lexer.go_to(self.token.start + 1);
        loop {
            let (text, goes_on) = self.lexer.template_part()?;
            texts.push(Symbol::new(&text));
            self.token = self.lexer.token()?;
            if !goes_on {
                return Ok(Expr::Template(Box::new((texts, parts))));
            }
            parts.push(self.expression()?);
            if !self.is("}") {
                return Err(self.problem("`}`"));
            }
            self.lexer.go_to(self.token.start + 1);
        }
    }
}

/// An operator, and how strongly it binds.
fn operator(text: &str) -> Option<(Binary, u8)> {
    Some(match text {
        "??" => (Binary::Else, 1),
        "||" => (Binary::Or, 2),
        "&&" => (Binary::And, 3),
        "|" => (Binary::BitOr, 4),
        "^" => (Binary::BitXor, 5),
        "&" => (Binary::BitAnd, 6),
        "===" => (Binary::Eq, 7),
        "!==" => (Binary::Ne, 7),
        "==" => (Binary::LooseEq, 7),
        "!=" => (Binary::LooseNe, 7),
        "<" => (Binary::Lt, 8),
        "<=" => (Binary::Le, 8),
        ">" => (Binary::Gt, 8),
        ">=" => (Binary::Ge, 8),
        "in" => (Binary::In, 8),
        "instanceof" => (Binary::InstanceOf, 8),
        "<<" => (Binary::Shl, 9),
        ">>" => (Binary::Shr, 9),
        ">>>" => (Binary::UShr, 9),
        "+" => (Binary::Add, 10),
        "-" => (Binary::Sub, 10),
        "*" => (Binary::Mul, 11),
        "/" => (Binary::Div, 11),
        "%" => (Binary::Rem, 11),
        "**" => (Binary::Pow, 12),
        _ => return None,
    })
}
