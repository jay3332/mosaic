//! Programs without an interface as JavaScript, in Node.

use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{FuncId, Program};
use mosaic_js::code::{Facts, Gen, NEEDS_PAGE};
use mosaic_js::js::tree::{Expr as E, Func as F, Item, Stmt as S};
use mosaic_js::{File, Options, Workers, files_of_script};

use super::apart::in_works;
use super::batch::{self, Batch, Unbuilt};
use super::check::{Accepted, Checker};
use super::levels::Level;
use super::process::{self, Folder};
use super::{Backend, Job, Outcome};

/// Runs what [`mosaic_js`] makes.
#[derive(Debug)]
pub struct JavaScript {
    folder: Folder,
    is_dev: bool,
    /// Every program is a work in the background, in a worker.
    is_apart: bool,
    checker: Checker,
}

impl JavaScript {
    /// What findings are called.
    pub fn name(is_dev: bool) -> &'static str {
        if is_dev { "js-dev" } else { "js" }
    }

    /// What people get who write the program, or who use it.
    ///
    /// # Errors
    /// If there is no room for its files.
    pub fn new(is_dev: bool) -> Result<Self, String> {
        let folder = Folder::new(&Self::name(is_dev).replace('-', "_"))?;
        folder.write("report.mjs", REPORT)?;
        folder.write("run.mjs", DRIVER)?;
        Ok(Self {
            folder,
            is_dev,
            is_apart: false,
            checker: Checker::default(),
        })
    }

    /// What findings are called of programs that run in web workers.
    pub const APART: &str = "js-apart";

    /// A release in which each program runs as a work in the background, in a thread that stands in for a web worker. Programs that need the page are
    /// left out.
    ///
    /// # Errors
    /// If there is no room for its files.
    pub fn apart() -> Result<Self, String> {
        let folder = Folder::new("js_apart")?;
        folder.write("package.json", r#"{ "type": "module" }"#)?;
        folder.write("report.mjs", REPORT)?;
        folder.write("worker.mjs", WORKER)?;
        folder.write("run.mjs", APART_DRIVER)?;
        Ok(Self {
            folder,
            is_dev: false,
            is_apart: true,
            checker: Checker::default(),
        })
    }
}

