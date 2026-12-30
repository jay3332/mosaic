//! For tools that run programs: `mosaic render`, `tree`, `try`, `why`, `explore`, `test` and `run`.
//!
//! - A [`Session`] is a program that runs without a display: it takes [`Action`]s or raw input, lets time pass, and shows its picture and
//!   trees. It can say what happened and why, be [recorded and replayed](Recording), and go on with another version of the program.
//! - [`run_tests`] runs the tests of a program on several threads.
//! - [`explore`] walks through the states that a component can reach, and [`variants`] makes the pictures of an `explore` block.

mod action;
mod codec;
mod credentials;
mod explore;
mod lookout;
mod measure;
mod outside;
mod recording;
mod sample;
mod session;
mod test_run;
mod tree;
mod variants;

pub use action::{Action, Handed, Held, Keys, Target};
pub use credentials::{hide_secrets, is_credential, without_secrets};
pub use explore::{Edge, Explored, Limits, Reached, explore, moves, state_key};
pub use lookout::{Awaited, Beside, Goes, Going, Lookout, Waited};
pub use measure::Measures;
pub use recording::{Recording, Step};
pub use sample::sample;
pub use session::{Given, Session, Setup, Wrong};
pub use test_run::{Failure, Outcome, Report, TestOptions, TestResult, run_tests};
pub use tree::{Line, difference, show_items};
pub use variants::{Changes, Dimension, Exploration, Shown, Variant, Variants, variants};

pub use crate::runtime::{
    CellRole, CellState, Change, HIDDEN, InstanceState, IsOwn, Lost, Ran, Restored, Secrets, Seen,
    Sent, Snapshot, Spent, Took, Turn, Updated, Writer,
};
