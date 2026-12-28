//! Expressions.

use super::*;
use crate::value::{Value, color_text};

/// How tightly the parts of an expression hold together. A part that holds less than its place
/// needs gets parentheses.
mod level {
    pub const DEFAULT: u8 = 1;
    pub const OR: u8 = 2;
    pub const AND: u8 = 3;
    pub const COMPARE: u8 = 4;
    pub const RANGE: u8 = 5;
    pub const BIT_OR: u8 = 6;
    pub const BIT_XOR: u8 = 7;
    pub const BIT_AND: u8 = 8;
    pub const SHIFT: u8 = 9;
    pub const SUM: u8 = 10;
    pub const PRODUCT: u8 = 11;
    pub const UNARY: u8 = 12;
    /// `a?.b`, to which everything that follows belongs.
    pub const CHAIN: u8 = 13;
    pub const POSTFIX: u8 = 14;
}
use level::*;

/// A `true` or `false` of which nobody sees what it says, also where it becomes an optional value.
fn is_bare(e: &Expr) -> bool {
    match &e.kind {
        Kind::Convert(inner) => is_bare(inner),
        kind => matches!(kind, Kind::Lit(Value::Bool(_), _)),
    }
}

fn level_of(op: Op) -> u8 {
    match op {
        Op::Add | Op::Sub => SUM,
        Op::Mul | Op::Div | Op::Rem => PRODUCT,
        Op::Or => BIT_OR,
        Op::Xor => BIT_XOR,
        Op::And => BIT_AND,
        Op::Shl | Op::Shr => SHIFT,
        Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => COMPARE,
    }
}

fn level_of_expr(e: &Expr) -> u8 {
    match &e.kind {
        Kind::Convert(inner) => level_of_expr(inner),
        Kind::Lit(value, None) if is_negative(value) => UNARY,
        Kind::Lit(_, Some(text)) if text.starts_with('-') => UNARY,
        Kind::Lambda(_) | Kind::Quantifier { .. } => 0,
        // Not wrong as an operand, but a statement that starts with one ends after it.
        Kind::If(_) | Kind::Match(_) => 0,
        Kind::Default(..) => DEFAULT,
        Kind::Either(..) => OR,
        Kind::Both(..) => AND,
        Kind::In(..) | Kind::Within(..) | Kind::Is(..) => COMPARE,
        Kind::Range(..) => RANGE,
        Kind::Binary(op, ..) => level_of(*op),
        Kind::Negate(_) | Kind::Not(_) | Kind::Await(_) | Kind::Spawn(_) | Kind::Try(_) => UNARY,
        Kind::Raw(_) => 0,
        Kind::Chain(..) => CHAIN,
        _ => POSTFIX,
    }
}

fn is_negative(value: &Value) -> bool {
    match value {
        Value::Int(_, n) => *n < 0,
        Value::Bytes(n) => *n < 0,
        Value::Float(_) | Value::Float32(_) | Value::Dim(..) => value.as_float().is_sign_negative(),
        _ => false,
    }
}

/// How a literal is written.
///
/// # Panics
///
/// If the value isn't one that a literal can have.
pub fn literal(value: &Value) -> String {
    let short = |x: f64| {
        let text = format!("{x:?}");
        text.strip_suffix(".0").map_or(text.clone(), str::to_string)
    };
    match value {
        Value::Bool(b) => b.to_string(),
        Value::Int(_, n) => n.to_string(),
        Value::Float(x) if x.is_finite() => format!("{x:?}"),
        Value::Float32(x) if x.is_finite() => format!("{:?}", f64::from(*x)),
        Value::Dim(Dim::Ratio, x) if x.is_finite() => {
            let percent = x * 100.0;
            if percent / 100.0 == *x {
                format!("{}%", short(percent))
            } else {
                format!("{}x", short(*x))
            }
        }
        Value::Dim(dim, x) if x.is_finite() => {
            let unit = match dim {
                Dim::Px => "px",
                Dim::Fr => "fr",
                Dim::Deg => "deg",
                Dim::Time | Dim::Ratio => "ms",
            };
            format!("{}{unit}", short(*x))
        }
        Value::Bytes(n) if n % 1000 == 0 => format!("{}kb", n / 1000),
        Value::Bytes(n) => format!("{n}b"),
        Value::Char(c) => char_literal(*c),
        Value::Str(s) => string_literal(s),
        Value::Color(c) => color_text(*c),
        _ => panic!("{value:?} can't be written as a literal"),
    }
}

