//! The interpreter.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mosaic_base::FileId;
use mosaic_interp::platform::{OperationId, Platform, Request};
use mosaic_interp::{Code, Options, Runtime, Str, Trap};
use mosaic_ir::{FuncId, Program};
use mosaic_paint::Pixmap;

use super::check::Checker;
use super::parts::panicked;
use super::{Backend, Ending, Job, Outcome, window};

/// A world with nothing but `print` and `storage`. All pictures are as somebody has approved them.
#[derive(Default)]
struct World {
    printed: Rc<RefCell<Vec<String>>>,
    pictures: Rc<RefCell<Vec<String>>>,
    storage: Vec<(String, Str)>,
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        0.5
    }
    fn start(&mut self, _: OperationId, request: Request) -> Result<(), Trap> {
        Err(Trap::new(
            Code::TestOutside,
            format!("{request:?} can't be done here"),
        ))
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.storage
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value.clone())
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.storage.retain(|(k, _)| k != key);
        self.storage
            .extend(value.map(|value| (key.to_string(), value.clone())));
    }
    fn copy_text(&mut self, _: &str) -> bool {
        false
    }
    fn name(&self) -> &str {
        "web"
    }
    fn language(&self) -> &str {
        "en-US"
    }
    fn print(&mut self, line: &str) {
        self.printed.borrow_mut().push(line.to_string());
    }
    fn matches_picture(&mut self, _: FileId, name: &str, picture: &Pixmap) -> Result<bool, Trap> {
        let mut pictures = self.pictures.borrow_mut();
        pictures.push(super::all_pixels(name, picture));
        Ok(true)
    }
}

/// Runs programs with [`mosaic_interp`].
#[derive(Debug, Default)]
pub struct Interpreter {
    checker: Checker,
}

impl Interpreter {
    /// Runs a program that is checked already and whose code is in this file: its test, or else the
    /// function that does everything, or else its component in a window, as [`Self::show_program`]
    /// does.
    pub fn run_program(program: &Rc<Program>, file: FileId, job: &Job) -> Outcome {
        Self::go(program, file, job, false)
    }

    /// Shows the component of a job in a window, and does there what its script says, with input as
    /// a shell gives it. This gives the trees too. [`Raw`](crate::ui::Action::Raw) steps are left
    /// out.
    pub fn show_program(program: &Rc<Program>, file: FileId, job: &Job) -> Outcome {
        Self::go(program, file, job, true)
    }

    fn go(program: &Rc<Program>, file: FileId, job: &Job, in_window: bool) -> Outcome {
        let printed: Rc<RefCell<Vec<String>>> = Rc::default();
        let pictures: Rc<RefCell<Vec<String>>> = Rc::default();
        let world = World {
            printed: Rc::clone(&printed),
            pictures: Rc::clone(&pictures),
            storage: Vec::new(),
        };
        let options = Options {
            step_limit: Some(50_000_000),
            ..Options::default()
        };
        let mut trees = Vec::new();
        let test = program.tests.iter().position(|t| t.span.file == file);
        let main = job.main.as_ref().and_then(|main| {
            program
                .funcs
                .iter()
                .position(|f| f.span.file == file && f.name.as_str() == main)
        });
        let run = || {
            let mut runtime = Runtime::new(Rc::clone(program), Box::new(world), options);
            let result = match (test, main) {
                (Some(test), _) if !in_window => runtime.run_test(test),
                (None, Some(main)) if !in_window => {
                    runtime.call(FuncId(main as u32), &mut []).map(drop)
                }
                _ => return window::show(runtime, program, file, job, &printed, &mut trees),
            };
            match result {
                Ok(()) => Ending::Fine,
                Err(trap) if trap.code() == Code::Interrupted => Ending::TooLong,
                Err(trap) if trap.code() == Code::Unsupported => Ending::Broken(trap.to_string()),
                Err(trap) => Ending::Stop(trap.code().name().to_string()),
            }
        };
        // Other programs that were checked together with this one shouldn't suffer from its panic.
        let end = catch_unwind(AssertUnwindSafe(run))
            .unwrap_or_else(|panic| Ending::Broken(panicked(&*panic).kind));
        let lines = std::mem::take(&mut *printed.borrow_mut());
        trees.append(&mut pictures.borrow_mut());
        Outcome { lines, trees, end }
    }
}

impl Backend for Interpreter {
    fn name(&self) -> &str {
        "interp"
    }

    fn run(&mut self, job: &Job) -> Outcome {
        match self.checker.accepts(&[&job.source]).remove(0) {
            Ok(accepted) => Self::run_program(&accepted.program, accepted.file, job),
            Err(finding) => {
                let end = Ending::Broken(format!("{}\n{}", finding.kind, finding.detail));
                Outcome {
                    lines: Vec::new(),
                    trees: Vec::new(),
                    end,
                }
            }
        }
    }
}
