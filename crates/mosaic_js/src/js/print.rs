//! Writes trees as text: with as few characters as possible, or for people.

mod literal;
mod stmt;

use mosaic_base::{Span, Symbol};

use super::names::Names;
use super::tree::{Binary, Binding, Call, Expr, FuncKind, Name, Prop, Unary, Var};
pub use literal::number;

/// A place in the text that comes from a place in a source: line and column of the text, and the start of the source's part. Without a source,
/// the text from here on is nobody's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// From 0.
    pub line: u32,
    /// From 0, in UTF-16 units.
    pub column: u32,
    /// Where it comes from.
    pub from: Option<Span>,
}

/// How strongly expressions bind.
mod level {
    pub const SEQ: u8 = 0;
    pub const ASSIGN: u8 = 1;
    pub const COND: u8 = 2;
    pub const ELSE: u8 = 3;
    pub const OR: u8 = 4;
    pub const AND: u8 = 5;
    pub const BIT_OR: u8 = 6;
    pub const POW: u8 = 14;
    pub const UNARY: u8 = 15;
    pub const POSTFIX: u8 = 16;
    pub const CALL: u8 = 17;
    pub const NEW: u8 = 18;
    pub const TOP: u8 = 19;
}

/// The level of an operator.
const fn binding_power(op: Binary) -> u8 {
    use Binary as B;
    match op {
        B::Else => level::ELSE,
        B::Or => level::OR,
        B::And => level::AND,
        B::BitOr => level::BIT_OR,
        B::BitXor => 7,
        B::BitAnd => 8,
        B::Eq | B::Ne | B::LooseEq | B::LooseNe => 9,
        B::Lt | B::Le | B::Gt | B::Ge | B::In | B::InstanceOf => 10,
        B::Shl | B::Shr | B::UShr => 11,
        B::Add | B::Sub => 12,
        B::Mul | B::Div | B::Rem => 13,
        B::Pow => level::POW,
    }
}

const fn sign(op: Binary) -> &'static str {
    use Binary as B;
    match op {
        B::Add => "+",
        B::Sub => "-",
        B::Mul => "*",
        B::Div => "/",
        B::Rem => "%",
        B::Pow => "**",
        B::BitAnd => "&",
        B::BitOr => "|",
        B::BitXor => "^",
        B::Shl => "<<",
        B::Shr => ">>",
        B::UShr => ">>>",
        B::Eq => "===",
        B::Ne => "!==",
        B::LooseEq => "==",
        B::LooseNe => "!=",
        B::Lt => "<",
        B::Le => "<=",
        B::Gt => ">",
        B::Ge => ">=",
        B::In => "in",
        B::InstanceOf => "instanceof",
        B::And => "&&",
        B::Or => "||",
        B::Else => "??",
    }
}

/// Writes text.
pub struct Printer<'a> {
    names: &'a Names,
    /// For people.
    pretty: bool,
    out: String,
    indent: usize,
    /// Where a statement or the value of an arrow function begins: `{` and `function` would mean something else there.
    start: usize,
    /// In the first part of a `for`, where `in` would end it.
    no_in: bool,
    maps: Vec<Mapping>,
    maps_wanted: bool,
    /// The line that is being written, and where it begins.
    line: u32,
    line_start: usize,
    /// How far UTF-16 columns were counted: up to a byte, and the column there.
    counted: (usize, u32),
}

impl<'a> Printer<'a> {
    /// Writes nothing yet.
    pub fn new(names: &'a Names, pretty: bool, maps_wanted: bool) -> Self {
        Self {
            names,
            pretty,
            out: String::new(),
            indent: 0,
            start: usize::MAX,
            no_in: false,
            maps: Vec::new(),
            maps_wanted,
            line: 0,
            line_start: 0,
            counted: (0, 0),
        }
    }

    /// The text and where it comes from.
    pub fn finish(self) -> (String, Vec<Mapping>) {
        (self.out, self.maps)
    }

    /// How much has been written.
    pub fn len(&self) -> usize {
        self.out.len()
    }

    /// Whether nothing has been written.
    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// Writes something as it is.
    pub fn raw(&mut self, text: &str) {
        if let (Some(last), Some(next)) = (self.out.as_bytes().last(), text.as_bytes().first())
            && is_word(*last)
            && is_word(*next)
        {
            self.out.push(' ');
        }
        self.out.push_str(text);
        if text.contains('\n') {
            self.line += text.matches('\n').count() as u32;
            self.line_start = self.out.rfind('\n').expect("there is one") + 1;
            self.counted = (self.line_start, 0);
        }
    }

