//! The text of a program.

mod case;
mod expr;
mod items;
mod stmt;
mod view;

use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::*;
use crate::program::SELF_TYPE;
use crate::ui::View;

pub use case::{SEEN, case, script};
pub use expr::{char_literal, literal, string_literal};

/// The text of a program, with a line break at the end.
pub fn program(program: &Program) -> String {
    let mut printer = Printer::new(program);
    for (i, item) in program.items.iter().enumerate() {
        if i > 0 {
            printer.out.push('\n');
        }
        printer.item(item);
    }
    printer.out
}

/// The text of one item.
pub fn item(program: &Program, item: &Item) -> String {
    let mut printer = Printer::new(program);
    printer.item(item);
    printer.out
}

/// The text of an expression, on one line.
pub fn expression(program: &Program, e: &Expr) -> String {
    let mut printer = Printer::new(program);
    printer.is_flat = true;
    printer.expr(e, 0);
    printer.out
}

/// The text of a statement.
pub fn statement(program: &Program, stmt: &Stmt) -> String {
    let mut printer = Printer::new(program);
    printer.stmt(stmt);
    printer.out
}

/// The text of a view.
pub fn view(program: &Program, view: &View) -> String {
    let mut printer = Printer::new(program);
    printer.view(view);
    printer.out
}

/// The text of a type.
pub fn ty(program: &Program, ty: &Type) -> String {
    let mut printer = Printer::new(program);
    printer.ty(ty);
    printer.out
}

struct Printer<'p> {
    program: &'p Program,
    out: String,
    depth: usize,
    /// Inside of a string everything stands on one line.
    is_flat: bool,
    /// What stands before the first `?.` of a chain, with the name that means it.
    chains: Vec<(Id, &'p Expr)>,
    /// The trait whose declaration or `extend` is written.
    inside: Option<usize>,
    /// Texts of all names that are local somewhere. A member with one of them is written with
    /// `self.`.
    locals: HashSet<&'p str>,
}

impl<'p> Printer<'p> {
    fn new(program: &'p Program) -> Self {
        let locals = crate::walk::local_names(program)
            .into_iter()
            .map(|id| program.name(id))
            .collect();
        Self {
            program,
            out: String::new(),
            depth: 0,
            is_flat: false,
            chains: Vec::new(),
            inside: None,
            locals,
        }
    }

