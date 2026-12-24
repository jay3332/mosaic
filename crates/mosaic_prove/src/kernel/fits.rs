//! Whether a value fits into a refinement type, asked as whether two functions do the same.
//!
//! The function around the place is copied twice. Where the value doesn't fit, one copy returns `none` and the other the value; everywhere else
//! both do what the function does and give `none` in the end. So they differ exactly for those arguments with which it goes wrong, and
//! everything that decides about kernels decides about this.

use std::fmt;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, IndexVec, Span, Symbol, obj};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    Arm, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, Local, LocalId, Pattern, PatternVar,
    Program, Refined, Stmt, StmtKind, Ty, TyId, TypeTable, Verify,
};

use super::answer::{Outcome, Ran};
use super::decide::Question;
use crate::answer::{Reason, Why};
use crate::prove::Prover;

/// Whether a value always meets the condition of the type that it is used as.
#[derive(Clone, Debug)]
pub enum Fit {
    /// It does, for all arguments of the function. The language still asks for code that shows it.
    Always,
    /// Not for these arguments, with which the function was run.
    Not {
        /// Names and values, as they are written in source.
        inputs: Vec<(String, String)>,
        /// What doesn't fit.
        value: String,
    },
    /// Neither was found.
    Unknown(Vec<Reason>),
}

impl fmt::Display for Fit {
    /// `it is 300 when a = 200 and b = 100`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Always => f.write_str("it always fits"),
            Self::Not { inputs, value } => {
                write!(f, "it is {value}")?;
                for (i, (name, value)) in inputs.iter().enumerate() {
                    let before = if i == 0 { " when" } else { " and" };
                    write!(f, "{before} {name} = {value}")?;
                }
                Ok(())
            }
            Self::Unknown(reasons) => Outcome::Unknown(reasons.clone()).fmt(f),
        }
    }
}

impl Fit {
    /// Adds what was found to the error of the checker.
    #[must_use]
    pub fn explain(&self, mut diagnostic: Diagnostic) -> Diagnostic {
        // Products can be off in the examples of the checker.
        match self {
            Self::Always => {
                diagnostic
                    .notes
                    .retain(|note| !note.starts_with("for example"));
                diagnostic = diagnostic.note(
                    "no arguments of the function make it wrong, but that doesn't follow from comparisons and sums alone, which is what the checker looks at",
                );
            }
            // This one was run.
            Self::Not { .. } => {
                diagnostic
                    .notes
                    .retain(|note| !note.starts_with("for example"));
                diagnostic.notes.insert(0, format!("for example, {self}"));
            }
            Self::Unknown(_) => return diagnostic,
        }
        diagnostic.with_data("proof", self.to_json().to_string())
    }

    /// For tools.
    pub fn to_json(&self) -> Json {
        match self {
            Self::Always => obj! { "answer" => "proved" },
            Self::Not { inputs, value } => obj! {
                "answer" => "refuted",
                "inputs" => inputs
                    .iter()
                    .map(|(name, value)| obj! { "name" => name.as_str(), "value" => value.as_str() })
                    .collect::<Vec<_>>(),
                "value" => value.as_str(),
            },
            Self::Unknown(reasons) => obj! {
                "answer" => "unknown",
                "reasons" => reasons.iter().map(Reason::to_json).collect::<Vec<_>>(),
            },
        }
    }
}

