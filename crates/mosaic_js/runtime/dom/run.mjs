// Runs the tests of generated programs with the small DOM, without a browser.
// `node run.mjs <folder>...`: for programs that were built with `Entry::Tests`, `[folder, [[name, error or null, printed lines], ...]]` as JSON, a line for each.
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { install, problems } from './window.js';

const say = console.log;
/** Runs every test with a page and a copy of the program of its own, because one that has stopped stays so. */
export const runTests = async (folder, part = '') => {
  const html = existsSync(join(folder, 'index.html')) ? readFileSync(join(folder, 'index.html'), 'utf8') : '', file = join(folder, 'app.css');
  const css = [...html.matchAll(/<style[^>]*>([^]*?)<\/style>/g)].map(found => found[1]).join('\n') + (existsSync(file) ? readFileSync(file, 'utf8') : '');
  const code = pathToFileURL(resolve(folder, 'app.js')).href, results = [];
  const load = async i => {
    install({ css });
    const { program } = await import(`${code}?${i}`).then(module => ({ program: globalThis.program || module }));
    globalThis.program = undefined;
    return program;
  };
  const names = (await load('names')).tests.map(test => test[0]);
  for (const [i, name] of names.entries()) {
    if (!name.includes(part)) continue;
    const { tests, runTest } = await load(i), printed = [];
    console.log = text => { printed.push(text) };
    let timer;
    const late = new Promise(done => { timer = setTimeout(done, 60000, 'it takes longer than a minute') });
    const ended = runTest(tests[i][1], tests[i][2]).then(() => null, error => String(error?.stack || error).split('\n').slice(0, 8).join('\n    '));
    const error = await Promise.race([ended, late]);
    clearTimeout(timer);
    console.log = say;
    results.push([name, error || problems().map(error => String(error?.stack || error)).join('\n') || null, printed]);
  }
  return results;
};
if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) {
  for (const folder of process.argv.slice(2)) say(JSON.stringify([folder, await runTests(folder, process.env.PART)]));
  // Timers of programs that never end.
  process.exit();
}