    /// Writes a sign, which never needs a space.
    fn sign(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn space(&mut self) {
        if self.pretty {
            self.out.push(' ');
        }
    }

    /// Begins a new line in readable text.
    pub fn new_line(&mut self) {
        if self.pretty {
            self.out.push('\n');
            self.line += 1;
            self.line_start = self.out.len();
            self.counted = (self.line_start, 0);
            for _ in 0..self.indent {
                self.out.push_str("  ");
            }
        }
    }

    /// Remembers where what follows comes from.
    pub fn map(&mut self, from: Option<Span>) {
        if !self.maps_wanted {
            return;
        }
        // Readers of source maps look at one line only.
        let is_known = |m: &Mapping| m.from == from && m.line == self.line;
        if self.maps.last().is_some_and(is_known) {
            return;
        }
        let (from_byte, column) = self.counted;
        let more: usize = self.out[from_byte..].chars().map(char::len_utf16).sum();
        self.counted = (self.out.len(), column + more as u32);
        let mapping = Mapping {
            line: self.line,
            column: self.counted.1,
            from,
        };
        match self.maps.last_mut() {
            Some(last) if (last.line, last.column) == (mapping.line, mapping.column) => {
                *last = mapping;
            }
            _ => self.maps.push(mapping),
        }
    }

    fn at(&mut self, at: Span) {
        if at != Span::default() {
            self.map(Some(at));
        }
    }

    fn list<T>(&mut self, items: &[T], mut one: impl FnMut(&mut Self, &T)) {
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.sign(",");
                self.space();
            }
            one(self, item);
        }
    }

    // Names

    /// Writes the name of a variable.
    pub fn var(&mut self, var: Var) {
        self.raw(self.names.var(var));
    }

    /// Writes the name of a property.
    pub fn name(&mut self, name: Name) {
        self.raw(self.names.property(name));
    }

    fn binding(&mut self, b: &Binding) {
        match b {
            Binding::Var(var) => self.var(*var),
            Binding::Array(parts, rest) => {
                self.sign("[");
                self.list(parts, |p, part| {
                    if let Some((name, default)) = part {
                        p.binding(name);
                        p.default(default.as_ref());
                    }
                });
                if let Some(rest) = rest {
                    if !parts.is_empty() {
                        self.sign(",");
                        self.space();
                    }
                    self.sign("...");
                    self.var(*rest);
                } else if matches!(parts.last(), Some(None)) {
                    self.sign(",");
                }
                self.sign("]");
            }
            Binding::Object(parts) => {
                self.sign("{");
                self.space();
                self.list(parts, |p, (key, name, default)| {
                    let same = matches!(name, Binding::Var(v) if p.names.var(*v) == p.names.property(*key));
                    p.name(*key);
                    if !same {
                        p.sign(":");
                        p.space();
                        p.binding(name);
                    }
                    p.default(default.as_ref());
                });
                self.space();
                self.sign("}");
            }
        }
    }

    fn default(&mut self, value: Option<&Expr>) {
        if let Some(value) = value {
            self.space();
            self.sign("=");
            self.space();
            self.expr(value, level::ASSIGN);
        }
    }

    // Expressions

    /// Writes an expression, in brackets if it binds less strongly than `least`.
    pub fn expr(&mut self, e: &Expr, least: u8) {
        // The way to an element can have thousands of steps, of which none needs brackets around those before it.
        let is_step = matches!(e, Expr::Member(..) | Expr::Index(..)) && least <= level::CALL;
        let mut needed = !is_step && self.level(e) < least;
        if let Expr::Assign(_, sides) = e
            && matches!(sides.0, Expr::Object(_))
        {
            // `({ a, b } = c)`: brackets around the object alone would make it a value.
            needed |= self.out.len() == self.start;
        }
        let no_in = self.no_in;
        if needed {
            self.sign("(");
            self.no_in = false;
        }
        self.bare(e);
        if needed {
            self.sign(")");
            self.no_in = no_in;
        }
    }

    fn level(&self, e: &Expr) -> u8 {
        match e {
            Expr::Seq(_) => level::SEQ,
            Expr::Assign(..) | Expr::Yield(_) | Expr::YieldAll(_) => level::ASSIGN,
            // Nobody knows what is in there.
            Expr::Raw(_) => level::SEQ,
            Expr::Func(f) if f.kind == FuncKind::Arrow => level::ASSIGN,
            Expr::Func(_) => level::TOP,
            Expr::Cond(_) => level::COND,
            Expr::Binary(Binary::In, _) if self.no_in => level::SEQ,
            Expr::Binary(op, _) => binding_power(*op),
            Expr::Unary(..) | Expr::Await(_) => level::UNARY,
            Expr::Undefined | Expr::Bool(_) if !self.pretty => level::UNARY,
            Expr::Num(x) if x.is_infinite() && !self.pretty => binding_power(Binary::Div),
            Expr::Num(x) if x.is_sign_negative() && !x.is_nan() => level::UNARY,
            Expr::New(call) if call.args.is_empty() && !self.pretty => level::POSTFIX,
            Expr::Big(digits) if digits.as_str().starts_with('-') => level::UNARY,
            Expr::Update { .. } => level::POSTFIX,
            Expr::Call(_) => level::CALL,
            Expr::Member(of, _, optional) => self.member_level(of, *optional),
            Expr::Index(parts, optional) => self.member_level(&parts.0, *optional),
            _ => level::TOP,
        }
    }

    /// `new a.b()` is fine, `new a().b()` means something else.
    fn member_level(&self, of: &Expr, optional: bool) -> u8 {
        if optional {
            level::CALL
        } else {
            self.level(of).clamp(level::CALL, level::NEW)
        }
    }

    fn bare(&mut self, e: &Expr) {
        match e {
            Expr::Undefined => self.raw(if self.pretty { "undefined" } else { "void 0" }),
            Expr::Null => self.raw("null"),
            Expr::Bool(value) => self.raw(match (self.pretty, value) {
                (true, true) => "true",
                (true, false) => "false",
                (false, true) => "!0",
                (false, false) => "!1",
            }),
            Expr::Num(x) => {
                let text = number(*x, self.pretty);
                // `- -1`
                if text.starts_with('-') && self.out.ends_with('-') {
                    self.out.push(' ');
                }
                self.raw(&text);
            }
            Expr::Big(digits) => {
                if digits.as_str().starts_with('-') && self.out.ends_with('-') {
                    self.out.push(' ');
                }
                self.raw(digits.as_str());
                self.sign("n");
            }
            Expr::Str(text) => {
                self.raw(&literal::string(text.as_str(), self.pretty));
            }
            Expr::Regex(text) => {
                // `a / /b/`
                if self.out.ends_with('/') || self.out.ends_with('<') {
                    self.out.push(' ');
                }
                self.raw(text.as_str());
            }
            Expr::Raw(text) => self.raw(text.as_str()),
            Expr::Template(parts) => {
                let (texts, inner) = &**parts;
                self.sign("`");
                for (i, text) in texts.iter().enumerate() {
                    self.raw(&literal::template(text.as_str()));
                    if let Some(e) = inner.get(i) {
                        self.sign("${");
                        self.expr(e, level::SEQ);
                        self.sign("}");
                    }
                }
                self.sign("`");
            }
            Expr::Var(var) => self.var(*var),
            Expr::Global(name) => self.raw(name.as_str()),
            Expr::This => self.raw("this"),
            Expr::Hole => {}
            Expr::Array(items) => {
                self.sign("[");
                self.items(items);
                if matches!(items.last(), Some(Expr::Hole)) {
                    self.sign(",");
                }
                self.sign("]");
            }
            Expr::Object(props) => {
                let first = self.out.len() == self.start;
                if first {
                    self.sign("(");
                }
                self.object(props);
                if first {
                    self.sign(")");
                }
            }
            Expr::Func(f) => {
                let first = self.out.len() == self.start && f.kind != FuncKind::Arrow;
                if first {
                    self.sign("(");
                }
                self.func(f, None);
                if first {
                    self.sign(")");
                }
            }
            Expr::Unary(op, a) => {
                self.unary(*op);
                self.expr(a, level::UNARY);
            }
            Expr::Update { up, prefix, of } => {
                let sign = if *up { "++" } else { "--" };
                if *prefix {
                    // `a + ++b`
                    if self.out.ends_with(&sign[..1]) {
                        self.out.push(' ');
                    }
                    self.sign(sign);
                }
                self.expr(of, level::POSTFIX);
                if !*prefix {
                    self.sign(sign);
                }
            }
            Expr::Binary(op, sides) => self.binary(*op, &sides.0, &sides.1),
            Expr::Assign(op, sides) => {
                self.expr(&sides.0, level::POSTFIX);
                self.space();
                if let Some(op) = op {
                    self.sign(sign(*op));
                }
                self.sign("=");
                self.space();
                self.expr(&sides.1, level::ASSIGN);
            }
            Expr::Cond(parts) => {
                self.expr(&parts.0, level::ELSE);
                self.space();
                self.sign("?");
                self.space();
                let no_in = std::mem::replace(&mut self.no_in, false);
                self.expr(&parts.1, level::ASSIGN);
                self.no_in = no_in;
                self.space();
                self.sign(":");
                self.space();
                self.expr(&parts.2, level::ASSIGN);
            }
            Expr::Call(call) => self.call(call),
            Expr::New(call) => {
                self.at(call.at);
                self.raw("new");
                self.raw(" ");
                self.expr(&call.callee, level::NEW);
                if !call.args.is_empty() || self.pretty {
                    self.arguments(&call.args);
                }
            }
            Expr::Member(of, name, optional) => {
                self.object_of(of);
                self.sign(if *optional { "?." } else { "." });
                self.sign(self.names.property(*name));
            }
            Expr::Index(parts, optional) => {
                self.object_of(&parts.0);
                self.sign(if *optional { "?.[" } else { "[" });
                self.expr(&parts.1, level::SEQ);
                self.sign("]");
            }
            Expr::Seq(parts) => {
                self.list(parts, |p, e| p.expr(e, level::ASSIGN));
            }
            Expr::Spread(a) => {
                self.sign("...");
                self.expr(a, level::ASSIGN);
            }
            Expr::Yield(value) => {
                self.raw("yield");
                if let Some(value) = value {
                    self.space();
                    self.expr(value, level::ASSIGN);
                }
            }
            Expr::YieldAll(value) => {
                self.raw("yield*");
                self.space();
                self.expr(value, level::ASSIGN);
            }
            Expr::Await(value) => {
                self.raw("await");
                self.space();
                self.expr(value, level::UNARY);
            }
        }
    }

    fn object_of(&mut self, e: &Expr) {
        // `1.a` would be a number and a name.
        let is_number = matches!(e, Expr::Num(_));
        self.expr(e, if is_number { u8::MAX } else { level::CALL });
    }

    fn unary(&mut self, op: Unary) {
        match op {
            Unary::Not => self.sign("!"),
            Unary::BitNot => self.sign("~"),
            Unary::Neg | Unary::Plus => {
                let sign = if op == Unary::Neg { "-" } else { "+" };
                if self.out.ends_with(sign) {
                    self.out.push(' ');
                }
                self.sign(sign);
            }
            Unary::Typeof => self.raw("typeof"),
            Unary::Void => self.raw("void"),
            Unary::Delete => self.raw("delete"),
        }
        if matches!(op, Unary::Typeof | Unary::Void | Unary::Delete) && self.pretty {
            self.out.push(' ');
        }
    }

    fn binary(&mut self, op: Binary, a: &Expr, b: &Expr) {
        // Chains go to the left and may be long.
        let level = binding_power(op);
        let (mut left, mut right) = (level, level + 1);
        match op {
            Binary::Pow => (left, right) = (level::POSTFIX, level),
            // `a ?? b || c` isn't allowed without brackets.
            Binary::Else => (left, right) = (level::BIT_OR, level::BIT_OR),
            // It doesn't matter how these are grouped.
            Binary::And | Binary::Or => right = level,
            _ => {}
        }
        if op == Binary::Else && matches!(a, Expr::Binary(Binary::Else, _)) {
            left = level;
        }
        self.expr(a, left);
        let is_word = matches!(op, Binary::In | Binary::InstanceOf);
        if self.pretty {
            self.out.push(' ');
        }
        if is_word {
            self.raw(sign(op));
        } else {
            // `a-- > b` and `a < !--b` can't be read as comments of HTML.
            if op == Binary::Gt && self.out.ends_with("--") {
                self.out.push(' ');
            }
            self.sign(sign(op));
        }
        self.space();
        self.expr(b, right);
    }

    fn call(&mut self, call: &Call) {
        // The browser gives the place of the name before the bracket, or of what is called.
        if let Expr::Member(of, name, optional) = &call.callee {
            self.object_of(of);
            self.sign(if *optional { "?." } else { "." });
            self.at(call.at);
            self.sign(self.names.property(*name));
        } else {
            self.at(call.at);
            self.expr(&call.callee, level::CALL);
        }
        if call.optional {
            self.sign("?.");
        }
        self.arguments(&call.args);
    }

    fn arguments(&mut self, args: &[Expr]) {
        self.sign("(");
        self.items(args);
        self.sign(")");
    }

    /// Items between brackets, on lines of their own when there are many.
    fn items(&mut self, items: &[Expr]) {
        let lines = self.pretty && is_long(items);
        if lines {
            self.indent += 1;
        }
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.sign(",");
                if !lines {
                    self.space();
                }
            }
            if lines {
                self.new_line();
            }
            self.expr(item, level::ASSIGN);
        }
        if lines {
            self.indent -= 1;
            self.sign(",");
            self.new_line();
        }
    }

    fn object(&mut self, props: &[Prop]) {
        if props.is_empty() {
            self.sign("{}");
            return;
        }
        let has_long = props.iter().any(|p| match p {
            Prop::Named(_, e) | Prop::Text(_, e) | Prop::Computed(_, e) => {
                matches!(e, Expr::Func(f) if f.body.len() > 1)
            }
            Prop::Spread(_) => false,
            Prop::Getter(..) => true,
        });
        let lines = self.pretty && (props.len() > 5 || has_long);
        self.sign("{");
        if lines {
            self.indent += 1;
        } else {
            self.space();
        }
        for (i, prop) in props.iter().enumerate() {
            if i > 0 {
                self.sign(",");
                if !lines {
                    self.space();
                }
            }
            if lines {
                self.new_line();
            }
            self.prop(prop);
        }
        if lines {
            self.indent -= 1;
            self.sign(",");
            self.new_line();
        } else {
            self.space();
        }
        self.sign("}");
    }

    fn prop(&mut self, prop: &Prop) {
        match prop {
            Prop::Named(name, value) => {
                let short = self.names.property(*name);
                self.raw(short);
                if let Expr::Var(var) = value
                    && self.names.var(*var) == short
                {
                    return;
                }
                if let Expr::Func(f) = value
                    && f.kind == FuncKind::Function
                    && !f.is_async
                {
                    self.parameters(f);
                    self.space();
                    self.braces(&f.body);
                    return;
                }
                self.after_name(value);
            }
            Prop::Text(text, value) => {
                self.key(*text);
                self.after_name(value);
            }
            Prop::Computed(name, value) => {
                self.sign("[");
                self.expr(name, level::ASSIGN);
                self.sign("]");
                self.after_name(value);
            }
            Prop::Spread(value) => {
                self.sign("...");
                self.expr(value, level::ASSIGN);
            }
            Prop::Getter(name, f) => {
                self.raw("get");
                self.raw(self.names.property(*name));
                self.parameters(f);
                self.space();
                self.braces(&f.body);
            }
        }
    }

    fn key(&mut self, text: Symbol) {
        let text = text.as_str();
        if literal::is_name(text) || literal::is_index(text) {
            self.raw(text);
        } else {
            self.raw(&literal::key(text, self.pretty));
        }
    }

    fn after_name(&mut self, value: &Expr) {
        self.sign(":");
        self.space();
        self.expr(value, level::ASSIGN);
    }
}

const fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || b > 127
}

/// Whether readable text has each item on its own line.
fn is_long(items: &[Expr]) -> bool {
    fn size(e: &Expr, left: usize) -> usize {
        if left == 0 {
            return 0;
        }
        match e {
            Expr::Object(props) => 2 + props.len() * 3,
            Expr::Array(items) => items
                .iter()
                .take(40)
                .fold(1, |sum, e| sum + size(e, left - 1)),
            Expr::Call(call) => call.args.iter().fold(2, |sum, e| sum + size(e, left - 1)),
            Expr::Str(text) => 1 + text.as_str().len() / 8,
            // Its own lines are enough.
            Expr::Func(_) => 0,
            _ => 1,
        }
    }
    items.len() > 1 && items.iter().take(40).map(|e| size(e, 4)).sum::<usize>() > 24
}