impl Prover<'_> {
    /// Whether the value at `span` meets the condition of the refinement type that it is converted to there, whatever the arguments of the
    /// function around it are. The checker accepts only what linear arithmetic shows, and says where that isn't enough
    /// (`Checked::obligations`); this finds an example, or that there is none.
    pub fn fits(&self, span: Span) -> Fit {
        let mut found = Vec::new();
        for (id, func) in self.program.funcs.iter_enumerated() {
            let FuncBody::Expr(body) = &func.body else {
                continue;
            };
            let mut place = Place {
                program: self.program,
                span,
                found: None,
            };
            place.expr(body);
            if place.found.is_some() {
                found.push(id);
            }
        }
        let mut reasons = Vec::new();
        // A generic function is there once for each use.
        for id in &found {
            match self.fits_in(*id, span) {
                Fit::Always => {}
                Fit::Unknown(more) => reasons.extend(more),
                wrong => return wrong,
            }
        }
        if found.is_empty() {
            reasons.push(Reason {
                span,
                why: Why::Outside("code outside of functions".into()),
            });
        }
        if reasons.is_empty() {
            Fit::Always
        } else {
            Fit::Unknown(reasons)
        }
    }

    fn fits_in(&self, id: FuncId, span: Span) -> Fit {
        let func = &self.program.funcs[id];
        if func.captures > 0 {
            let why = Why::Outside("a function that uses variables from around it".into());
            return Fit::Unknown(vec![Reason { span, why }]);
        }
        let mut program = self.program.clone();
        let funcs = [false, true].map(|gives_value| {
            let copy = copy(&mut program, id, span, gives_value);
            program.funcs.push(copy)
        });
        let question = Question {
            program: &program,
            funcs,
            verify: Verify::Solver,
        };
        let outcome = match question.answer() {
            Outcome::Unknown(reasons) if reasons.is_empty() => {
                Prover::new(&program).by_arithmetic(funcs)
            }
            outcome => outcome,
        };
        match outcome {
            Outcome::Proved { .. } => Fit::Always,
            Outcome::Refuted(difference) => match difference.found {
                Ran::Gives(value) => Fit::Not {
                    inputs: difference.inputs,
                    value,
                },
                Ran::Stops { .. } => unreachable!("both copies stop in the same runs"),
            },
            Outcome::Unknown(reasons) => Fit::Unknown(reasons),
            Outcome::Tested { .. } | Outcome::TooMany { .. } => {
                unreachable!("these aren't answers of `verify solver`")
            }
        }
    }
}

/// Looks for a conversion to a refinement type.
struct Place<'p> {
    program: &'p Program,
    span: Span,
    /// The type of the value there.
    found: Option<TyId>,
}

/// The refinement type that a value at this place is converted to.
fn refined<'p>(program: &'p Program, e: &Expr, span: Span) -> Option<&'p Refined> {
    match (&e.kind, program.types.get(e.ty)) {
        (ExprKind::Convert(Conversion::Refine, value), Ty::Refined(id))
            if e.span == span && program.refined[*id].base == value.ty =>
        {
            Some(&program.refined[*id])
        }
        _ => None,
    }
}

impl Visitor for Place<'_> {
    fn expr(&mut self, e: &Expr) {
        // Of several one after another, the first one is the innermost.
        read::walk_expr(self, e);
        if self.found.is_none() {
            self.found = refined(self.program, e, self.span).map(|refined| refined.base);
        }
    }
}

/// Makes a function give `none` wherever it ends.
struct Ends<'p> {
    program: &'p Program,
    span: Span,
    ret: TyId,
    /// Return the value that doesn't fit.
    gives_value: bool,
    locals: IndexVec<LocalId, Local>,
}

/// The function as it is, but it gives `none`, or the value at `span` as soon as that doesn't fit, if this is wanted.
fn copy(program: &mut Program, id: FuncId, span: Span, gives_value: bool) -> Func {
    let mut func = program.funcs[id].clone();
    let FuncBody::Expr(body) = &mut func.body else {
        unreachable!("the place is in its body");
    };
    let mut place = Place {
        program,
        span,
        found: None,
    };
    place.expr(body);
    let base = place.found.expect("the place is in its body");
    let ret = program.types.intern(Ty::Optional(base));
    let mut ends = Ends {
        program,
        span,
        ret,
        gives_value,
        locals: func.locals,
    };
    ends.expr(body);
    let (value, end) = (body.clone(), ends.none(span));
    *body = ends.after(vec![ends.stmt_of(value)], end);
    func.locals = ends.locals;
    func.ret = ret;
    func
}