/// A character between `'` and `'`.
pub fn char_literal(c: char) -> String {
    let mut out = String::from("'");
    if c == '\'' {
        out.push_str("\\'");
    } else if c == '"' || c == '$' {
        out.push(c);
    } else {
        escape(c, None, &mut out);
    }
    out.push('\'');
    out
}

/// A text between `"` and `"`.
pub fn string_literal(text: &str) -> String {
    let mut out = String::from("\"");
    escape_all(text, &mut out);
    out.push('"');
    out
}

fn escape_all(text: &str, out: &mut String) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        escape(c, chars.peek().copied(), out);
    }
}

fn escape(c: char, next: Option<char>, out: &mut String) {
    match c {
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\\' => out.push_str("\\\\"),
        '"' => out.push_str("\\\""),
        '\0' => out.push_str("\\0"),
        // Only a digit, a space or a sign after it leaves it alone.
        '$' if next
            .is_none_or(|n| !n.is_ascii() || n.is_ascii_alphabetic() || matches!(n, '_' | '{')) =>
        {
            out.push_str("\\$");
        }
        ' '..='~' => out.push(c),
        c if c.is_alphanumeric() || ('\u{1f300}'..='\u{1faff}').contains(&c) => out.push(c),
        c => {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        }
    }
}

impl<'p> Printer<'p> {
    /// An expression where one is needed that holds together at least this tightly.
    pub(super) fn expr(&mut self, e: &'p Expr, needed: u8) {
        if level_of_expr(e) < needed {
            self.put("(");
            self.bare(e);
            self.put(")");
        } else {
            self.bare(e);
        }
    }

    /// The value before a `.`, with the `.`.
    fn before_dot(&mut self, on: &'p Expr) {
        if let Kind::Var(id) = on.kind
            && let Some(i) = self.chains.iter().rposition(|(hole, _)| *hole == id)
        {
            let (_, value) = self.chains.remove(i);
            self.expr(value, POSTFIX);
            self.put("?.");
            return;
        }
        self.expr(on, POSTFIX);
        self.put(".");
    }

    /// `self.` in front of a member whose name a local one could hide.
    pub(super) fn member(&mut self, id: Id) {
        if self.locals.contains(self.program.name(id)) {
            self.put("self.");
        }
        self.name(id);
    }

    /// Arguments in parentheses. `names` are those of the parameters.
    pub(super) fn args(&mut self, args: &'p [Arg], params: &[Field]) {
        // A bare `true` or `false` beside other arguments gets a warning, so it has its name, and
        // then those behind it need theirs.
        let bare = args.iter().position(|arg| is_bare(&arg.value));
        let bare = bare.unwrap_or(args.len());
        let can_have = |arg: &Arg| params[arg.param].name.is_some();
        let is_missed = args.len() > 1 && args[bare..].iter().all(can_have);
        self.put("(");
        self.list(args.iter().enumerate(), |p, (i, arg)| {
            if (arg.named || is_missed && i >= bare)
                && let Some(name) = params[arg.param].name
            {
                p.name(name);
                p.put(": ");
            }
            p.expr(&arg.value, 0);
        });
        self.put(")");
    }

    fn lib_args(&mut self, args: &'p [LibArg]) {
        self.put("(");
        self.list(args, |p, arg| {
            if let Some(label) = arg.label {
                p.put(label);
                p.put(": ");
            }
            p.expr(&arg.value, 0);
        });
        self.put(")");
    }

    pub(super) fn library_args(&mut self, args: &'p [LibArg]) {
        self.lib_args(args);
    }

    fn two(&mut self, a: &'p Expr, sign: &str, b: &'p Expr, left: u8, right: u8) {
        self.expr(a, left);
        self.put(" ");
        self.put(sign);
        self.put(" ");
        self.expr(b, right);
    }

