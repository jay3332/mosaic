//! Evaluating constants and themes of a checked program, to find what would stop it, what tokens look like, and which files it opens.

use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_base::{Idx, IndexVec, Span, Symbol};

use super::constants::{global_order, globals_of, is_small};
use super::eval::{Eval, Stop};
use super::value::{Value, to_expr};
use crate::{
    CellKind, Code, CompId, Const, Expr, ExprKind, FuncId, GlobalId, Program, StmtKind, TokenId,
    visit::each_expr,
};

/// How many calls and rounds of loops the specification asks an implementation to do for one constant (appendix D).
pub const MOST_WORK: u64 = 2_000_000;

/// Why a program would stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// `panic` was called with this message.
    Panic(String),
    /// Something is divided by zero.
    DividesByZero,
    /// A result doesn't fit in its type.
    Overflow,
    /// An index isn't in its list.
    Outside,
    /// More calls are inside each other than a running program may have.
    TooDeep,
}

/// What came out of an evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It has a value.
    Done,
    /// The program would stop. The first place is where, and each other one is around it or calls the one before.
    Stops(Vec<Span>, Why),
    /// Something in it can't be evaluated here.
    Unknown,
    /// It needs more calls and rounds of loops than the limit.
    TooMuch,
    /// The same, because a call depends on type arguments. After [`crate::mono`] it may be known.
    Generic,
}

/// A call of a function that opens a file of the package, such as `asset("photos/$name")`, with the path that came out.
pub struct Opening<'a> {
    /// The function.
    pub func: FuncId,
    /// The path.
    pub path: &'a str,
    /// The call.
    pub span: Span,
    /// The calls that led there, the outermost first. The last ones can be around the call.
    pub calls: &'a [Span],
}

/// Opens files for an [`Evaluator`], which reads none itself.
pub trait Files: Sync {
    /// Whether this function takes the path of a file.
    fn opens(&self, func: FuncId) -> bool;
    /// Whether the path of this call is still to be found out. Otherwise its argument is a constant that names something the program comes with.
    fn is_computed(&self, call: Span) -> bool;
    /// What such a call gives, as an expression made of constants and of calls whose path is known. `None` if there is nothing. Whoever opens
    /// files remembers why.
    fn open(&self, opening: &Opening<'_>) -> Option<Expr>;
}

/// Evaluates constants and conditions, with a limit for the work of each.
pub struct Evaluator<'a> {
    pub(super) program: &'a Program,
    /// Values of constants that were evaluated and have one.
    pub(super) globals: Vec<Option<Value>>,
    /// What came out for the constants that were evaluated.
    seen: Vec<Option<Outcome>>,
    pub(super) most: u64,
    language: Option<&'a str>,
    files: Option<&'a dyn Files>,
}

impl<'a> Evaluator<'a> {
    /// Evaluates nothing yet. `most` is the limit for the calls and rounds of loops of each constant and condition, for which [`MOST_WORK`]
    /// is right wherever the answer counts.
    pub fn new(program: &'a Program, most: u64) -> Self {
        Self {
            program,
            globals: vec![None; program.globals.len()],
            seen: vec![None; program.globals.len()],
            most,
            language: None,
            files: None,
        }
    }

    /// Opens files where the path is computed. Without this, nothing that needs one has a value.
    pub fn with_files(mut self, files: &'a dyn Files) -> Self {
        self.files = Some(files);
        self
    }

    /// Evaluates what somebody sees who reads the language with this tag. Otherwise nothing that depends on the language has a value.
    pub fn in_language(mut self, tag: &'a str) -> Self {
        self.language = Some(tag);
        self
    }

    /// The value of some code, and what came out of evaluating it.
    fn value(&self, code: &Code) -> (Outcome, Option<Value>) {
        self.run(&|_| {}, &|eval| {
            eval.run(&code.expr, &mut vec![None; code.locals.len()])
        })
    }

