//! Runs code on values that may depend on inputs.
//!
//! What code computes becomes nodes of a [`Graph`]. After an `if` whose condition depends on the input, both branches are run and what they
//! leave behind is chosen by the condition. Loops are unrolled until ranges show that no other round can happen. Where the program can stop is
//! kept as conditions, and so is where something happens that isn't followed: such inputs have to be run on their own.
//!
//! With known values everything folds to constants, so this is also how code is run for one input. All constants are computed with
//! [`mosaic_ir::const_intrinsics`], which define the language.

mod call;
mod expr;
mod intrinsic;
mod lanes;
mod place;
mod reach;
mod stmt;

use std::collections::HashMap;

use mosaic_base::Span;
use mosaic_ir::{Dim, FuncId, GlobalId, IntTy, Program, Ty, TyId};

use super::graph::Graph;
use super::op::{Id, Op, RealOp, Scalar};
use super::value::Value;

/// Where the program stops.
#[derive(Clone, Debug)]
pub(crate) struct Stop {
    /// For which inputs.
    pub when: Id,
    pub span: Span,
    pub why: String,
}

/// Something that isn't followed.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Gap {
    pub span: Span,
    pub what: String,
}

/// This code isn't reached, or not left at its end, for any input.
#[derive(Clone, Copy, Debug)]
struct Left;

type Result<T = Value> = std::result::Result<T, Left>;

type Locals = Vec<Option<Value>>;

/// How much work a [`Tracer`] does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Expressions.
    pub steps: u64,
    /// Nodes of the graph.
    pub nodes: usize,
    /// Rounds of a loop when it depends on the input how many there are.
    pub rounds: usize,
}

/// Calls inside of calls.
const DEPTH: usize = 64;

/// Longest text and list.
const LONGEST: usize = 1 << 16;

impl Limits {
    /// For all inputs at once.
    pub const ALL: Self = Self {
        steps: 2_000_000,
        nodes: 400_000,
        rounds: 300,
    };

    /// For one input.
    pub const ONE: Self = Self {
        steps: 2_000_000,
        nodes: 4_000_000,
        rounds: usize::MAX,
    };
}

/// A stretch of code that is entered in one place and left in another: a call or a loop.
#[derive(Debug)]
struct Scope {
    /// When it is entered.
    entered: Id,
    /// When what runs now is reached, once it is entered.
    path: Id,
    /// When the program stops inside, or something isn't followed.
    dead: Vec<Id>,
    /// When the function is left early, with what, and what its first parameter is then.
    returned: Vec<(Id, Value, Option<Value>)>,
    /// When the loop is left early, and the locals then.
    broken: Vec<(Id, Locals)>,
    /// When a round of the loop is, and the locals then.
    skipped: Vec<(Id, Locals)>,
}

/// How many ways out of a scope there were at some point.
#[derive(Clone, Copy)]
struct Mark([usize; 4]);

/// See the [module](self).
pub(crate) struct Tracer<'p> {
    pub program: &'p Program,
    pub g: Graph,
    scope: Scope,
    pub stops: Vec<Stop>,
    /// Inputs that need to be run on their own.
    pub open: Id,
    pub gaps: Vec<Gap>,
    span: Span,
    /// Module constants, or why one isn't known.
    globals: HashMap<GlobalId, std::result::Result<Value, String>>,
    /// The local that holds the first parameter of the function that runs, if the caller gets its last value.
    first: Option<usize>,
    depth: usize,
    steps: u64,
    limits: Limits,
}

/// What a function does.
#[derive(Clone, Debug)]
pub(crate) struct Traced {
    /// `None` if it never gets to its end.
    pub value: Option<Value>,
    /// Its stops, in the order in which they are reached.
    pub stops: Vec<Stop>,
    /// For which inputs the program stops.
    pub stopped: Id,
    /// For which inputs none of this is known.
    pub open: Id,
    pub gaps: Vec<Gap>,
}

impl<'p> Tracer<'p> {
    pub fn new(program: &'p Program, mut g: Graph, limits: Limits) -> Self {
        let (yes, no) = (g.truth(true), g.truth(false));
        Self {
            program,
            g,
            scope: Scope::new(yes, yes),
            stops: Vec::new(),
            open: no,
            gaps: Vec::new(),
            span: Span::default(),
            globals: HashMap::new(),
            first: None,
            depth: 0,
            steps: 0,
            limits,
        }
    }