    fn bare(&mut self, e: &'p Expr) {
        match &e.kind {
            Kind::Lit(value, None) => {
                let text = literal(value);
                self.put(&text);
            }
            Kind::Lit(_, Some(text)) | Kind::Raw(text) => self.put(text),
            Kind::None => self.put("none"),
            Kind::Var(id) | Kind::Const(id) => self.name(*id),
            Kind::Consumed(part) => self.name(self.program.parts[*part].name),
            Kind::Shared(part, cell) => {
                self.name(self.program.parts[*part].name);
                self.put(".");
                self.name(*cell);
            }
            Kind::Member(id) => self.member(*id),
            Kind::Convert(inner) => self.bare(inner),
            Kind::Call {
                func,
                types,
                written,
                args,
            } => {
                let func = &self.program.funcs[*func];
                match func.owner {
                    Owner::Part(_) => self.member(func.name),
                    _ => self.name(func.name),
                }
                if *written && !types.is_empty() {
                    self.put("<");
                    self.list(types, |p, t| p.ty(t));
                    self.put(">");
                }
                self.args(args, &func.params);
            }
            Kind::Method { on, func, args } => {
                self.before_dot(on);
                let func = &self.program.funcs[*func];
                self.name(func.name);
                self.args(args, &func.params);
            }
            Kind::TypeCall { of, func, args } => {
                match of {
                    // Type arguments only stand before `(`. They come from the arguments or the
                    // expected type.
                    Type::Named(def, _) => self.name(self.program.types[*def].name),
                    _ => {
                        // Before a dot, a type of the trait isn't written alone.
                        let inside = self.inside.take();
                        self.ty(of);
                        self.inside = inside;
                    }
                }
                self.put(".");
                let func = &self.program.funcs[*func];
                self.name(func.name);
                if func.mode != Mode::Const {
                    self.args(args, &func.params);
                }
            }
            Kind::Library { on, name, args } => {
                self.before_dot(on);
                self.put(name);
                if let Some(args) = args {
                    self.lib_args(args);
                }
            }
            Kind::LibraryStatic { of, name, args } => {
                if let Some(of) = of {
                    // `List.filled(…)` finds the type of the items by itself.
                    match of {
                        Type::List(_) => self.put("List"),
                        Type::Set(_) => self.put("Set"),
                        _ => self.ty(of),
                    }
                    // `int64(n)` has only the type.
                    self.put(if name.is_empty() { "" } else { "." });
                }
                self.put(name);
                if *name == "json.decode"
                    && let Type::Named(_, types) = &e.ty
                {
                    self.put("<");
                    self.ty(&types[0]);
                    self.put(">");
                }
                if *name == "run" && crate::make::own::writes_result(self.program, &e.ty) {
                    self.generic("", &[&e.ty]);
                }
                if *name != "cases" {
                    self.lib_args(args);
                }
            }
            Kind::Field(on, field) => {
                let Type::Named(def, _) = on.ty else {
                    panic!("a field of {:?}", on.ty)
                };
                let Shape::Struct(fields) = &self.program.types[def].shape else {
                    panic!("a field of something that isn't a struct")
                };
                self.before_dot(on);
                self.name(fields[*field].name.expect("fields have names"));
            }
            Kind::Computed(on, func) => {
                self.before_dot(on);
                self.name(self.program.funcs[*func].name);
            }
            Kind::Part(on, part) => {
                self.before_dot(on);
                let _ = write!(self.out, "{part}");
            }
            Kind::Index(on, index) => {
                self.expr(on, POSTFIX);
                self.put("[");
                self.expr(index, 0);
                self.put("]");
            }
            Kind::Lend(place) => {
                self.put("&");
                self.place(place);
            }
            Kind::Chain(on, hole, rest) => {
                self.chains.push((*hole, on));
                self.expr(rest, POSTFIX);
            }
            Kind::Binary(op, a, b) => {
                let level = level_of(*op);
                // Comparisons don't follow each other; everything else is read from the left.
                let left = if level == COMPARE { COMPARE + 1 } else { level };
                self.two(a, op.sign(), b, left, level + 1);
            }
            Kind::Negate(a) => {
                self.put("-");
                // `-5` is one literal, and `--5` hard to read.
                let is_literal = matches!(a.kind, Kind::Lit(..) | Kind::Negate(_));
                let from = self.out.len();
                self.expr(a, if is_literal { POSTFIX + 1 } else { UNARY });
                // `-5.abs()` doesn't say what the sign belongs to.
                if !is_literal && self.out[from..].starts_with(|c: char| c.is_ascii_digit()) {
                    self.out.insert(from, '(');
                    self.put(")");
                }
            }
            Kind::Not(a) => {
                self.put("!");
                self.expr(a, UNARY);
            }
            Kind::Both(a, b) => self.two(a, "&&", b, AND, AND + 1),
            Kind::Either(a, b) => self.two(a, "||", b, OR, OR + 1),
            Kind::Default(a, b) => self.two(a, "??", b, DEFAULT + 1, DEFAULT + 1),
            Kind::In(a, b) => self.two(a, "in", b, COMPARE + 1, COMPARE + 1),
            Kind::Within(x, a, b, closed) => {
                self.expr(x, COMPARE + 1);
                self.put(" in ");
                self.expr(a, RANGE + 1);
                self.put(if *closed { ".." } else { "..<" });
                self.expr(b, RANGE + 1);
            }
            Kind::Is(a, pat) => {
                self.expr(a, COMPARE + 1);
                self.put(" is ");
                self.pat(pat);
            }
            Kind::Range(a, b, closed) => {
                self.expr(a, RANGE + 1);
                self.put(if *closed { ".." } else { "..<" });
                self.expr(b, RANGE + 1);
            }
            Kind::Quantifier {
                all,
                names,
                over,
                only,
                body,
            } => {
                self.put(if *all { "forall " } else { "exists " });
                self.list(names, |p, id| p.name(*id));
                self.put(" in ");
                self.expr(over, DEFAULT);
                if let Some(only) = only {
                    self.put(" where ");
                    self.expr(only, DEFAULT);
                }
                self.put(" { ");
                self.expr(body, 0);
                self.put(" }");
            }
            Kind::If(choice) => self.if_(choice, true),
            Kind::Match(choice) => self.match_(choice),
            Kind::List(items) => {
                self.put("[");
                self.list(items, |p, e| p.expr(e, 0));
                self.put("]");
            }
            Kind::Map(entries) => {
                self.put(if entries.is_empty() { "[:" } else { "[" });
                self.list(entries, |p, (k, v)| {
                    p.expr(k, 0);
                    p.put(": ");
                    p.expr(v, 0);
                });
                self.put("]");
            }
            Kind::Tuple(items) => {
                self.put("(");
                self.list(items, |p, e| p.expr(e, 0));
                self.put(")");
            }
            Kind::New(args) => {
                let Type::Named(def, _) = e.ty else {
                    panic!("a new {:?}", e.ty)
                };
                let def = &self.program.types[def];
                let Shape::Struct(fields) = &def.shape else {
                    panic!("a new value of something else than a struct")
                };
                self.name(def.name);
                self.args(args, fields);
            }
            Kind::With(on, fields) => {
                let Type::Named(def, _) = on.ty else {
                    panic!("a changed copy of {:?}", on.ty)
                };
                let Shape::Struct(all) = &self.program.types[def].shape else {
                    panic!("a changed copy of an enum")
                };
                self.before_dot(on);
                self.put("with(");
                self.list(fields, |p, (field, value)| {
                    p.name(all[*field].name.expect("fields have names"));
                    p.put(": ");
                    p.expr(value, 0);
                });
                self.put(")");
            }
            Kind::Case {
                case,
                args,
                implied,
            } => {
                let Type::Named(def, _) = e.ty else {
                    panic!("a case of {:?}", e.ty)
                };
                let def = &self.program.types[def];
                let Shape::Enum(cases) = &def.shape else {
                    panic!("a case of a struct")
                };
                if !implied {
                    self.name(def.name);
                }
                self.put(".");
                self.name(cases[*case].0);
                if !args.is_empty() {
                    self.args(args, &cases[*case].1);
                }
            }
            Kind::Lambda(lambda) => {
                match &lambda.params[..] {
                    [(Some(id), None)] => self.name(*id),
                    [(None, None)] => self.put("_"),
                    params => {
                        self.put("(");
                        self.list(params, |p, (id, ty)| {
                            match id {
                                Some(id) => p.name(*id),
                                None => p.put("_"),
                            }
                            if let Some(ty) = ty {
                                p.put(": ");
                                p.ty(ty);
                            }
                        });
                        self.put(")");
                    }
                }
                self.put(" => ");
                match &lambda.body {
                    Body::Expr(e) => self.expr(e, 0),
                    Body::Block(block) => self.block(block),
                }
            }
            Kind::Apply(on, args) => {
                self.expr(on, POSTFIX);
                self.put("(");
                self.list(args, |p, e| p.expr(e, 0));
                self.put(")");
            }
            Kind::Interpolation(parts) => self.interpolation(parts),
            Kind::Try(a) => {
                if let Kind::Await(inner) = &a.kind {
                    self.put("await ");
                    self.expr(inner, POSTFIX);
                } else {
                    self.expr(a, POSTFIX);
                }
                self.put("?");
            }
            Kind::FuncValue(func) => {
                let func = &self.program.funcs[*func];
                match func.owner {
                    Owner::Part(_) => self.member(func.name),
                    _ => self.name(func.name),
                }
            }
            Kind::Refine(def, value) => {
                self.name(self.program.types[*def].name);
                self.put(".from(");
                self.expr(value, 0);
                self.put(")");
            }
            Kind::Emit(event, args) => {
                self.member(*event);
                let program = self.program;
                let mut events = program.parts.iter().flat_map(|part| &part.events);
                let params = events.find(|e| e.name == *event).map(|e| &e.params[..]);
                let params = params.unwrap_or_default();
                let bare = args.iter().position(is_bare).filter(|_| args.len() > 1);
                self.put("(");
                self.list(args.iter().enumerate(), |p, (i, e)| {
                    if bare.is_some_and(|bare| i >= bare)
                        && let Some((name, _)) = params.get(i)
                    {
                        p.name(*name);
                        p.put(": ");
                    }
                    p.expr(e, 0);
                });
                self.put(")");
            }
            Kind::Await(a) => {
                self.put("await ");
                self.expr(a, POSTFIX);
            }
            Kind::Spawn(a) => {
                if e.ty != Type::Void {
                    self.put("spawn ");
                }
                self.expr(a, POSTFIX);
            }
            Kind::Sleep(time) => {
                self.put("clock.sleep(");
                self.expr(time, 0);
                self.put(")");
            }
            Kind::Background(work) => {
                self.put("in_background(");
                self.expr(work, 0);
                self.put(")");
            }
        }
    }

