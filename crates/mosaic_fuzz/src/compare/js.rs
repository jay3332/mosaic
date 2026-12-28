//! Programs without an interface as JavaScript, in Node.

use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{FuncId, Program};
use mosaic_js::Options;
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::tree::{Expr as E, Func as F, Item, Stmt as S};
use mosaic_js::js::write::{Style, write};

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

/// The text of a module whose `runs` are these functions, each without parameters.
fn module(program: &Program, mains: &[FuncId], options: &Options) -> Result<String, String> {
    let facts = Facts::of(program, options);
    let mut g = Gen::new(&facts, options);
    let runs = mains.iter().map(|id| {
        let main = g.func_var(*id);
        // Those that use services want an owner, and others don't mind.
        let top = g.of_runtime("top");
        let call = E::call(main.into(), vec![top], Span::default());
        F::arrow(vec![], vec![S::expr(call)]).into()
    });
    let runs = E::Array(runs.collect());
    let stopped = g.of_runtime("stopped");
    let reset = E::assign(stopped.member("_by"), E::Undefined);
    let reset = F::arrow(vec![], vec![S::expr(reset)]).into();
    for (name, value) in [("runs", runs), ("reset", reset)] {
        let var = g.script.vars.add(Symbol::new(name));
        g.script.exports.push((var, Symbol::new(name)));
        g.script.items.push(Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        });
    }
    let script = g.script().map_err(|missing| format!("{missing:?}"))?;
    let style = Style {
        is_readable: options.is_dev,
        shortens_properties: options.is_release(),
        maps: false,
    };
    Ok(write(&script, style).code)
}

impl Batch for JavaScript {
    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt> {
        let options = if self.is_dev {
            Options::dev(Default::default())
        } else {
            Options::release(Default::default())
        };
        let text = module(program, mains, &options)?;
        Ok(self.folder.write("made.mjs", &text)?)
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
