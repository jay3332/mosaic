//! Proves what a Mosaic program says about itself, or finds a run in which it is wrong.
//!
//! [`prove::Prover`] answers questions about a program that has been through [`mosaic_ir::mono`]:
//!
//! | Method | Decides |
//! |---|---|
//! | [`component`](prove::Prover::component), [`spec`](prove::Prover::spec) | The statements of `spec` blocks |
//! | [`statement`](prove::Prover::statement) | A statement that a tool makes up, such as `fits(self)` for `mosaic check --strict` |
//! | [`question`](prove::Prover::question) | Whether something holds at a place in a function: conditions of refined types |
//! | [`states`](prove::Prover::states) | What a component can do over time: a graph, as data and as text for Graphviz and Mermaid |
//! | [`always`](prove::Prover::always), [`same`](prove::Prover::same) | Whether a function always gives `true`, and whether two functions give the same |
//! | [`kernel`](prove::Prover::kernel), [`matches`](prove::Prover::matches) | Whether the versions of a kernel match its `reference`: see [`kernel`] |
//! | [`fits`](prove::Prover::fits) | Whether a value always meets the condition of a refinement type, where the checker couldn't show it |
//! | [`Checker::program`](check::Checker::program) | All of `mosaic check`, as diagnostics with fixes |
//! | [`weaken::weakened`] | Whether specs say less than in an older version |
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
//! 6. If the case is a state in which the component doesn't start, or the statement is about `self.states` or `self.transitions`, [`states`]
//!    finds out what can happen. An example is then a run in the interpreter, with everything that a person and the services do.
//!
//! The model may allow more than the program does, never less: that is what makes *proved* right. The tests `exec`, `layout`, `agree` and
//! `states::tests` run random programs and ask whether the model allows what they do. Whatever is added to the model belongs there too.
//!
//! # Building on it
//!
//! **States and transitions.** [`states::Graph`] has the states that a person would tell apart, the steps between them with their causes and
//! places in the source, and whether a step is certain. The graph inside of the crate is finer than that. It comes from [`exec::Effects`],
//! which sees what code does besides computing: writes, events, services, `await`. An implementation of its own can look for other things: run a
//! handler on the [`exec::Machine`] of a [`case`](prove::Prover::case), and the cells that it changed are in
//! [`written`](exec::Machine::written), the way there in [`path`](exec::Machine::path), and what stopped it in
//! [`issues`](exec::Machine::issues). Facts of another kind go into statements through [`spec::MoreFacts`] in [`prove::Options::more`].
//!
//! **Conditions.** [`prove::Question`] for something that should hold inside of a function. Integers are whole numbers with the limits of their
//! type here, not bits: shifts and masks by constants are exact, `^` of two unknown values isn't known.
//!
//! **Kernels.** [`kernel`] works on bits and tries inputs, and shares nothing with the rest but the answers of [`same`](prove::Prover::same) about
//! texts and lists. [`kernel::KernelAnswer::diagnostic`] is the error that belongs to an answer, and
//! [`kernel_key`](prove::Prover::kernel_key) says how long an answer counts.
//!
//! **Wording and fixes.** [`check::Checker`] turns answers into diagnostics, finds changes that help and proves them, and asks what nobody
//! wrote a `spec` for: `mosaic check --strict` and the warnings about lines that overflow. A tool with its own way of showing things has
//! everything in [`answer::Refutation`]: inputs, all boxes with their places in the source, and which parts of the statement were false.
//!
//! **Weaker specs.** [`weaken::weakened`] compares two versions of a program, [`weaken::Approvals`] is what `mosaic approve` writes.

#![forbid(unsafe_code)]

pub mod answer;
pub mod boxes;
pub mod check;
pub mod exec;
mod fix;
pub mod kernel;
pub mod key;
pub mod math;
pub mod prove;
pub mod replay;
pub mod scene;
pub mod scope;
pub mod spec;
pub mod states;
pub mod text;
pub mod value;
pub mod weaken;