    /// Runs a function of the program.
    pub fn run(&mut self, id: FuncId, args: Vec<Value>) -> Traced {
        let (yes, no) = (self.g.truth(true), self.g.truth(false));
        self.scope = Scope::new(yes, yes);
        self.stops.clear();
        self.gaps.clear();
        self.open = no;
        self.depth = 0;
        self.steps = 0;
        self.span = self.program.funcs[id].span;
        let value = self.call(id, &[], args).ok();
        let mut stopped = no;
        for stop in &self.stops {
            stopped = self.g.or(stopped, stop.when);
        }
        Traced {
            value,
            stops: std::mem::take(&mut self.stops),
            stopped,
            open: self.open,
            gaps: std::mem::take(&mut self.gaps),
        }
    }

    /// Expressions of the last run.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Counts an expression.
    fn step(&mut self) -> Result<()> {
        self.work(1)
    }

    fn work(&mut self, amount: usize) -> Result<()> {
        self.steps += amount as u64;
        if self.steps > self.limits.steps {
            Err(self.gap("a computation that takes this long"))
        } else if self.g.len() > self.limits.nodes {
            Err(self.gap("a computation of this size"))
        } else {
            Ok(())
        }
    }

    /// Something happens here that isn't followed.
    fn gap(&mut self, what: impl Into<String>) -> Left {
        let path = self.scope.path;
        if !self.g.is_false(path) {
            self.gaps.push(Gap {
                span: self.span,
                what: what.into(),
            });
            let when = self.g.and(self.scope.entered, path);
            self.open = self.g.or(self.open, when);
            self.scope.dead.push(path);
        }
        self.leave()
    }

    /// Something that isn't followed happens where `when` holds.
    fn gap_if(&mut self, when: Id, what: &str) -> Result<()> {
        let path = self.scope.path;
        let here = self.g.and(path, when);
        if self.g.is_false(here) {
            return Ok(());
        }
        self.gaps.push(Gap {
            span: self.span,
            what: what.into(),
        });
        let absolute = self.g.and(self.scope.entered, here);
        self.open = self.g.or(self.open, absolute);
        self.scope.dead.push(here);
        self.narrow_path(when, false)
    }

    /// Nothing after this is reached.
    fn leave(&mut self) -> Left {
        self.scope.path = self.g.truth(false);
        Left
    }

    /// The program stops here where `when` holds.
    fn stop_if(&mut self, when: Id, why: impl FnOnce() -> String) -> Result<()> {
        let path = self.scope.path;
        let here = self.g.and(path, when);
        if self.g.is_false(here) {
            return Ok(());
        }
        let absolute = self.g.and(self.scope.entered, here);
        self.stops.push(Stop {
            when: absolute,
            span: self.span,
            why: why(),
        });
        self.scope.dead.push(here);
        self.narrow_path(when, false)
    }

    /// Goes on only where a condition is `value`.
    fn narrow_path(&mut self, when: Id, value: bool) -> Result<()> {
        let when = if value { when } else { self.g.not(when) };
        self.scope.path = self.g.and(self.scope.path, when);
        if self.g.is_false(self.scope.path) {
            Err(Left)
        } else {
            Ok(())
        }
    }

    fn mark(&self) -> Mark {
        let s = &self.scope;
        Mark([
            s.dead.len(),
            s.returned.len(),
            s.broken.len(),
            s.skipped.len(),
        ])
    }

    /// Where the scope was left since then. Rounds of a loop that ended early count only with `skipped`.
    fn gone(&mut self, since: Mark, skipped: bool) -> Id {
        let Mark([dead, returned, broken, rounds]) = since;
        let s = &self.scope;
        let mut all = s.dead[dead..].to_vec();
        all.extend(s.returned[returned..].iter().map(|r| r.0));
        all.extend(s.broken[broken..].iter().map(|b| b.0));
        if skipped {
            all.extend(s.skipped[rounds..].iter().map(|b| b.0));
        }
        let no = self.g.truth(false);
        all.into_iter().fold(no, |all, one| self.g.or(all, one))
    }

    /// Goes on where one of several ways through some code comes to its end.
    fn join(&mut self, before: Id, since: Mark) -> Result<()> {
        let gone = self.gone(since, true);
        self.scope.path = before;
        self.narrow_path(gone, false)
    }

