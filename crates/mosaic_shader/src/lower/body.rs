//! One function.

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::{CompId, Expr, FuncBody, FuncId, Local, LocalId, PlaceRoot, StmtKind};
use mosaic_ir::{ExprKind, visit};

use super::{Instance, Loops, Lower, Origin};
use crate::Site;
use crate::shape::{Shape, plain};

/// A value that is written as a constant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Known {
    Int(i64),
    /// With all digits of the processor. The text has the nearest number with 32 bits.
    Float(f64),
}

/// A value: a text that only computes. Everything that can be noticed has been written before it, as statements.
#[derive(Clone, Debug)]
pub(super) struct Val {
    pub text: String,
    pub shape: Shape,
    /// Reads something that can still change.
    pub varies: bool,
    pub known: Option<Known>,
    /// Data as it was read, a constant, or a product of these: no compiler can see a sum in it. See [`Body::factors`].
    pub is_data: bool,
}

impl Val {
    pub fn new(text: impl Into<String>, shape: Shape) -> Self {
        Self {
            text: text.into(),
            shape,
            varies: false,
            known: None,
            is_data: false,
        }
    }

    /// Made of others.
    pub fn of(text: impl Into<String>, shape: Shape, parts: &[&Self]) -> Self {
        Self {
            varies: parts.iter().any(|part| part.varies),
            ..Self::new(text, shape)
        }
    }

    pub fn error() -> Self {
        Self::new("", Shape::Error)
    }

    pub fn void() -> Self {
        Self::new("", Shape::Void)
    }

    pub fn never() -> Self {
        Self::new("", Shape::Never)
    }

    /// Whether there is something to compute with.
    pub fn is_there(&self) -> bool {
        !matches!(self.shape, Shape::Error | Shape::Never)
    }

    /// A name, a member of one, or a constant: writing it twice costs nothing.
    pub fn is_short(&self) -> bool {
        self.known.is_some()
            || self
                .text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    }
}

/// The function that is being translated.
pub(super) struct Body<'a, 'l> {
    pub cx: &'l mut Lower<'a>,
    pub locals: &'a IndexVec<LocalId, Local>,
    pub owner: Option<CompId>,
    /// Shapes of the locals that have been introduced.
    pub shapes: IndexVec<LocalId, Option<Shape>>,
    /// The numbers of those that name a constant.
    pub known: IndexVec<LocalId, Option<Known>>,
    /// Whether what they get first is data as it was read.
    pub data: IndexVec<LocalId, bool>,
    /// Declarations at the start.
    pub top: String,
    /// The statements being written.
    pub out: String,
    /// Nothing gets here, so nothing is written.
    pub dead: bool,
    pub span: Span,
    /// Constant lists that this function uses, by the function that makes them.
    pub constants: Vec<(String, String)>,
    pub loops: Loops,
    /// Where the last loop is that has been written or begun, or the call of a function with one.
    pub last_loop: Option<Span>,
    /// Rounds that it takes to make those constant lists.
    pub for_constants: u32,
    /// Loops are counted, and nothing else sees the count after this function.
    pub is_entry: bool,
    /// Whether a parameter is or has a list.
    takes_lists: bool,
    ret: Option<Shape>,
    /// The first parameter, if its last value is part of the result.
    this: Option<Shape>,
    temps: u32,
}

/// Stands for the result of a function whose result isn't known yet.
const NO_RESULT: &str = "NO_RESULT";

impl<'a, 'l> Body<'a, 'l> {
    pub fn new(
        cx: &'l mut Lower<'a>,
        locals: &'a IndexVec<LocalId, Local>,
        owner: Option<CompId>,
    ) -> Self {
        Self {
            cx,
            locals,
            owner,
            shapes: locals.iter().map(|_| None).collect(),
            known: locals.iter().map(|_| None).collect(),
            data: locals.iter().map(|_| false).collect(),
            top: String::new(),
            out: String::new(),
            dead: false,
            span: Span::default(),
            constants: Vec::new(),
            loops: Loops::default(),
            last_loop: None,
            for_constants: 0,
            is_entry: false,
            takes_lists: false,
            ret: None,
            this: None,
            temps: 0,
        }
    }

    /// Whether a function is one that shaders can call. Says so if not.
    pub fn can_call(cx: &mut Lower<'a>, func: FuncId, span: Span) -> bool {
        let func = &cx.program.funcs[func];
        let what = format!("`{}`", func.name);
        let why = match &func.body {
            _ if func.is_async => "It can't wait for anything.",
            _ if !func.generics.is_empty() => "It has type parameters.",
            _ if func.captures > 0 => "It is a function value.",
            FuncBody::Extern(..) => "It belongs to a library that isn't written in Mosaic.",
            FuncBody::None => "It is a function of a service, and shaders can only compute.",
            FuncBody::Expr(_) | FuncBody::Intrinsic(_) | FuncBody::Kernel(_) => return true,
        };
        cx.problem(span, &what, why);
        false
    }