/// Writes what a program did as `report.rs` describes it.
pub(super) const REPORT: &str = r#"
import { writeSync } from 'node:fs';
const hidden = /["\\\u0000-\u001f\u007f-\u009f\u2028\u2029]/g;
const hide = c => c === '\n' ? '\\n' : c === '"' || c === '\\' ? '\\' + c : `\\u{${c.charCodeAt(0).toString(16)}}`;
export const quoted = text => `"${String(text).replace(hidden, hide)}"`;
export const say = text => {
  const bytes = Buffer.from(text);
  for (let at = 0; at < bytes.length;) {
    try { at += writeSync(1, bytes, at) } catch (e) { if (e.code !== 'EAGAIN') throw e }
  }
};
/** How a program ended that threw this. */
export const endOf = e => {
  const code = /^[a-z_]+\.[a-z_]+(?=:|$)/.exec(e?.message);
  return code ? `stops with ${code[0]}`
    : /call stack/.test(e?.message) ? 'stops with program.too_deep'
    : `breaks ${quoted(e?.stack ?? e)}`;
};
"#;

/// Runs those of a module from a number on.
const DRIVER: &str = r#"
import { endOf, quoted, say } from './report.mjs';
let printed;
console.log = text => { printed.push(`prints ${quoted(text)}\n`) };
const { runs, reset } = await import('./made.mjs');
for (let i = +process.argv[2]; i < runs.length; i++) {
  printed = [];
  say(`=== ${i}\n`);
  let end = 'ends';
  try {
    const value = runs[i]();
    if (value instanceof Promise) await value;
  } catch (e) { end = endOf(e) }
  reset();
  say(printed.join('') + end + '\n');
}
"#;

/// A stand-in for `Worker`, which the generator's own tests use too.
const WORKER: &str = include_str!("../../../mosaic_js/tests/workers/worker.mjs");

/// The same as [`DRIVER`] for programs that run in workers. A page is over when something stops, so the process ends too, and the next one goes on with
/// what follows.
const APART_DRIVER: &str = r#"
import { endOf, quoted, say } from './report.mjs';
import { install, seen } from './worker.mjs';
install('.');
let printed, failed;
console.log = text => { printed.push(`prints ${quoted(text)}\n`) };
for (const event of ['uncaughtException', 'unhandledRejection']) process.on(event, error => failed(error));
const page = await import('./app.js');
for (let i = +process.argv[2]; i < page.runs.length; i++) {
  printed = [];
  say(`=== ${i}\n`);
  const before = { ...seen };
  let end = await new Promise(done => {
    failed = error => done(endOf(error));
    try {
      const task = page.runs[i](), look = () => page.isOver(task) ? done('ends') : setTimeout(look);
      look();
    } catch (e) { failed(e) }
  });
  // The page does by itself what a worker can't, so nobody would see these.
  if (seen.works === before.works) end = `breaks "it runs in the page"`;
  else if (end === 'ends' && seen.failed > before.failed) end = `breaks "it stops only in the worker"`;
  say(printed.join('') + end + '\n');
  if (end !== 'ends') break;
}
process.exit();
"#;

/// A module whose `runs` are these functions, each without parameters. For works, they give the task, and `isOver` says whether one has ended.
fn module(program: &Program, mains: &[FuncId], options: &Options) -> Result<Vec<File>, Unbuilt> {
    let facts = Facts::of(program, options);
    let mut g = Gen::new(&facts, options);
    let runs = mains.iter().map(|id| {
        let main = g.func_var(*id);
        // Those that use services want an owner, and others don't mind.
        let top = g.of_runtime("top");
        let call = E::call(main.into(), vec![top.clone()], Span::default());
        if options.workers == Workers::Never {
            return F::arrow(vec![], vec![S::expr(call)]).into();
        }
        let start = g.of_runtime("start");
        F::giving(vec![], E::call(start, vec![top, call], Span::default())).into()
    });
    let runs = E::Array(runs.collect());
    let stopped = g.of_runtime("stopped");
    let reset = E::assign(stopped.member("_by"), E::Undefined);
    let reset = F::arrow(vec![], vec![S::expr(reset)]).into();
    let task = g.script.vars.add(Symbol::new("task"));
    let is_over = F::giving(vec![task], E::from(task).member("_over")).into();
    for (name, value) in [("runs", runs), ("reset", reset), ("isOver", is_over)] {
        let var = g.script.vars.add(Symbol::new(name));
        g.script.exports.push((var, Symbol::new(name)));
        g.script.items.push(Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        });
    }
    let script = g.script().map_err(|missing| {
        if missing.iter().all(|missing| missing.what == NEEDS_PAGE) {
            return Unbuilt::NotYet(missing.iter().map(|missing| missing.at.file).collect());
        }
        Unbuilt::Broken(format!("{missing:?}"))
    })?;
    Ok(files_of_script(&script, options))
}

impl Batch for JavaScript {
    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt> {
        let options = if self.is_dev {
            Options::dev(Default::default())
        } else {
            Options::release(Default::default())
        };
        if !self.is_apart {
            let files = module(program, mains, &options)?;
            return Ok(self.folder.write("made.mjs", &files[0].text)?);
        }
        let options = Options {
            workers: Workers::Cut,
            ..options
        };
        let facts = Facts::of(program, &options);
        let g = Gen::new(&facts, &options);
        let stay = mains.iter().filter(|main| !g.can_leave(**main));
        let stay: Vec<_> = stay.map(|main| program.funcs[*main].span.file).collect();
        if !stay.is_empty() {
            return Err(Unbuilt::NotYet(stay));
        }
        let (program, mains) = in_works(program, mains);
        let program = mosaic_js::code::cut(std::borrow::Cow::Owned(program), &options);
        for file in module(&program, &mains, &options)? {
            self.folder.write(&file.path, &file.text)?;
        }
        Ok(())
    }

    fn start(&mut self, from: usize, _: usize) -> Result<process::Ran, String> {
        let mut node = Command::new("node");
        node.current_dir(self.folder.path())
            .arg("run.mjs")
            .arg(from.to_string());
        process::run(&mut node, Duration::from_secs(120))
    }
}

impl Backend for JavaScript {
    fn name(&self) -> &str {
        if self.is_apart {
            return Self::APART;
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
            None
        } else {
            Some(Level::Balanced)
        };
        batch::run(self, level, calls)
    }
}
