//! The optimizer in all of its levels. A program does the same in each.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::{Optimize, Program};

use super::Finding;

/// One way to optimize a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// What a build for people who write the program does.
    Dev,
    /// A release that favors neither.
    Balanced,
    /// A release that favors speed.
    Speed,
    /// A release that favors size.
    Size,
}

impl Level {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Dev, Self::Balanced, Self::Speed, Self::Size];

    /// What findings are called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Dev => "opt-dev",
            Self::Balanced => "opt",
            Self::Speed => "opt-speed",
            Self::Size => "opt-size",
        }
    }

    /// What windows with it are called.
    pub fn window(self) -> &'static str {
        match self {
            Self::Dev => "window-opt-dev",
            Self::Balanced => "window-opt",
            Self::Speed => "window-opt-speed",
            Self::Size => "window-opt-size",
        }
    }

    fn options(self) -> OptOptions {
        let favor = match self {
            Self::Dev | Self::Balanced => Optimize::Balanced,
            Self::Speed => Optimize::Speed,
            Self::Size => Optimize::Size,
        };
        let level = if self == Self::Dev {
            OptLevel::Dev
        } else {
            OptLevel::Release
        };
        OptOptions {
            level,
            ..OptOptions::release(favor)
        }
    }
}

/// A program, or what is wrong with it.
type Made = Result<Rc<Program>, Finding>;

/// A program without type parameters, and the same in the levels that somebody has asked for.
#[derive(Debug)]
pub struct Levels {
    program: Rc<Program>,
    keep_unused: bool,
    made: RefCell<Vec<(Level, bool, Made)>>,
}

impl Levels {
    /// Optimizes nothing yet. `keep_unused` says that everything is there for somebody.
    pub fn new(program: Rc<Program>, keep_unused: bool) -> Self {
        Self {
            program,
            keep_unused,
            made: RefCell::default(),
        }
    }

    /// The program as it is before.
    pub fn plain(&self) -> &Rc<Program> {
        &self.program
    }

    /// The program in a level, as somebody who uses it gets it.
    ///
    /// # Errors
    /// If it isn't well made.
    pub fn get(&self, level: Level) -> Made {
        self.made(level, self.keep_unused)
    }

    /// The program in a level, with the functions that nothing calls anymore, for those who want to
    /// call them.
    ///
    /// # Errors
    /// If it isn't well made.
    pub fn with_all(&self, level: Level) -> Made {
        // Nothing is taken out for development.
        self.made(level, self.keep_unused || level != Level::Dev)
    }

    fn made(&self, level: Level, keep_unused: bool) -> Made {
        let known = |made: &(Level, bool, Made)| (made.0, made.1) == (level, keep_unused);
        if let Some((.., made)) = self.made.borrow().iter().find(|made| known(made)) {
            return made.clone();
        }
        let options = OptOptions {
            keep_unused,
            ..level.options()
        };
        let program = opt((*self.program).clone(), &options);
        let made = match validate(&program, Stage::Mono).first() {
            Some(first) => Err(Finding::new(
                format!("{}: invalid IR", level.name()),
                first.to_string(),
            )),
            None => Ok(Rc::new(program)),
        };
        self.made
            .borrow_mut()
            .push((level, keep_unused, made.clone()));
        made
    }
}

/// Whether releases may differ from what isn't optimized: chapters 14 and 15 decide by the text of
/// a program what waits for a size, and what the inputs of an `async computed` are, and the
/// optimizer still takes away what it doesn't need.
pub fn may_differ(source: &str) -> bool {
    ["self.width", "self.height", "async computed"]
        .iter()
        .any(|part| source.contains(part))
}