    fn run(
        &self,
        prepare: &(dyn Fn(&mut Eval<'_>) + Sync),
        run: &(dyn Fn(&mut Eval<'_>) -> super::eval::Result + Sync),
    ) -> (Outcome, Option<Value>) {
        let (eval, result) = Eval::constant(
            self.program,
            &self.globals,
            self.most,
            |eval| {
                self.prepare(eval);
                prepare(eval);
            },
            run,
        );
        outcome(eval, result)
    }

    /// Says what is known besides the program and its constants.
    pub(super) fn prepare(&self, eval: &mut Eval<'a>) {
        eval.language = self.language;
        eval.files = self.files;
    }

    /// Evaluates constants and those that they need, and gives what comes out for each, in an order in which every constant
    /// comes after those that it needs. One that needs another without a value has none either.
    pub fn globals(
        &mut self,
        roots: impl IntoIterator<Item = GlobalId>,
    ) -> Vec<(GlobalId, Outcome)> {
        let order = global_order(self.program, roots);
        let outcomes = order.into_iter().map(|id| {
            if let Some(seen) = &self.seen[id.index()] {
                return (id, seen.clone());
            }
            let (outcome, value) = self.value(&self.program.globals[id].value);
            self.globals[id.index()] = value;
            self.seen[id.index()] = Some(outcome.clone());
            (id, outcome)
        });
        outcomes.collect()
    }

    /// Evaluates the constants that some code needs, and gives the first one that has no value, with what came out for it.
    pub(super) fn needed(&mut self, e: &Expr) -> Option<(GlobalId, Outcome)> {
        let needed = globals_of(self.program, [e]);
        let outcomes = self.globals(needed);
        outcomes.into_iter().find(|(_, out)| *out != Outcome::Done)
    }

    /// The values of all constants that were evaluated, where one without a value is skipped if `can_skip`.
    pub(super) fn with_skipped(&self, can_skip: impl Fn(GlobalId) -> bool) -> Vec<Option<Value>> {
        let all = self.program.globals.indices().zip(&self.globals);
        let values = all.map(|(id, value)| {
            let skipped = || can_skip(id).then_some(Value::Skipped);
            value.clone().or_else(skipped)
        });
        values.collect()
    }

    /// Evaluates the constants that expressions need, each only once.
    fn needed_by<'e>(&mut self, exprs: impl IntoIterator<Item = &'e Expr>) {
        let needed = globals_of(self.program, exprs);
        self.globals(needed);
    }

    /// Evaluates a part of other code that uses nothing from around it, as if it were a constant, and says whether its value is small enough to
    /// be written into a program.
    pub fn ahead(&mut self, code: &Code) -> (Outcome, bool) {
        self.needed_by([&code.expr]);
        let (outcome, value) = self.value(code);
        (
            outcome,
            value.is_some_and(|value| is_small(&value, &code.expr)),
        )
    }

    /// Evaluates code without parameters that isn't a constant itself, such as a setting of the app, and gives an
    /// expression that says its value outright.
    pub fn code(&mut self, code: &Code) -> (Outcome, Option<Expr>) {
        self.needed_by([&code.expr]);
        let (outcome, value) = self.value(code);
        let (ty, span) = (code.expr.ty, code.expr.span);
        let value = value.and_then(|value| to_expr(self.program, &value, ty, span));
        (outcome, value)
    }

    /// Whether two pieces of code without parameters have values that nobody can tell apart, if both have one.
    pub fn same(&mut self, a: &Code, b: &Code) -> Option<bool> {
        self.needed_by([&a.expr, &b.expr]);
        let (a, b) = (self.value(a).1?, self.value(b).1?);
        Some(a.same(&b))
    }

    /// Evaluates every token of a theme. `value` gives what each is made from; `None` leaves a token without a value. A
    /// token that needs itself is [`Outcome::Unknown`].
    pub fn tokens<'e>(&mut self, value: impl Fn(TokenId) -> Option<&'e Expr>) -> TokenValues {
        let written: Vec<Option<&Expr>> = self.program.tokens.indices().map(value).collect();
        self.needed_by(written.iter().copied().flatten());
        let theme = InTheme {
            evaluator: self,
            written: &written,
            seen: Mutex::new(vec![None; written.len()]),
        };
        for id in self.program.tokens.indices() {
            theme.value(id);
        }
        let found = theme.seen.into_inner().unwrap_or_default().into_iter();
        TokenValues(found.map(|seen| seen.unwrap_or(NOT_KNOWN)).collect())
    }

    /// Evaluates an expression without locals and cells where a theme is in force. Constants that it uses count as
    /// unknown, unless [`Self::globals`] or [`Self::tokens`] has evaluated them.
    pub fn in_theme(&self, theme: &TokenValues, e: &Expr) -> (Outcome, Option<Expr>) {
        let tokens = |id| theme.0.get(id).and_then(|(_, value)| value.clone());
        let (eval, result) = Eval::constant(
            self.program,
            &self.globals,
            self.most,
            |eval| {
                eval.tokens = Some(&tokens);
                eval.language = self.language;
            },
            |eval| eval.run(e, &mut Vec::new()),
        );
        let (outcome, value) = outcome(eval, result);
        let value = value.and_then(|value| to_expr(self.program, &value, e.ty, e.span));
        (outcome, value)
    }

    /// The value of a token as an expression that says it outright, if it has one.
    pub fn written(&self, theme: &TokenValues, id: TokenId, span: Span) -> Option<Expr> {
        let value = theme.0.get(id)?.1.as_ref()?;
        to_expr(self.program, value, self.program.tokens[id].ty, span)
    }

    /// Evaluates code that is made of constants, and gives its value if that is a whole number.
    pub fn whole(&mut self, code: &Code) -> (Outcome, Option<i128>) {
        match self.value(code) {
            (Outcome::Done, Some(Value::Int(value))) => (Outcome::Done, Some(value)),
            (Outcome::Done, _) => (Outcome::Unknown, None),
            (outcome, _) => (outcome, None),
        }
    }

    /// Whether the condition of a refinement type is true for a constant value, if that can be found out.
    pub fn holds(&mut self, condition: FuncId, value: &Expr) -> (Outcome, bool) {
        let mut most = 0;
        each_expr(value, &mut |e| {
            if let ExprKind::Block(stmts, _) = &e.kind {
                for stmt in stmts {
                    if let StmtKind::Let(id, _) = &stmt.kind {
                        most = most.max(id.index() + 1);
                    }
                }
            }
        });
        let (outcome, value) = self.run(&|_| {}, &|eval| {
            let value = eval.run(value, &mut vec![None; most])?;
            eval.call(condition, vec![value])
        });
        (outcome, matches!(value, Some(Value::Bool(true))))
    }

    /// Whether a condition in a component surely holds in a new instance that is given no properties. `locals` is how many
    /// there are around the condition.
    pub fn holds_at_first(&mut self, comp: CompId, condition: &Expr, locals: usize) -> bool {
        let comp = &self.program.comps[comp];
        let mut cells: Vec<Option<Value>> = vec![None; comp.cells.len()];
        let run = |e: &Expr, locals: usize, cells: &[Option<Value>]| {
            let (_, result) = Eval::constant(
                self.program,
                &self.globals,
                self.most,
                |eval| eval.cells = cells,
                |eval| eval.run(e, &mut vec![None; locals]),
            );
            result.ok()
        };
        // The value of a cell can need one that comes later.
        loop {
            let mut is_done = true;
            for (id, cell) in comp.cells.iter_enumerated() {
                let first: Option<&Code> = match &cell.kind {
                    CellKind::State(code) | CellKind::Computed(code) => Some(code),
                    CellKind::Prop => comp
                        .props
                        .iter()
                        .find(|p| p.cell == id)
                        .and_then(|p| p.default.as_ref()),
                    _ => None,
                };
                if let Some(first) = first.filter(|_| cells[id.index()].is_none()) {
                    cells[id.index()] = run(&first.expr, first.locals.len(), &cells);
                    is_done &= cells[id.index()].is_none();
                }
            }
            if is_done {
                break;
            }
        }
        matches!(run(condition, locals, &cells), Some(Value::Bool(true)))
    }
}

/// What each token is in a theme.
#[derive(Clone)]
pub struct TokenValues(IndexVec<TokenId, Seen>);

type Seen = (Outcome, Option<Value>);

const NOT_KNOWN: Seen = (Outcome::Unknown, None);

impl TokenValues {
    /// What came out of evaluating a token.
    pub fn outcome(&self, id: TokenId) -> &Outcome {
        self.0.get(id).map_or(&NOT_KNOWN.0, |seen| &seen.0)
    }

    /// The value of a token that is a color, as `0xRRGGBBAA`.
    pub fn color(&self, id: TokenId) -> Option<u32> {
        match self.0.get(id)?.1 {
            Some(Value::Color(color)) => Some(color),
            _ => None,
        }
    }

    /// The value of a token, if a literal says it.
    pub fn constant(&self, id: TokenId) -> Option<Const> {
        Some(match self.0.get(id)?.1.as_ref()? {
            Value::Bool(is) => Const::Bool(*is),
            Value::Int(number) => Const::Int(*number),
            Value::Float(number) => Const::Float(*number),
            Value::Char(letter) => Const::Char(*letter),
            Value::Str(text) => Const::Str(Symbol::new(text)),
            Value::Color(color) => Const::Color(*color),
            _ => return None,
        })
    }

    /// The value of a token that is a `bool`.
    pub fn bool(&self, id: TokenId) -> Option<bool> {
        match self.0.get(id)?.1 {
            Some(Value::Bool(is)) => Some(is),
            _ => None,
        }
    }
}

/// Finds the values of tokens in one theme, each when it is first needed.
struct InTheme<'t, 'a> {
    evaluator: &'t Evaluator<'a>,
    written: &'t [Option<&'t Expr>],
    seen: Mutex<Vec<Option<Seen>>>,
}

impl InTheme<'_, '_> {
    fn value(&self, id: TokenId) -> Option<Value> {
        if let Some(seen) = &self.seen()[id.index()] {
            return seen.1.clone();
        }
        // Until it has a value, it has none for those that it is made from.
        self.seen()[id.index()] = Some(NOT_KNOWN);
        let e = self.written[id.index()]?;
        let of = self.evaluator;
        let tokens = |id| self.value(id);
        let (eval, result) = Eval::constant(
            of.program,
            &of.globals,
            of.most,
            |eval| {
                eval.tokens = Some(&tokens);
                eval.language = of.language;
            },
            |eval| eval.run(e, &mut Vec::new()),
        );
        let seen = outcome(eval, result);
        let value = seen.1.clone();
        self.seen()[id.index()] = Some(seen);
        value
    }

    /// Never held while something is evaluated.
    fn seen(&self) -> MutexGuard<'_, Vec<Option<Seen>>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn outcome(eval: Eval<'_>, result: super::eval::Result) -> (Outcome, Option<Value>) {
    match result {
        Ok(value) => (Outcome::Done, Some(value)),
        Err(Stop::Trap) => {
            let why = eval.why.unwrap_or(Why::Outside);
            (Outcome::Stops(eval.trap, why), None)
        }
        Err(_) if eval.too_much => (Outcome::TooMuch, None),
        Err(_) if eval.generic => (Outcome::Generic, None),
        Err(_) => (Outcome::Unknown, None),
    }
}
