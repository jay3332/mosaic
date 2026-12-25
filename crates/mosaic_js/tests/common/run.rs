//! Runs scripts in Node, and finds out where in the source they stopped.

use std::collections::HashMap;
use std::path::Path;

use mosaic_base::Span;
use mosaic_base::json::Json;
use mosaic_js::js::print::Mapping;
use mosaic_js::js::write::Text;

use super::values::CHECKS;

/// How a function has ended.
#[derive(Clone, PartialEq, Debug)]
pub enum End {
    /// What it gives, as text.
    Value(String),
    /// The code of the stop, and where it is in the source.
    Stop(String, Option<Span>),
}

/// What one call has done.
#[derive(Clone, PartialEq, Debug)]
pub struct Ran {
    pub end: End,
    /// What it printed.
    pub printed: Vec<String>,
}

/// The source of a place in a script, with lines and columns from 1 as V8 counts them.
pub fn place(mappings: &[Mapping], line: u32, column: u32) -> Option<Span> {
    let at = (line - 1, column - 1);
    let after = mappings.partition_point(|m| (m.line, m.column) <= at);
    let found = mappings[..after].last()?;
    (found.line == at.0).then_some(found.from).flatten()
}

const DRIVER: &str = r"
const { readFileSync, writeFileSync, appendFileSync } = await import('node:fs');
Error.stackTraceLimit = 60;
const jobs = JSON.parse(readFileSync('jobs.json', 'utf8')), results = {};
let printed;
console.log = text => { printed.push(text) };
for (const file of jobs) {
  const { runs, reset } = await import('./' + file + '.mjs');
  results[file] = [];
  for (const run of runs) {
    printed = [];
    writeFileSync('at.txt', file + ' ' + results[file].length);
    const begin = Date.now();
    let end;
    try {
      let value = run();
      if (value instanceof Promise) value = await value;
      end = { value };
    } catch (e) {
      const stack = [...String(e.stack).matchAll(/:(\d+):(\d+)\)?$/gm)].map(m => [+m[1], +m[2]]);
      end = { stop: e instanceof RangeError && !/^[a-z]+\./.test(e.message) ? 'program.too_deep: ' + e.message : String(e.message), stack, whole: String(e.stack) };
    }
    reset();
    if (Date.now() - begin > 500) appendFileSync('slow.txt', file + ' ' + results[file].length + ' ' + (Date.now() - begin) + '\n');
    results[file].push({ ...end, printed });
  }
}
writeFileSync('results.json', JSON.stringify(results));
";

/// Runs `runs` of each module, which exports a function `reset` too.
pub fn run(folder: &Path, modules: &[(String, Text)]) -> HashMap<String, Vec<Ran>> {
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).expect("a file");
    for (name, text) in modules {
        put(&format!("{name}.mjs"), &text.code);
    }
    let names = modules.iter().map(|(name, _)| Json::from(name.as_str()));
    put("jobs.json", &Json::Arr(names.collect()).to_string());
    put("run.mjs", &format!("{CHECKS}{DRIVER}"));
    super::node(folder, "run.mjs", &[]);
    let results = std::fs::read_to_string(folder.join("results.json")).expect("results");
    let results = Json::parse(&results).expect("JSON");
    (modules.iter())
        .map(|(name, text)| {
            let runs = results
                .get(name)
                .and_then(Json::as_arr)
                .expect("results of each");
            let runs = runs.iter().map(|run| {
                let printed = run
                    .get("printed")
                    .and_then(Json::as_arr)
                    .unwrap_or_default();
                let printed = printed.iter().map(|p| p.as_str().unwrap_or("?").to_owned());
                let end = match run.get("stop").and_then(Json::as_str) {
                    None => End::Value(
                        run.get("value")
                            .and_then(Json::as_str)
                            .unwrap_or("")
                            .to_owned(),
                    ),
                    Some(message) => {
                        let stack = run.get("stack").and_then(Json::as_arr).unwrap_or_default();
                        let at = stack.iter().find_map(|frame| {
                            let [line, column] = frame.as_arr()? else {
                                return None;
                            };
                            place(
                                &text.mappings,
                                line.as_i64()? as u32,
                                column.as_i64()? as u32,
                            )
                        });
                        End::Stop(message.to_owned(), at)
                    }
                };
                Ran {
                    end,
                    printed: printed.collect(),
                }
            });
            (name.clone(), runs.collect())
        })
        .collect()
}