    fn put(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn name(&mut self, id: Id) {
        self.out.push_str(self.program.name(id));
    }

    /// A new line in a block. On one line it is a `;`.
    fn line(&mut self) {
        if self.is_flat {
            self.out.push_str("; ");
        } else {
            self.out.push('\n');
            for _ in 0..self.depth {
                self.out.push_str("  ");
            }
        }
    }

    /// `{ … }` with something for each of the items on a line of its own. On one line, `sign` is between them.
    fn braces<'t, T>(
        &mut self,
        sign: &str,
        items: &'t [T],
        mut each: impl FnMut(&mut Self, &'t T),
    ) {
        if items.is_empty() {
            self.put("{}");
            return;
        }
        self.put("{");
        self.depth += 1;
        for (i, item) in items.iter().enumerate() {
            if self.is_flat {
                self.put(if i == 0 { "" } else { sign });
                self.put(" ");
            } else {
                self.line();
            }
            each(self, item);
        }
        self.depth -= 1;
        if self.is_flat {
            self.put(" ");
        } else {
            self.line();
        }
        self.put("}");
    }

    fn list<T>(&mut self, items: impl IntoIterator<Item = T>, mut each: impl FnMut(&mut Self, T)) {
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                self.put(", ");
            }
            each(self, item);
        }
    }

    fn ty(&mut self, ty: &Type) {
        match ty {
            Type::Void => self.put("void"),
            Type::Bool => self.put("bool"),
            Type::Int(kind) => self.put(kind.name()),
            Type::Float => self.put("float"),
            Type::Float32 => self.put("float32"),
            Type::Dim(dim) => self.put(dim.name()),
            Type::Bytes => self.put("ByteSize"),
            Type::Char => self.put("char"),
            Type::Str => self.put("string"),
            Type::Color => self.put("Color"),
            Type::View => self.put("View"),
            Type::Optional(of) => {
                let is_func = matches!(**of, Type::Func(..));
                self.put(if is_func { "(" } else { "" });
                self.ty(of);
                self.put(if is_func { ")?" } else { "?" });
            }
            Type::List(of) => self.generic("List", &[of]),
            Type::Set(of) => self.generic("Set", &[of]),
            Type::Map(k, v) => self.generic("Map", &[k, v]),
            Type::Tuple(parts) => {
                self.put("(");
                self.list(parts, |p, t| p.ty(t));
                self.put(")");
            }
            Type::Func(params, result) => {
                self.put("(");
                self.list(params, |p, t| p.ty(t));
                self.put(") -> ");
                self.ty(result);
            }
            Type::Named(def, args) => {
                let name = self.program.name(self.program.types[*def].name);
                if args.is_empty() {
                    self.put(name);
                } else {
                    self.generic(name, &args.iter().collect::<Vec<_>>());
                }
            }
            Type::Param(id) => self.name(*id),
            Type::Of(on, id) => {
                // In the trait and in an `extend` with it, half of the names stand alone.
                let is_own = |of: usize| {
                    let mut types = self.program.traits[of].types.iter();
                    types.any(|(name, _)| name == id)
                };
                let is_short = **on == Type::Param(SELF_TYPE)
                    && id % 2 == 0
                    && self.inside.is_some_and(is_own);
                if !is_short {
                    self.ty(on);
                    self.put(".");
                }
                self.name(*id);
            }
            Type::Text(text) => self.put(text),
        }
    }

    fn generic(&mut self, name: &str, args: &[&Type]) {
        let _ = write!(self.out, "{name}<");
        self.list(args, |p, t| p.ty(t));
        self.put(">");
    }

    /// The pattern of an arm for something of a type. There, some cases have no dot.
    fn arm_pat(&mut self, pat: &'p Pat, on: &Type) {
        let of = if let Type::Optional(inner) = on {
            inner
        } else {
            on
        };
        match pat {
            Pat::Or(all) => {
                for (i, one) in all.iter().enumerate() {
                    if i > 0 {
                        self.put(" | ");
                    }
                    self.arm_pat(one, on);
                }
            }
            Pat::Case(def, case, None)
                if case % 2 == 1 && matches!(of, Type::Named(is, _) if is == def) =>
            {
                let Shape::Enum(cases) = &self.program.types[*def].shape else {
                    panic!("a pattern with a case of something that isn't an enum")
                };
                self.name(cases[*case].0);
            }
            _ => self.pat(pat),
        }
    }

    fn pat(&mut self, pat: &'p Pat) {
        match pat {
            Pat::Any => self.put("_"),
            Pat::Name(id) => self.name(*id),
            Pat::Lit(e) => self.expr(e, 0),
            Pat::Range(a, b, closed) => {
                self.expr(a, 0);
                self.put(if *closed { ".." } else { "..<" });
                self.expr(b, 0);
            }
            Pat::None => self.put("none"),
            Pat::Case(def, case, parts) => {
                let Shape::Enum(cases) = &self.program.types[*def].shape else {
                    panic!("a pattern with a case of something that isn't an enum")
                };
                self.put(".");
                self.name(cases[*case].0);
                if let Some(parts) = parts {
                    self.put("(");
                    self.list(parts, Self::pat);
                    self.put(")");
                }
            }
            Pat::Tuple(parts) => {
                self.put("(");
                self.list(parts, Self::pat);
                self.put(")");
            }
            Pat::Or(all) => {
                for (i, one) in all.iter().enumerate() {
                    if i > 0 {
                        self.put(" | ");
                    }
                    self.pat(one);
                }
            }
        }
    }
}