    /// Translates everything, and gives the text of the function. `gets_data` says that its arguments are data as it was read.
    pub fn function(
        mut self,
        origin: Origin<'a>,
        params: Vec<Shape>,
        number: usize,
        gets_data: bool,
    ) -> Option<(Instance, String)> {
        let problems = self.cx.problems.len();
        self.this = origin.changes_self.then(|| params[0]);
        self.takes_lists = params.iter().any(|shape| self.cx.shapes.has_list(*shape));
        let mut header = Vec::new();
        let mut copies = String::new();
        for (i, shape) in params.iter().enumerate() {
            let local = LocalId(i as u32);
            self.shapes[local] = Some(*shape);
            self.data[local] = gets_data && !(origin.changes_self && i == 0);
            if matches!(shape, Shape::Void | Shape::Never) {
                continue;
            }
            let (ty, name) = (self.cx.shapes.name(*shape).to_owned(), self.name(local));
            // Parameters can't be changed in WGSL, and lists in them can't be read at a position that isn't constant everywhere.
            if (origin.changes_self && i == 0) || self.cx.shapes.has_list(*shape) {
                header.push(format!("{ty} {name}_in"));
                copies += &format!("{ty} {name} = {name}_in;\n");
            } else {
                header.push(format!("{ty} {name}"));
            }
        }
        let value = self.expr(origin.body);
        if !self.dead {
            self.leave(&value);
        }
        if self.cx.problems.len() > problems {
            return None;
        }
        let ret = self.ret.unwrap_or(Shape::Never);
        if ret == Shape::Error {
            return None;
        }
        let whole = self.whole(ret);
        let name = format!("f{number}_{}", plain(origin.name.as_str()));
        let ty = self.cx.shapes.name(whole).to_owned();
        self.loops.always = self.loops.always.saturating_add(self.for_constants);
        self.loops.unseen = self.loops.unseen.saturating_add(self.for_constants);
        let mut text = copies + &self.top + &self.out;
        // Those of a constant are left to the functions that read it, so that it can still be made only once in each.
        if !origin.is_constant && self.loops.always > 0 {
            text.insert_str(0, &added(self.loops.always));
            self.loops.always = 0;
        }
        // Some languages want to see that every way through ends with a result.
        let last = text.trim_end().lines().next_back();
        if ty != "void" && !last.is_some_and(|line| line.starts_with("return ")) {
            text += &format!("return {NO_RESULT};\n");
        }
        text = text.replace(NO_RESULT, &self.cx.shapes.zero(whole));
        let uses_run = text.contains("RUN") || text.contains("run.");
        if uses_run {
            header.insert(0, "RUN".into());
        }
        text = format!("{ty} {name}({}) {{\n{text}}}\n", header.join(", "));
        let instance = Instance {
            name,
            params,
            ret,
            whole,
            uses_run,
            loops: self.loops,
        };
        Some((instance, text))
    }

    /// What the function gives in the shader, if it gives `ret` in the program.
    fn whole(&mut self, ret: Shape) -> Shape {
        match (self.this, ret) {
            (Some(this), Shape::Void | Shape::Never) => this,
            (Some(this), ret) => self.cx.shapes.tuple(vec![this, ret]),
            (None, ret) => ret,
        }
    }

    /// Ends the function with a value.
    pub fn leave(&mut self, value: &Val) {
        if value.shape == Shape::Never {
            return;
        }
        let ret = self.same(self.ret.unwrap_or(value.shape), value.shape);
        self.ret = Some(ret);
        let whole = self.whole(ret);
        let this = |shape| self.given(&Val::new(self.name(LocalId(0)), shape));
        let text = match (self.this, ret) {
            (_, Shape::Error) => String::new(),
            (None, _) => self.given(value),
            (Some(shape), Shape::Void) => this(shape),
            (Some(shape), _) => format!(
                "make_{}({}, {})",
                self.cx.shapes.name(whole),
                this(shape),
                self.given(value)
            ),
        };
        // A structure that nothing says anything about is still a value.
        let text = if text.is_empty() {
            "return;".into()
        } else {
            format!("return {text};")
        };
        if self.is_entry
            && let Some(last) = self.last_loop
        {
            let span = std::mem::replace(&mut self.span, last);
            let look = self.look();
            self.emit(&format!("{look};"));
            self.span = span;
        }
        self.emit(&text);
        self.loops.left = true;
        self.loops.doubts += 1;
        self.dead = true;
    }

    /// Ends the function after something has stopped.
    pub fn leave_stopped(&mut self) {
        self.emit(&format!("return {NO_RESULT};"));
        self.loops.left = true;
        self.dead = true;
    }