    /// Runs `f` as a scope of its own, and gives that scope back.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Scope) {
        let entered = self.g.and(self.scope.entered, self.scope.path);
        let yes = self.g.truth(true);
        let outer = std::mem::replace(&mut self.scope, Scope::new(entered, yes));
        let result = f(self);
        (result, std::mem::replace(&mut self.scope, outer))
    }

    /// Takes over how the program stopped in a scope that was left.
    fn leave_scope(&mut self, dead: &[Id]) {
        let path = self.scope.path;
        for when in dead {
            let when = self.g.and(path, *when);
            if !self.g.is_false(when) {
                self.scope.dead.push(when);
            }
        }
    }

    fn select(&mut self, when: Id, yes: &Value, no: &Value) -> Result {
        match Value::select(&mut self.g, when, yes, no) {
            Ok(value) => Ok(value),
            Err(_) => Err(self.gap("a choice between lists or texts of different lengths")),
        }
    }

    /// Locals after one of two ways. What only one of them has set is only used where that one was taken.
    fn select_locals(&mut self, when: Id, yes: Locals, no: Locals) -> Result<Locals> {
        let mut all = Vec::with_capacity(yes.len());
        for (yes, no) in yes.into_iter().zip(no) {
            all.push(match (yes, no) {
                (Some(yes), Some(no)) => match Value::select(&mut self.g, when, &yes, &no) {
                    Ok(value) => Some(value),
                    // Often nobody needs it any more. Whoever does finds nothing here.
                    Err(_) => None,
                },
                (one, other) => one.or(other),
            });
        }
        Ok(all)
    }

    /// A type, or what it is based on.
    pub fn ty(&self, mut id: TyId) -> &'p Ty {
        let program = self.program;
        while let Ty::Refined(refined) = program.types.get(id) {
            id = program.refined[*refined].base;
        }
        program.types.get(id)
    }

    fn known_text(&self, value: &Value) -> Option<std::rc::Rc<str>> {
        match value {
            Value::Str(text) => Some(text.clone()),
            _ => None,
        }
    }

    fn known(&self, id: Id) -> Option<Scalar> {
        self.g.constant(id)
    }

    /// A number, where the type of the code says that there is one.
    fn num(&mut self, value: &Value) -> Result<Id> {
        match value {
            Value::Num(id) => Ok(*id),
            _ => Err(self.gap("a value of another kind")),
        }
    }

    /// Fits a result into a type: the program stops where it isn't in range.
    fn fitted(&mut self, value: Id, ty: IntTy) -> Result<Id> {
        let outside = self.g.is_outside(value, ty.range());
        self.stop_if(outside, || {
            format!("the result doesn't fit into `{}`", ty.name())
        })?;
        Ok(self.g.wrap(value, super::op::Bits::of(ty)))
    }

    /// `a * b`, where it may be too large for the graph.
    fn product(&mut self, a: Id, b: Id, ty: IntTy) -> Result<Id> {
        if self.g.has_product(a, b) {
            let value = self.g.mul(a, b);
            return self.fitted(value, ty);
        }
        let bits = super::op::Bits::of(ty);
        let (a, b) = (a.min(b), a.max(b));
        let is_over = self.g.push(Op::MulOver(a, b, bits));
        self.stop_if(is_over, || {
            format!("the result doesn't fit into `{}`", ty.name())
        })?;
        Ok(self.g.push(Op::MulLow(a, b, bits)))
    }

    /// Arithmetic of `float`, and of `float32` if `is_single`.
    fn real(&mut self, op: RealOp, a: Id, b: Id, is_single: bool) -> Id {
        let value = self.g.arith(op, a, b);
        if is_single {
            self.g.single(value)
        } else {
            value
        }
    }

    /// The integer type of a type, if it is one.
    fn int_ty(&self, ty: TyId) -> Option<IntTy> {
        match self.ty(ty) {
            Ty::Int(ty) => Some(*ty),
            Ty::Dim(Dim::Bytes) => Some(IntTy::I64),
            _ => None,
        }
    }

    fn is_single(&self, ty: TyId) -> bool {
        matches!(self.ty(ty), Ty::Float32)
    }
}

impl Scope {
    fn new(entered: Id, path: Id) -> Self {
        Self {
            entered,
            path,
            dead: Vec::new(),
            returned: Vec::new(),
            broken: Vec::new(),
            skipped: Vec::new(),
        }
    }
}