    fn interpolation(&mut self, parts: &'p [Piece]) {
        self.put("\"");
        for (i, part) in parts.iter().enumerate() {
            match part {
                Piece::Text(text) => {
                    // A `$` at the end would join with what follows.
                    let mut out = String::new();
                    escape_all(text, &mut out);
                    self.put(&out);
                }
                Piece::Value(e) => {
                    let follows = match parts.get(i + 1) {
                        Some(Piece::Text(text)) => text.chars().next(),
                        _ => None,
                    };
                    let is_apart = follows
                        .is_none_or(|c| c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_');
                    match e.kind {
                        Kind::Var(id) | Kind::Const(id) if is_apart && !self.is_hole(id) => {
                            self.put("$");
                            self.name(id);
                        }
                        Kind::Member(id)
                            if is_apart && !self.locals.contains(self.program.name(id)) =>
                        {
                            self.put("$");
                            self.name(id);
                        }
                        _ => {
                            self.put("${");
                            let was_flat = std::mem::replace(&mut self.is_flat, true);
                            self.expr(e, 0);
                            self.is_flat = was_flat;
                            self.put("}");
                        }
                    }
                }
            }
        }
        self.put("\"");
    }

    fn is_hole(&self, id: Id) -> bool {
        self.chains.iter().any(|(hole, _)| *hole == id)
    }
}
