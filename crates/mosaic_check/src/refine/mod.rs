//! Whether a value fits a refinement type.
//!
//! This is the question of chapter 4 of the specification, *What is known* and *What follows*: does the condition of
//! the type follow from the facts at this place, in linear arithmetic? The answer is the same on every machine and
//! for every version of the compiler, because it only depends on the question and never on time.
//!
//! The checker translates expressions into [`Term`]s and keeps the [`Facts`] of the path that it walks:
//!
//! ```
//! use mosaic_check::refine::{Compare, Facts, Kind, Stability, Terms, fits};
//! use mosaic_ir::types::IntTy;
//!
//! let mut terms = Terms::new();
//! let int = Kind::Int(IntTy::I32);
//!
//! // type Percent = int where self >= 0 && self <= 100
//! let subject = terms.subject(int);
//! let (zero, hundred) = (terms.int(0), terms.int(100));
//! let low = terms.compare(Compare::Ge, subject, zero);
//! let high = terms.compare(Compare::Le, subject, hundred);
//! let condition = terms.and(low, high);
//! let percent = terms.refinement(None, subject, condition);
//!
//! // func f(p: Percent, n: int) { if n >= 50 && n <= 60 { … } }
//! let p = terms.declare("p", int, Stability::Fixed, Some(percent));
//! let n = terms.declare("n", int, Stability::Fixed, None);
//! let (fifty, sixty) = (terms.int(50), terms.int(60));
//! let above = terms.compare(Compare::Ge, n, fifty);
//! let below = terms.compare(Compare::Le, n, sixty);
//! let mut facts = Facts::new();
//! facts.assume(&mut terms, above);
//! facts.assume(&mut terms, below);
//!
//! let difference = terms.minus(n, p, int);
//! let misfit = fits(&mut terms, &facts, difference, percent).unwrap_err();
//! assert_eq!(misfit.known.unwrap().to_string(), "-50 to 60");
//! let fixed = terms.max(difference, zero);
//! assert!(fits(&mut terms, &facts, fixed, percent).is_ok());
//! ```
//!
//! # What the checker does
//!
//! - One [`Terms`] per body, or one for the whole program; both work.
//! - Every parameter, `let`, `var`, state, property, … that is mentioned gets a term from [`Terms::declare`]. After
//!   `let x = e` it calls [`Facts::set`], and also after `x = e` and `x.part = e`.
//! - `if`, `match`, `while`, `&&` and `||`: a clone of the facts for each branch, with [`Facts::assume`] or
//!   [`Facts::assume_not`]; after it, [`Facts::join`] of the branches whose end can be reached.
//! - At the start of the body of a loop, [`Facts::forget`] for every variable that the body assigns.
//! - A call with effects, and `await`: [`Facts::effect`].
//! - An expression that isn't listed in the specification is [`Terms::unknown`], with a name for the operation and its
//!   operands, or [`Terms::fresh`] if it isn't pure.
//! - Where the value is a constant expression, the condition is evaluated instead of being proved.
//!
//! # How it is decided
//!
//! 1. Names that stand for expressions are replaced by them (`question`).
//! 2. Bounds are followed through the operations (`interval`), which settles most questions.
//! 3. What is left goes to `mosaic_solver` (`encode`), with a fixed number of steps. A question that needs more counts as
//!    not proved, on every machine alike. Only the facts that have something to do with the question are given to it.
//!
//! # What isn't decided
//!
//! [`Checked::obligations`](crate::Checked::obligations) lists the values for which nothing was shown. `mosaic_prove` can say more about them (its
//! `Prover::fits`), such as an example with products of two variables. That only changes what the error says, never whether there is one.

mod answer;
mod constant;
mod encode;
mod example;
mod facts;
mod interval;
mod look;
mod obligation;
mod part;
mod question;
mod term;
#[cfg(test)]
mod tests;

pub use answer::{Misfit, Range, Verdict, fits, follows};
pub use constant::Number;
pub use facts::{Around, Ended, Facts, NewCount};
pub use obligation::Obligation;
pub use part::Part;
pub(crate) use term::{COUNTED, HIDDEN, ITEMS, RANGE, RANGE_WITH_END};
pub use term::{Compare, Kind, Refinement, Stability, Term, Terms};
