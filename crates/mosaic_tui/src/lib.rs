//! Programs in a terminal, from the same scene as everywhere else.

mod app;
mod caps;
mod color;
mod draw;
mod grid;
mod input;
mod modes;
mod run;
mod screen;
mod sys;

pub use app::{App, Appearance, Event, Notice, Options, RequestId, Shell, Target, Waker};
pub use caps::{Capabilities, Graphics};
pub use color::Depth;
pub use input::{Item, Mouse, Parser, Reply};
pub use run::run;
pub use screen::{CELL_HEIGHT, CELL_WIDTH, Screen};
