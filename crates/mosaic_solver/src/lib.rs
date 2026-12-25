//! Decision procedure for linear arithmetic, with models and checkable proofs.
//!
//! A [`Solver`] knows variables and facts, which are [`Formula`]s about [`Term`]s: sums of real and integer variables
//! with exact [`Rational`] coefficients, compared with each other and combined with *and*, *or*, *not* and so on. It
//! decides whether the facts can all hold, and so whether something follows from them:
//!
//! ```
//! use mosaic_solver::{Best, Outcome, Solver, Sort, Term, verify};
//!
//! let mut solver = Solver::new();
//! let width = solver.declare(Sort::Real, "width", Some(320.into()), None);
//! let label = solver.declare(Sort::Real, "label", Some(0.into()), None);
//! // A sidebar takes a quarter of the width, but at least 200.
//! let sidebar = solver.max([width / 4, Term::from(200)]);
//! let content = width - &sidebar;
//!
//! // The content always has some room, and there is a proof.
//! let goal = content.ge(120);
//! let Outcome::Unsat(proof) = solver.prove(&goal) else { panic!("it follows") };
//! assert!(verify(solver.vars(), &[!&goal], &proof));
//!
//! // It isn't always enough for the label, and this is the smallest example.
//! solver.assert_named("labels are short", label.le(160));
//! let Outcome::Sat(example) = solver.prove_or_minimize(&label.le(&content), &[width.into(), label.into()]) else {
//!     panic!("there is an example")
//! };
//! assert_eq!(example.best, [Best::Reached(320.into()), Best::Approached(120.into())]);
//! ```
//!
//! # How it works
//!
//! Formulas become clauses over propositions (`engine::encode`). A search with learning decides propositions one by
//! one (`engine`), while the simplex method keeps values that agree with all linear inequalities decided so far, or
//! finds inequalities that add up to a contradiction (`simplex`). Strict inequalities are plain ones with an
//! infinitesimal (`delta`). Integers that end up with fractions lead to cuts and branches, which are ordinary
//! inequalities as well (`engine::integer`). Numbers are exact and grow as needed (`rational`).
//!
//! # Why to trust it
//!
//! No answer rests on the search being right. A [`Model`] is only returned after evaluating all facts with it, and a
//! [`Proof`] only after [`verify`] has checked it, which shares nothing with the search but the types of numbers and
//! formulas. If a check failed, the answer would be [`Reason::CheckFailed`]. The tests compare answers with trying all
//! values, and `tests/fuzz_z3.py` compares them with Z3.
#![forbid(unsafe_code)]

mod bigint;
mod delta;
mod engine;
mod formula;
mod index;
mod literal;
mod model;
mod near;
mod proof;
mod rational;
mod simplex;
mod solver;
mod term;
#[cfg(test)]
mod testing;
mod vars;
mod verify;

pub use formula::{Formula, Linear, Relation};
pub use model::Model;
pub use proof::{Atom, Fact, Literal, Proof, Rule};
pub use rational::{ParseRationalError, Rational};
pub use solver::{Best, Minimum, Outcome, Reason, Solver};
pub use term::{BoolVar, Term, Var};
pub use vars::{Definition, Sort, VarInfo, Vars};
pub use verify::verify;
