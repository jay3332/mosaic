//! Evaluating constants of a checked program, to find what would stop it.

use mosaic_base::{Idx, Span};

use super::constants::global_order;
use super::eval::{Eval, Stop};
use super::value::Value;
use crate::{CellKind, Code, CompId, Expr, FuncId, GlobalId, Program};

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
}

/// What came out of an evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It has a value.
    Done,
    /// The program would stop. The first place is where, and each other one is around it or calls the one before.
    Stops(Vec<Span>, Why),
    /// It is too much work, or something in it can't be evaluated here.
    Unknown,
    /// The same, because a call depends on type arguments. After [`crate::mono`] it may be known.
    Generic,
}

/// Evaluates constants and conditions, with a limit for the work of each.
pub struct Evaluator<'a> {
    program: &'a Program,
    globals: Vec<Option<Value>>,
    steps: u64,
}

impl<'a> Evaluator<'a> {
    /// Evaluates nothing yet. `steps` limits the work for each constant and condition.
    pub fn new(program: &'a Program, steps: u64) -> Self {
        Self {
            program,
            globals: vec![None; program.globals.len()],
            steps,
        }
    }

    /// Evaluates constants and those that they need, and gives what comes out for each, in an order in which every constant
    /// comes after those that it needs. One that needs another without a value has none either.
    pub fn globals(
        &mut self,
        roots: impl IntoIterator<Item = GlobalId>,
    ) -> Vec<(GlobalId, Outcome)> {
        let order = global_order(self.program, roots);
        let outcomes = order.into_iter().map(|id| {
            let code = &self.program.globals[id].value;
            let mut eval = Eval::new(self.program, &self.globals, self.steps);
            let result = eval.run(&code.expr, &mut vec![None; code.locals.len()]);
            let (outcome, value) = outcome(eval, result);
            self.globals[id.index()] = value;
            (id, outcome)
        });
        outcomes.collect()
    }

    /// Whether the condition of a refinement type is true for a constant value, if that can be found out.
    pub fn holds(&mut self, condition: FuncId, value: &Expr) -> (Outcome, bool) {
        let mut eval = Eval::new(self.program, &self.globals, self.steps);
        let result = eval
            .run(value, &mut Vec::new())
            .and_then(|value| eval.call(condition, vec![value]));
        let (outcome, value) = outcome(eval, result);
        (outcome, matches!(value, Some(Value::Bool(true))))
    }

    /// Whether a condition in a component surely holds in a new instance that is given no properties. `locals` is how many
    /// there are around the condition.
    pub fn holds_at_first(&mut self, comp: CompId, condition: &Expr, locals: usize) -> bool {
        let comp = &self.program.comps[comp];
        let mut cells: Vec<Option<Value>> = vec![None; comp.cells.len()];
        let run = |e: &Expr, locals: usize, cells: &[Option<Value>]| {
            let mut eval = Eval::new(self.program, &self.globals, self.steps);
            eval.cells = cells;
            eval.run(e, &mut vec![None; locals]).ok()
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

fn outcome(eval: Eval<'_>, result: super::eval::Result) -> (Outcome, Option<Value>) {
    match result {
        Ok(value) => (Outcome::Done, Some(value)),
        Err(Stop::Trap) => {
            let why = eval.why.unwrap_or(Why::Outside);
            (Outcome::Stops(eval.trap, why), None)
        }
        Err(_) if eval.generic => (Outcome::Generic, None),
        Err(_) => (Outcome::Unknown, None),
    }
}
