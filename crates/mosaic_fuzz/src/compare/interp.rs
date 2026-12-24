//! The interpreter.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_interp::platform::{OperationId, Platform, Request};
use mosaic_interp::{Code, Options, Runtime, Str, Trap};
use mosaic_ir::Program;

use super::{Backend, Ending, Job, Outcome};

/// A world with nothing but `print` and `storage`.
#[derive(Default)]
struct World {
    printed: Rc<RefCell<Vec<String>>>,
    storage: Vec<(String, Str)>,
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        0.5
    }
    fn start(&mut self, _: OperationId, request: Request) -> Result<(), Trap> {
        Err(Trap::new(Code::TestOutside, format!("{request:?} can't be done here")))
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.storage.iter().find(|(k, _)| k == key).map(|(_, value)| value.clone())
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.storage.retain(|(k, _)| k != key);
        self.storage.extend(value.map(|value| (key.to_string(), value.clone())));
    }
    fn copy_text(&mut self, _: &str) {}
    fn name(&self) -> &str {
        "web"
    }
    fn language(&self) -> &str {
        "en-US"
    }
    fn print(&mut self, line: &str) {
        self.printed.borrow_mut().push(line.to_string());
    }
}

/// Runs programs with [`mosaic_interp`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Interpreter;

impl Interpreter {
    /// Runs the last test of a program that is checked already.
    pub fn run_program(program: Rc<Program>) -> Outcome {
        let printed = Rc::default();
        let world = World { printed: Rc::clone(&printed), storage: Vec::new() };
        let options = Options { step_limit: Some(50_000_000), ..Options::default() };
        let Some(test) = program.tests.len().checked_sub(1) else {
            let end = Ending::Broken("the program has no test".to_string());
            return Outcome { lines: Vec::new(), trees: Vec::new(), end };
        };
        let result = {
            let mut runtime = Runtime::new(program, Box::new(world), options);
            runtime.run_test(test)
        };
        let end = match result {
            Ok(()) => Ending::Fine,
            Err(trap) if trap.code() == Code::Interrupted => Ending::TooLong,
            Err(trap) if trap.code() == Code::Unsupported => Ending::Broken(trap.to_string()),
            Err(trap) => Ending::Stop(trap.code().name().to_string()),
        };
        let lines = std::mem::take(&mut *printed.borrow_mut());
        Outcome { lines, trees: Vec::new(), end }
    }
}

impl Backend for Interpreter {
    fn name(&self) -> &str {
        "interp"
    }

    fn run(&mut self, job: &Job) -> Outcome {
        match super::check::accepts(&job.source) {
            Ok(checked) => Self::run_program(Rc::new(checked.program)),
            Err(finding) => {
                let end = Ending::Broken(format!("{}\n{}", finding.kind, finding.detail));
                Outcome { lines: Vec::new(), trees: Vec::new(), end }
            }
        }
    }
}
