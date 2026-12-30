//! The low form as text, for people who look for a mistake.

use std::fmt::{self, Display, Formatter, Write};

use mosaic_base::Idx;

use crate::form::{
    Arg, Call, Callee, Func, Module, Name, Num, Op, Pass, Place, Stmt, StmtKind, Ty, VarId,
};
use crate::stack::with_stack;

/// The name of a variable, with its number, because several can be called the same.
pub(crate) fn var_name(func: &Func, var: VarId) -> String {
    match func.vars[var].name {
        Some(name) => format!("{name}.{}", var.index()),
        None => format!("t{}", var.index()),
    }
}

const fn num(num: Num) -> &'static str {
    match num {
        Num::I8 => "i8",
        Num::I16 => "i16",
        Num::I32 => "i32",
        Num::I64 => "i64",
        Num::F32 => "f32",
        Num::F64 => "f64",
        Num::Ptr => "ptr",
    }
}

/// `AtMostUnsigned` as `at_most_unsigned`.
fn word(name: &impl fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{name:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

struct Print<'m> {
    module: &'m Module,
    /// The line in the source of the last statement.
    at: u32,
    out: String,
}

impl Print<'_> {
    fn ty(&self, ty: Ty) -> String {
        match ty {
            Ty::Num(n) => num(n).to_owned(),
            Ty::At(layout) => format!("ptr to {}", self.module.layouts[layout].name),
            Ty::In(layout, 1) => format!("{} on the stack", self.module.layouts[layout].name),
            Ty::In(layout, count) => {
                format!("{count} {} on the stack", self.module.layouts[layout].name)
            }
        }
    }

    fn of(&self, name: Name) -> String {
        match name {
            Name::Func(id) => self.module.funcs[id].name.to_string(),
            Name::Data(id) => format!("[{}]", self.module.data[id].name),
            Name::Core(core) => core.name().to_owned(),
        }
    }

    fn arg(&self, f: &Func, arg: Arg) -> String {
        match arg {
            Arg::Var(var) => var_name(f, var),
            Arg::Give(var) => format!("give {}", var_name(f, var)),
            Arg::Out(var) => format!("out {}", var_name(f, var)),
            Arg::Int(value) => value.to_string(),
            Arg::Float(value) => format!("{value:?}"),
            Arg::Of(name) => self.of(name),
            Arg::Here => "here".to_owned(),
        }
    }

    fn place(&self, f: &Func, place: Place) -> String {
        let mut out = format!("{} + {}", self.arg(f, place.base), place.at);
        if let Some((index, size)) = place.index {
            _ = write!(out, " + {} * {size}", self.arg(f, index));
        }
        out
    }

    fn call(&self, f: &Func, call: &Call) -> String {
        let to = match &call.to {
            Callee::Func(id) => self.module.funcs[*id].name.to_string(),
            Callee::Core(core) => core.name().to_owned(),
            Callee::Value(code, _) => format!("*{}", self.arg(f, *code)),
        };
        let args: Vec<_> = call.args.iter().map(|a| self.arg(f, *a)).collect();
        format!("{to}({})", args.join(", "))
    }

    fn op(&self, f: &Func, op: &Op) -> String {
        let arg = |a: &Arg| self.arg(f, *a);
        match op {
            Op::Is(a) => arg(a),
            Op::Address(place) => format!("address {}", self.place(f, *place)),
            Op::Load(_, place) => format!("load {}", self.place(f, *place)),
            Op::Unary(how, _, a) => format!("{} {}", word(how), arg(a)),
            Op::Binary(how, _, a, b) => format!("{} {}, {}", word(how), arg(a), arg(b)),
            Op::Checked(how, _, a, b) => format!("checked {} {}, {}", word(how), arg(a), arg(b)),
            Op::Compare(how, n, a, b) => {
                format!("{}.{} {}, {}", word(how), num(*n), arg(a), arg(b))
            }
            Op::Choose(test, a, b) => format!("choose {}, {}, {}", arg(test), arg(a), arg(b)),
            Op::Convert(how, from, _, a) => format!("{}.{} {}", word(how), num(*from), arg(a)),
            Op::Keep { block, may_be_null } => {
                format!("keep{} {}", if *may_be_null { "?" } else { "" }, arg(block))
            }
            Op::Call(call) => format!("call {}", self.call(f, call)),
            Op::Frame => "frame".to_owned(),
        }
    }

    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn stmts(&mut self, f: &Func, stmts: &[Stmt], depth: usize) {
        for stmt in stmts {
            self.stmt(f, stmt, depth);
        }
    }

    fn stmt(&mut self, f: &Func, stmt: &Stmt, depth: usize) {
        let text = match &stmt.kind {
            StmtKind::Set(var, op) => {
                let owns = if f.vars[*var].owns { " owns" } else { "" };
                let ty = self.ty(f.vars[*var].ty);
                format!("{}: {ty}{owns} = {}", var_name(f, *var), self.op(f, op))
            }
            StmtKind::Store(n, place, arg) => {
                format!(
                    "store.{} {}, {}",
                    num(*n),
                    self.place(f, *place),
                    self.arg(f, *arg)
                )
            }
            StmtKind::Copy { to, from, of } => {
                let layout = self.module.layouts[*of].name;
                format!(
                    "copy {layout} {}, {}",
                    self.place(f, *to),
                    self.place(f, *from)
                )
            }
            StmtKind::Full(var) => format!("full {}", var_name(f, *var)),
            StmtKind::Empty(var) => format!("empty {}", var_name(f, *var)),
            StmtKind::Call(call) => format!("call {}", self.call(f, call)),
            StmtKind::Stop { when, how } => {
                let when = when.map_or(String::new(), |w| format!(" if {}", self.arg(f, w)));
                format!("stop{when} {}", self.call(f, how))
            }
            StmtKind::Release {
                block,
                may_be_null,
                free,
            } => {
                let mark = if *may_be_null { "?" } else { "" };
                format!(
                    "release{mark} {} by {}",
                    var_name(f, *block),
                    self.call(f, free)
                )
            }
            StmtKind::If(test, a, b) => {
                let (word, a, b) = match a.is_empty() {
                    true => ("unless", b, a),
                    false => ("if", a, b),
                };
                let test = format!("{word} {}", self.arg(f, *test));
                self.line(depth, &test);
                self.stmts(f, a, depth + 1);
                if !b.is_empty() {
                    self.line(depth, "else");
                    self.stmts(f, b, depth + 1);
                }
                return;
            }
            StmtKind::Switch(on, _, cases, other) => {
                let on = format!("switch {}", self.arg(f, *on));
                self.line(depth, &on);
                for (numbers, body) in cases {
                    let numbers: Vec<_> = numbers.iter().map(i64::to_string).collect();
                    self.line(depth + 1, &numbers.join(", "));
                    self.stmts(f, body, depth + 2);
                }
                self.line(depth + 1, "else");
                self.stmts(f, other, depth + 2);
                return;
            }
            StmtKind::Loop { body, next } => {
                self.line(depth, "loop");
                self.stmts(f, body, depth + 1);
                if !next.is_empty() {
                    self.line(depth, "next");
                    self.stmts(f, next, depth + 1);
                }
                return;
            }
            StmtKind::Block(body) => {
                self.line(depth, "block");
                self.stmts(f, body, depth + 1);
                return;
            }
            StmtKind::Leave(depth) => format!("leave {depth}"),
            StmtKind::Continue(depth) => format!("continue {depth}"),
            StmtKind::Return(None) => "return".to_owned(),
            StmtKind::Return(Some(arg)) => format!("return {}", self.arg(f, *arg)),
        };
        // The line in the source, where it is another one than before.
        let line = stmt.at & 0xf_ffff;
        if line == 0 || line == self.at {
            return self.line(depth, &text);
        }
        self.at = line;
        let width = 60_usize.saturating_sub(2 * depth);
        self.line(depth, &format!("{text:<width$} // {line}"));
    }

    fn pass(pass: Pass) -> String {
        format!("{}{}", num(pass.num), if pass.owner { " owns" } else { "" })
    }

    fn func(&mut self, f: &Func) {
        let params: Vec<_> = (f.sign.params.iter().enumerate())
            .map(|(i, p)| format!("{}: {}", var_name(f, VarId::new(i)), Self::pass(*p)))
            .collect();
        let result = f.sign.result.map(|r| format!(" -> {}", Self::pass(r)));
        let start = if f.is_public { "public func" } else { "func" };
        let head = format!(
            "\n{start} {}({}){}",
            f.name,
            params.join(", "),
            result.unwrap_or_default()
        );
        self.line(0, &head);
        for (id, var) in f.vars.iter_enumerated() {
            if let Ty::In(..) = var.ty {
                let text = format!("{}: {}", var_name(f, id), self.ty(var.ty));
                self.line(1, &text);
            }
        }
        self.at = 0;
        self.stmts(f, &f.body, 1);
    }

    fn all(&mut self) {
        for layout in self.module.layouts.iter() {
            let head = format!(
                "layout {}  {} bytes, by {}",
                layout.name, layout.size, layout.align
            );
            self.line(0, &head);
            for (name, at, ty) in &layout.parts {
                let line = format!("{at:>4}  {name}  {}", self.ty(*ty));
                self.line(0, &line);
            }
        }
        for data in self.module.data.iter() {
            let kind = if data.can_change { "var" } else { "data" };
            let names: Vec<_> = (data.addresses.iter())
                .map(|(at, name)| format!("{at}: {}", self.of(*name)))
                .collect();
            let head = format!(
                "{kind} [{}]  {} bytes  {}",
                data.name,
                data.bytes.len(),
                names.join(", ")
            );
            self.line(0, head.trim_end());
        }
        for func in self.module.funcs.iter() {
            self.func(func);
        }
    }
}

impl Display for Module {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let text = with_stack(|| {
            let mut print = Print {
                module: self,
                at: 0,
                out: String::new(),
            };
            print.all();
            print.out
        });
        f.write_str(&text)
    }
}
