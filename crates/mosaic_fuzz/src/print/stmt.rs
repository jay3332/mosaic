//! Statements.

use super::*;

/// Whether a block is short enough for one line, as in `if c { 1 } else { 2 }`.
fn is_short(block: &Block) -> bool {
    match &block[..] {
        [Stmt::Expr(e)] => !matches!(e.kind, Kind::If(_) | Kind::Match(_)),
        [Stmt::Break | Stmt::Continue | Stmt::Return(None)] => true,
        _ => false,
    }
}

impl<'p> Printer<'p> {
    pub(super) fn block(&mut self, block: &'p Block) {
        self.braces(";", block, Self::stmt);
    }

    fn short_or_block(&mut self, block: &'p Block) {
        if is_short(block) {
            self.put("{ ");
            self.stmt(&block[0]);
            self.put(" }");
        } else {
            self.block(block);
        }
    }

    pub(super) fn conds(&mut self, conds: &'p [Cond]) {
        self.list(conds, |p, cond| match cond {
            Cond::Test(e) => p.expr(e, 0),
            Cond::Let(pat, e) => {
                p.put("let ");
                p.pat(pat);
                p.put(" = ");
                p.expr(e, 0);
            }
        });
    }

    pub(super) fn if_(&mut self, choice: &'p If, is_value: bool) {
        self.put("if ");
        self.conds(&choice.conds);
        self.put(" ");
        let is_short =
            is_value && is_short(&choice.then) && choice.other.as_ref().is_none_or(is_short);
        if is_short {
            self.short_or_block(&choice.then)
        } else {
            self.block(&choice.then)
        }
        if let Some(other) = &choice.other {
            self.put(" else ");
            match &other[..] {
                [
                    Stmt::Expr(Expr {
                        kind: Kind::If(next),
                        ..
                    }),
                ] => self.if_(next, is_value),
                _ if is_short => self.short_or_block(other),
                _ => self.block(other),
            }
        }
    }

    pub(super) fn match_(&mut self, choice: &'p Match) {
        self.put("match ");
        self.expr(&choice.on, 0);
        self.put(" ");
        self.braces(",", &choice.arms, |p, arm| {
            p.put("case ");
            p.arm_pat(&arm.pat, &choice.on.ty);
            if let Some(guard) = &arm.guard {
                p.put(" if ");
                // A lambda can't stand here.
                p.expr(guard, 1);
            }
            p.put(" => ");
            match &arm.body[..] {
                [
                    one @ (Stmt::Expr(_)
                    | Stmt::Return(_)
                    | Stmt::Break
                    | Stmt::Continue
                    | Stmt::Print(_)
                    | Stmt::Assign(..)),
                ] => p.stmt(one),
                _ => p.block(&arm.body),
            }
        });
    }

    pub(super) fn place(&mut self, place: &'p Place) {
        let mut is_first = true;
        match place.root {
            Root::Local(id) => self.name(id),
            Root::State(id) => self.member(id),
            Root::This => match place.path.first() {
                // A field by its name alone is the usual way.
                Some(Step::Field(def, field)) => {
                    let name = self.field(*def, *field);
                    self.member(name);
                    is_first = false;
                }
                _ => self.put("self"),
            },
        }
        for step in &place.path[usize::from(!is_first)..] {
            match step {
                Step::Field(def, field) => {
                    let name = self.field(*def, *field);
                    self.put(".");
                    self.name(name);
                }
                Step::Part(part) => {
                    let _ = write!(self.out, ".{part}");
                }
                Step::Index(index) => {
                    self.put("[");
                    self.expr(index, 0);
                    self.put("]");
                }
            }
        }
    }

    fn field(&self, def: usize, field: usize) -> Id {
        let Shape::Struct(fields) = &self.program.types[def].shape else {
            panic!("a field of something else")
        };
        fields[field].name.expect("fields have names")
    }

    fn into(&mut self, into: &Option<(Id, Type)>) {
        if let Some((name, _)) = into {
            self.put("let ");
            self.name(*name);
            self.put(" = ");
        }
    }

    pub(super) fn stmt(&mut self, stmt: &'p Stmt) {
        match stmt {
            Stmt::Let {
                mutable,
                pat,
                ty,
                value,
                other,
            } => {
                self.put(if *mutable { "var " } else { "let " });
                self.pat(pat);
                if let Some(ty) = ty {
                    self.put(": ");
                    self.ty(ty);
                }
                self.put(" = ");
                // An `else` after an `if` would be its own.
                self.expr(value, u8::from(other.is_some()));
                if let Some(other) = other {
                    self.put(" else ");
                    self.short_or_block(other);
                }
            }
            Stmt::Assign(place, op, value) => {
                self.place(place);
                self.put(" ");
                if let Some(op) = op {
                    self.put(op.sign());
                }
                self.put("= ");
                self.expr(value, 0);
            }
            Stmt::Mutate {
                on,
                name,
                args,
                into,
            } => {
                self.into(into);
                self.place(on);
                self.put(".");
                self.put(name);
                self.library_args(args);
            }
            Stmt::MutateOwn {
                on,
                func,
                args,
                into,
            } => {
                self.into(into);
                self.place(on);
                self.put(".");
                let func = &self.program.funcs[*func];
                self.name(func.name);
                self.args(args, &func.params);
            }
            Stmt::Expr(e) => match &e.kind {
                Kind::If(choice) => self.if_(choice, false),
                _ => {
                    let from = self.out.len();
                    self.expr(e, 0);
                    // A `.` at the start of a line goes on with the statement before it.
                    if self.out[from..].starts_with('.')
                        && !self.out[..from].trim_end().ends_with(['{', ';'])
                    {
                        self.out.insert(from, '(');
                        self.put(")");
                    }
                }
            },
            Stmt::Print(e) => {
                self.put("print(");
                self.expr(e, 0);
                self.put(")");
            }
            Stmt::While(conds, body) => {
                self.put("while ");
                self.conds(conds);
                self.put(" ");
                self.block(body);
            }
            Stmt::For(pat, over, body) => {
                self.put("for ");
                self.pat(pat);
                self.put(" in ");
                self.expr(over, 0);
                self.put(" ");
                self.block(body);
            }
            Stmt::Return(None) => self.put("return"),
            Stmt::Return(Some(e)) => {
                self.put("return ");
                self.expr(e, 0);
            }
            Stmt::Break => self.put("break"),
            Stmt::Continue => self.put("continue"),
            Stmt::Defer(body) => {
                self.put("defer ");
                match &body[..] {
                    [one @ (Stmt::Print(_) | Stmt::Assign(..) | Stmt::Expr(_))] => self.stmt(one),
                    _ => self.block(body),
                }
            }
            Stmt::Raw(text) => self.raw(text),
        }
    }

    /// Text of its own, moved to where it stands.
    pub(super) fn raw(&mut self, text: &str) {
        for (i, line) in text.lines().enumerate() {
            if i > 0 {
                self.line();
            }
            self.put(line);
        }
    }
}