impl Ends<'_> {
    fn none(&self, span: Span) -> Expr {
        Expr::new(ExprKind::None, self.ret, span)
    }

    fn stmt_of(&self, value: Expr) -> Stmt {
        Stmt {
            span: value.span,
            kind: StmtKind::Expr(value),
        }
    }

    fn after(&self, stmts: Vec<Stmt>, value: Expr) -> Expr {
        let (ty, span) = (value.ty, value.span);
        Expr::new(ExprKind::Block(stmts, Some(Box::new(value))), ty, span)
    }

    fn local(&mut self, ty: TyId, span: Span) -> LocalId {
        self.locals.push(Local {
            name: Symbol::new(""),
            ty,
            mutable: false,
            span,
        })
    }

    /// `if !condition(value) { return none }`, or the value instead of `none`.
    fn checked(&mut self, value: Expr, condition: FuncId) -> Expr {
        let (ty, span) = (value.ty, value.span);
        let local = self.local(ty, span);
        let get = || Expr::new(ExprKind::Local(local), ty, span);
        let result = if self.gives_value {
            Expr::new(
                ExprKind::Convert(Conversion::Wrap, Box::new(get())),
                self.ret,
                span,
            )
        } else {
            self.none(span)
        };
        let holds = Expr::new(
            ExprKind::Call(condition, Vec::new(), vec![get()]),
            TypeTable::BOOL,
            span,
        );
        let nothing = Expr::new(ExprKind::Block(Vec::new(), None), TypeTable::VOID, span);
        let leave = Stmt {
            kind: StmtKind::Return(Some(result)),
            span,
        };
        let leave = Expr::new(ExprKind::Block(vec![leave], None), TypeTable::VOID, span);
        let check = ExprKind::If(Box::new(holds), Box::new(nothing), Some(Box::new(leave)));
        let bind = Stmt {
            kind: StmtKind::Let(local, value),
            span,
        };
        let check = self.stmt_of(Expr::new(check, TypeTable::VOID, span));
        self.after(vec![bind, check], get())
    }
}

impl VisitorMut for Ends<'_> {
    fn stmt(&mut self, stmt: &mut Stmt) {
        write::walk_stmt(self, stmt);
        if let StmtKind::Return(value) = &mut stmt.kind {
            let none = self.none(stmt.span);
            *value = Some(match value.take() {
                Some(value) => self.after(vec![self.stmt_of(value)], none),
                None => none,
            });
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let span = e.span;
        let condition = refined(self.program, e, self.span).map(|refined| refined.condition);
        match (&mut e.kind, condition) {
            (ExprKind::Convert(_, value), Some(condition)) => {
                let value = std::mem::replace(&mut **value, self.none(span));
                let checked = self.checked(value, condition);
                e.kind = ExprKind::Convert(Conversion::Refine, Box::new(checked));
            }
            // What `?` returns for an optional is `none` already.
            (ExprKind::Try { value, .. }, _)
                if !matches!(self.program.types.get(value.ty), Ty::Optional(_)) =>
            {
                let value = std::mem::replace(&mut **value, self.none(span));
                let local = self.local(e.ty, span);
                let arm = |pattern, body| Arm {
                    pattern,
                    guard: None,
                    body,
                };
                let inside = Expr::new(ExprKind::Local(local), e.ty, span);
                let leave = Stmt {
                    kind: StmtKind::Return(Some(self.none(span))),
                    span,
                };
                let leave = Expr::new(ExprKind::Block(vec![leave], None), e.ty, span);
                // The first case of a `Result` is the one with the value.
                let holds = Pattern::Variant(0, vec![Pattern::Bind(PatternVar::Local(local))]);
                let arms = vec![arm(holds, inside), arm(Pattern::Any, leave)];
                e.kind = ExprKind::Match(Box::new(value), arms);
            }
            _ => {}
        }
    }
}
