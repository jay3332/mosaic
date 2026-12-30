//! Programs with an interface as pages: in Node with the small stand-in for a browser that [`mosaic_js`] has for this, or in Chromium.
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
    /// In a real browser instead of the stand-in.
    is_real: bool,
    checker: Checker,
}

impl Page {
    /// What findings of a release in Chromium are called.
    pub const CHROMIUM: &'static str = "page-chromium";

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
            is_real: false,
            checker: Checker::default(),
        })
    }

    /// A release in Chromium. Node has to find Playwright, with `NODE_PATH` for example.
    ///
    /// # Errors
    /// If there is no room for its files.
    pub fn in_chromium() -> Result<Self, String> {
        let folder = Folder::new("page_chromium")?;
        folder.write("report.mjs", REPORT)?;
        folder.write("run.mjs", CHROMIUM_DRIVER)?;
        folder.write("package.json", r#"{ "type": "module" }"#)?;
        Ok(Self {
            folder,
            is_dev: false,
            is_real: true,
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

/// The same in Chromium. A page that doesn't answer any more can't be closed either, so everything ends then, and the
/// next programs get another browser.
const CHROMIUM_DRIVER: &str = r#"
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { endOf, quoted, say } from './report.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const files = { '/app.css': 'text/css', '/app.js': 'text/javascript' };
const css = readFileSync('app.css', 'utf8');
const server = createServer(({ url }, answer) => {
  const path = url.split('?')[0], kind = files[path];
  answer.writeHead(200, { 'content-type': kind || 'text/html' });
  answer.end(kind ? readFileSync(`.${path}`) : path === '/around' ? '<!doctype html><iframe src="/" style="position:fixed;top:0;left:0;border:0;width:1280px;height:800px"></iframe>'
    : `<!doctype html><html lang="en"><meta charset="utf-8"><style>${css}</style><body></body>`);
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const address = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch();
for (let i = +process.argv[2]; i < +process.argv[3]; i++) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } }), problems = [];
  page.on('pageerror', error => problems.push(error));
  // In a frame, as `mosaic test` has it: its size is that of the window, which a test can change.
  await page.goto(`${address}/around`);
  const frame = page.frames()[1];
  say(`=== ${i}\n`);
  let timer;
  const late = new Promise(done => { timer = setTimeout(done, 20000, 'late') });
  const over = frame.evaluate(async i => {
    const told = [];
    console.log = text => { told.push(text) };
    const { tests, runTest } = await import('/app.js');
    const error = await runTest(tests[i][1], tests[i][2]).then(() => null, error => ({ message: String(error?.message ?? error), stack: error?.stack }));
    return { told, error };
  }, i).catch(error => ({ told: [], error }));
  const end = await Promise.race([over, late]);
  clearTimeout(timer);
  if (end === 'late') {
    say('takes too long\n');
    await Promise.race([browser.close(), new Promise(done => setTimeout(done, 1000))]);
    process.exit();
  }
  const { told, error } = end, wrong = error || problems[0];
  say(told.map(text => `prints ${quoted(text)}\n`).join('') + (wrong ? endOf(wrong) : 'ends') + '\n');
  await page.close();
}
await browser.close();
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
        let limit = if self.is_real { 900 } else { 120 };
        process::run(&mut node, Duration::from_secs(limit))
    }
}

impl Backend for Page {
    fn name(&self) -> &str {
        if self.is_real {
            return Self::CHROMIUM;
        }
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