    /// The shape of something that is `a` or `b`.
    pub fn same(&mut self, a: Shape, b: Shape) -> Shape {
        match (a, b) {
            (Shape::Error, _) | (_, Shape::Error) => Shape::Error,
            (Shape::Never, other) | (other, Shape::Never) => other,
            _ if a == b => a,
            _ => {
                let span = self.span;
                self.cx.problem(
                    span,
                    "a list whose number of items changes",
                    "It has no memory that grows. Everything that can be here needs the same number of items.",
                );
                Shape::Error
            }
        }
    }

    /// Writes a statement.
    pub fn emit(&mut self, line: &str) {
        if !self.dead {
            self.out += line;
            self.out.push('\n');
        }
    }

    /// Runs `f` with an empty text, and gives what it wrote, and whether nothing gets to its end. It is for what doesn't always happen.
    pub fn apart<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (String, bool, T) {
        let out = std::mem::take(&mut self.out);
        let dead = self.dead;
        self.loops.doubts += 1;
        let result = f(self);
        self.loops.doubts -= 1;
        let out = std::mem::replace(&mut self.out, out);
        let ends = std::mem::replace(&mut self.dead, dead);
        (out, ends, result)
    }

    pub fn temp(&mut self) -> String {
        self.temps += 1;
        format!("t{}", self.temps)
    }

    /// Puts a value into a variable of its own, so that it is computed here.
    pub fn pin(&mut self, value: Val) -> Val {
        match value.shape {
            Shape::Error | Shape::Never => value,
            Shape::Void => {
                if !value.text.is_empty() {
                    self.emit(&format!("{};", value.text));
                }
                Val::void()
            }
            shape => {
                let name = self.temp();
                self.declare(&name, &value);
                Val {
                    is_data: value.is_data,
                    ..Val::new(name, shape)
                }
            }
        }
    }

    /// Something that can be written more than once.
    pub fn short(&mut self, value: Val) -> Val {
        if value.is_short() {
            value
        } else {
            self.pin(value)
        }
    }

    pub fn declare(&mut self, name: &str, value: &Val) {
        let ty = self.cx.shapes.name(value.shape).to_owned();
        let text = self.copied(value, value.varies);
        self.emit(&format!("{ty} {name} = {text};"));
    }

    /// The text of a value that goes into a variable. `changes` says whether what it is read from can change while the variable is read: then
    /// `Shapes::aparts` says why lists are special. What a function gives never does, because that has gone through [`Self::given`].
    pub fn copied(&self, value: &Val, changes: bool) -> String {
        if changes && self.cx.shapes.has_list(value.shape) && !value.text.ends_with(')') {
            format!("mo_apart({})", value.text)
        } else {
            value.text.clone()
        }
    }

    /// The same for what leaves the function, alone or in a structure. A parameter is a copy of something that can change later.
    pub fn given(&self, value: &Val) -> String {
        self.copied(value, value.varies || self.takes_lists)
    }

    /// The name of a local in the shader.
    pub fn name(&self, local: LocalId) -> String {
        format!("{}_l{}", plain(self.locals[local].name.as_str()), local.0)
    }

    /// The number of a new place where the run can stop.
    pub fn site(&mut self, message: Option<Symbol>) -> String {
        self.cx.sites.push(Site {
            span: self.span,
            message,
        });
        format!("{}u", (self.cx.sites.len() - 1) * 8)
    }

    /// The values of expressions, computed in their order.
    pub fn operands(&mut self, all: &[&'a Expr]) -> Vec<Val> {
        let mut values = Vec::with_capacity(all.len());
        for (i, e) in all.iter().enumerate() {
            let value = self.expr(e);
            let changes = value.varies && all[i + 1..].iter().any(|e| changes_locals(e));
            values.push(if changes { self.pin(value) } else { value });
        }
        values
    }
}

/// A statement for rounds of loops that nothing has counted yet.
pub(super) fn added(rounds: u32) -> String {
    format!("run.rounds = run.rounds + {rounds}u;\n")
}

/// Whether an expression changes a local. What it calls can't.
pub(super) fn changes_locals(e: &Expr) -> bool {
    struct Find(bool);
    impl visit::Visitor for Find {
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(&e.kind, ExprKind::CallMut(_, _, place, _) if matches!(place.root, PlaceRoot::Local(_)));
            if !self.0 {
                visit::read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &mosaic_ir::Stmt) {
            self.0 |= matches!(s.kind, StmtKind::Assign(..) | StmtKind::AssignOp(..));
            if !self.0 {
                visit::read::walk_stmt(self, s);
            }
        }
    }
    let mut find = Find(false);
    visit::Visitor::expr(&mut find, e);
    find.0
}
