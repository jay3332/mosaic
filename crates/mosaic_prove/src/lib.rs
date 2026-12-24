//! Proves what a Mosaic program says about itself, or finds a run in which it is wrong.
//!
//! [`prove::Prover`] answers questions about a program that has been through [`mosaic_ir::mono`]:
//!
//! | Method | Decides |
//! |---|---|
//! | [`component`](prove::Prover::component), [`spec`](prove::Prover::spec) | The statements of `spec` blocks |
//! | [`statement`](prove::Prover::statement) | A statement that a tool makes up, such as `fits(self)` for `mosaic check --strict` |
//! | [`question`](prove::Prover::question) | Whether something holds at a place in a function: conditions of refined types |
//! | [`always`](prove::Prover::always), [`same`](prove::Prover::same) | Whether a function always gives `true`, and whether two functions give the same: kernels |
//! | [`key`](prove::Prover::key) | Under which key an answer can be stored |
//!
//! Each gives an [`answer::Verdict`]: *proved*, *refuted* with an example that was run, or *unknown* with reasons. Answers are data. Whoever
//! shows them finds the words, or uses the plain ones of their `Display`.
//!
//! The README follows one component from its source to its answers. `docs/design/proving.md` says what each construct of the language
//! becomes, and what is assumed.
//!
//! # From a program to an answer
//!
//! 1. [`exec::Machine`] runs code on values that aren't known ([`value::Value`]: terms and formulas in the shape of a value).
//! 2. [`scene`] makes one tree of the view, with a condition on every node.
//! 3. [`boxes::Geometry`] gives a term for every size and position, with the facts that `mosaic_layout` guarantees.
//! 4. [`spec`] turns a statement into a formula, and [`mosaic_solver`] decides whether it always holds.
//! 5. If it doesn't, [`prove`] looks for a simple case, makes a [`replay::Example`] of it, and [`replay::Replay`] runs that. If the statement holds
//!    in the run after all, the answer isn't *refuted*.
//!
//! The model may allow more than the program does, never less: that is what makes *proved* right. The tests `exec`, `layout` and `agree` run
//! random programs and ask whether the model allows what they do. Whatever is added to the model belongs there too.
//!
//! # Building on it
//!
//! **States and transitions.** Implement [`exec::Effects`] to see what a handler does besides computing: writes, events, services, `await`.
//! [`prove::Prover::case`] gives a component in any state; calling a handler on its [`exec::Machine`] leaves the cells that it changed in
//! [`written`](exec::Machine::written), the way there in [`path`](exec::Machine::path), and what stopped it in [`issues`](exec::Machine::issues).
//! What the graph then knows goes back through [`spec::MoreFacts`] in [`prove::Options::more`]: which states are possible, how to get to one (a
//! statement that is only wrong in a later state is *refuted* only if this says how), and facts such as `self.states`.
//!
//! **Conditions and kernels.** [`prove::Question`] for obligations inside of functions, [`prove::Prover::same`] for `verify solver`. Integers are
//! whole numbers with the limits of their type here, not bits: shifts and masks by constants are exact, `^` of two unknown values isn't known.
//!
//! **Fixes and wording.** [`answer::Refutation`] has everything that an example consists of: inputs, all boxes with their places in the source,
//! and the parts of the statement with their values, outermost first. A fix is checked by changing the program and asking
//! [`statement`](prove::Prover::statement) again.

#![forbid(unsafe_code)]

pub mod answer;
pub mod boxes;
pub mod exec;
pub mod kernel;
pub mod key;
pub mod math;
pub mod prove;
pub mod replay;
pub mod scene;
pub mod scope;
pub mod spec;
pub mod text;
pub mod value;
