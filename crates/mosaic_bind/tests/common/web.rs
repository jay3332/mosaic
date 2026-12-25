//! Runs programs of Mosaic that use the declarations of a package, with the package itself, in Node or in a page.

use std::path::Path;
use std::process::Command;

use mosaic_bind::Bound;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

use super::node;

/// A program as a module for JavaScript, which exports the functions of it that are called `run` or `run_…`. Released, since
/// that is what changes most. Says what the checker finds, if that is a mistake.
pub fn compile(bound: &Bound, name: &str, text: &str) -> Result<String, String> {
    let mut project = mosaic_check::Project::new();
    let package = project.add_package(name, "");
    project.add_file(
        package,
        &format!("{}.mos", bound.module),
        bound.text.clone(),
    );
    let module = format!("use_{}", bound.module);
    project.add_file(package, &format!("{module}.mos"), text);
    let checked = mosaic_check::check(&project);
    let shown = |d| mosaic_base::render::text(project.sources(), d, false);
    let mistakes = checked.diagnostics.iter().filter(|d| d.is_error());
    let mistakes: Vec<String> = mistakes.map(shown).collect();
    if !mistakes.is_empty() {
        return Err(mistakes.join("\n"));
    }
    let keep = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    let passes = OptOptions {
        level: OptLevel::Release,
        keep_unused: true,
        ..Default::default()
    };
    let program = opt(program, &passes);
    let entries = (program.funcs.iter_enumerated())
        .map(|(id, func)| (id, func.name.to_string()))
        .filter(|(_, name)| name == "run" || name.starts_with("run_") && !name.contains('.'))
        .collect();
    let output = generate(&program, None, &Options::release(Entry::Functions(entries)))
        .map_err(|missing| format!("{missing:?}"))?;
    Ok(output.text("app.js").expect("a script").to_owned())
}

/// Runs each function of the program in Node or in a page, and gives their names with what they give, in the order of the
/// names.
pub fn run(bound: &Bound, project: &Path, name: &str, text: &str, is_page: bool) -> String {
    let app = format!("{name}.app.mjs");
    match compile(bound, name, text) {
        Ok(script) => std::fs::write(project.join(&app), script).unwrap(),
        Err(mistakes) => return mistakes,
    }
    let end = if is_page {
        "await globalThis.end(0, lines.join('\\n'));"
    } else {
        "console.log(lines.join('\\n'));"
    };
    // What waits is a generator, which gives functions that want its task. The names of the fields of a task are short in a
    // released program, but the first one that is looked at says whether it is over.
    let code = format!(
        "const app = await import('./{app}');
const finish = steps => new Promise((give, fail) => {{
  let over;
  const next = value => (step(value), {{ done: false, value() {{}} }});
  const task = new Proxy({{}}, {{ set: () => true, get: (_, key) => (over ??= key) === key ? 0 : {{ next }} }});
  const step = value => {{
    try {{
      const it = steps.next(value);
      it.done ? give(it.value) : it.value(task);
    }} catch (e) {{ fail(e) }}
  }};
  step();
}});
const lines = [];
for (const name of Object.keys(app).sort()) {{
  let end;
  try {{
    end = app[name]();
    if (typeof end?.next === 'function') end = await finish(end);
  }} catch (e) {{ end = e.stack }}
  lines.push(name + ': ' + end);
}}
{end}
"
    );
    let script = format!("{name}.run.mjs");
    std::fs::write(project.join(&script), code).unwrap();
    if is_page {
        return node::in_page(project, &script).1;
    }
    let output = Command::new("node")
        .arg(project.join(&script))
        .env("TZ", "UTC")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}
