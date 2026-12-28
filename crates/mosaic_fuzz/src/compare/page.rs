//! Programs with an interface as pages, in Node with the small stand-in for a browser that [`mosaic_js`] has for this.
//!
//! The test of the program does what its script says, and prints. So this compares what a program does, and not how it
//! looks.

use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use mosaic_base::FileId;
use mosaic_ir::{FuncId, Program};
use mosaic_js::{Entry, Options, generate};

use super::batch::{self, Batch, Unbuilt};
use super::check::{Accepted, Checker};
use super::js::REPORT;
use super::levels::Level;
use super::process::{self, Folder};
use super::{Backend, Job, Outcome};

/// Runs the tests of what [`mosaic_js`] makes.
#[derive(Debug)]
pub struct Page {
    folder: Folder,
    is_dev: bool,
    checker: Checker,
}

impl Page {
    /// What findings are called.
    pub fn name(is_dev: bool) -> &'static str {
        if is_dev { "page-dev" } else { "page" }
    }

    /// What people get who write the program, or who use it.
    ///
    /// # Errors
    /// If there is no room for its files.
    pub fn new(is_dev: bool) -> Result<Self, String> {
        let folder = Folder::new(&Self::name(is_dev).replace('-', "_"))?;
        for (name, text) in BROWSER {
            folder.write(name, text)?;
        }
        folder.write("report.mjs", REPORT)?;
        folder.write("run.mjs", DRIVER)?;
        folder.write("package.json", r#"{ "type": "module" }"#)?;
        Ok(Self {
            folder,
            is_dev,
            checker: Checker::default(),
        })
    }
}

macro_rules! browser {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../mosaic_js/runtime/dom/", $name)))),*]
    };
}

/// The stand-in for a browser.
const BROWSER: [(&str, &str); 5] = browser!(
    "boxes.js",
    "nodes.js",
    "select.js",
    "styles.js",
    "window.js"
);

/// Runs the tests of a program from a number on. Each gets a page and a copy of the program of its own, because a
/// program that has stopped can't run another one.
const DRIVER: &str = r#"
import { readFileSync } from 'node:fs';
import { endOf, quoted, say } from './report.mjs';
import { install, problems } from './window.js';
let printed;
console.log = text => { printed.push(`prints ${quoted(text)}\n`) };
const css = readFileSync('app.css', 'utf8');
for (let i = +process.argv[2]; i < +process.argv[3]; i++) {
  printed = [];
  install({ css });
  const { tests, runTest } = await import(`./app.js?${i}`);
  say(`=== ${i}\n`);
  let timer;
  const late = new Promise(done => { timer = setTimeout(done, 20000, 'takes too long') });
  const over = runTest(tests[i][1], tests[i][2]).then(() => problems().length ? endOf(problems()[0]) : 'ends', endOf);
  const end = await Promise.race([over, late]);
  clearTimeout(timer);
  say(printed.join('') + end + '\n');
}
// Something may still wait.
process.exit();
"#;

impl Batch for Page {
    fn takes(&self, job: &Job) -> bool {
        // What it runs are tests, which some programs of the corpus don't have.
        job.main.is_none() && job.source.lines().any(|line| line.starts_with("test "))
    }

    fn main(&self, program: &Program, file: FileId, _: &Job) -> Option<FuncId> {
        let test = program.tests.iter().find(|test| test.span.file == file)?;
        Some(test.func)
    }

    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt> {
        let options = if self.is_dev {
            Options::dev(Entry::Tests)
        } else {
            Options::release(Entry::Tests)
        };
        let mut program = Program::clone(program);
        program.tests.retain(|test| mains.contains(&test.func));
        program
            .tests
            .sort_by_key(|test| mains.iter().position(|main| *main == test.func));
        let output = generate(&program, None, &options)
            .map_err(|missing| Unbuilt::NotYet(missing.iter().map(|m| m.at.file).collect()))?;
        let page = output.text("index.html").unwrap_or_default();
        let inside = page
            .split_once("<style>")
            .and_then(|(_, rest)| rest.split_once("</style>"));
        let css = output
            .text("app.css")
            .or(inside.map(|(css, _)| css))
            .unwrap_or_default();
        self.folder.write("app.css", css)?;
        let script = output
            .text("app.js")
            .ok_or("there is no script".to_owned())?;
        self.folder.write("app.js", script)?;
        // One program whose script isn't JavaScript breaks the page of all.
        let mut node = Command::new("node");
        node.current_dir(self.folder.path())
            .args(["--check", "app.js"]);
        let ran = process::run(&mut node, Duration::from_secs(60))?;
        if ran.status.is_some_and(|status| status.success()) {
            return Ok(());
        }
        let why = ran.errors.lines().find(|line| line.contains("Error"));
        Err(format!(
            "the script can't be read: {}\n{}",
            why.unwrap_or_default(),
            ran.errors.chars().take(2000).collect::<String>()
        )
        .into())
    }

    fn start(&mut self, from: usize, count: usize) -> Result<process::Ran, String> {
        let mut node = Command::new("node");
        node.current_dir(self.folder.path())
            .arg("run.mjs")
            .args([from, count].map(|n| n.to_string()));
        process::run(&mut node, Duration::from_secs(120))
    }
}

impl Backend for Page {
    fn name(&self) -> &str {
        Self::name(self.is_dev)
    }

    fn run(&mut self, job: &Job) -> Outcome {
        batch::alone(self, |this| &mut this.checker, job)
    }

    fn wants_checked(&self) -> bool {
        true
    }

    fn run_checked(&mut self, calls: &[(&Job, &Accepted)]) -> Vec<Option<Outcome>> {
        let level = if self.is_dev {
            Level::Dev
        } else {
            Level::Balanced
        };
        batch::run(self, Some(level), calls)
    }
}
