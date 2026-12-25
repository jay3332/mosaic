// How long the answers for an editor take in the module, right after a letter was typed: `node playground/build.mjs && node playground/asking.mjs [times] [module]`.
//
// Somebody types a name, letter by letter, into the last component of a program with 50, 500 or 5,000 lines. The program is examples one after the other,
// with other names in each copy. Each question comes with a text that the module hasn't seen.
//
// It says how long the processor has worked on an answer, which other programs hardly change, and in brackets how long it took.
import { readFileSync } from 'node:fs';
import { open } from './compiler/module.js';

const cpu = () => {
  // Older versions of Node only know what all threads have used.
  const { user, system } = (process.threadCpuUsage ?? process.cpuUsage).call(process);
  return (user + system) / 1000;
};
const times = +(process.argv[2] ?? 40), read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const module = new WebAssembly.Module(readFileSync(process.argv[3] ?? new URL('mosaic.wasm', import.meta.url)));
const DECLARED = /^(?:export )?(?:async )?(?:component|enum|struct|func|const|theme|template|service|type|context|layout|gesture|trait|draw) (\w+)/gm;

/** @param {number} lines */
const program = lines => {
  if (lines < 100) return [read('../examples/invite_row.mos'), read('../examples/hello.mos').replace(/\bApp\b/g, 'Hello'), read('../examples/counter.mos')].join('\n').replace(/^\/\/!.*\n/gm, '');
  let text = '';
  for (let copy = 0; text.split('\n').length < lines; copy++) {
    for (const name of ['counter', 'todo', 'settings', 'pomodoro', 'chat']) {
      const part = read(`../examples/${name}.mos`).replace(/^\/\/!.*\n/gm, '').replace(/^test "/gm, `test "${copy} `), names = [...part.matchAll(DECLARED)].map(found => found[1]);
      text += names.reduce((all, one) => all.replaceAll(new RegExp(`\\b${one}\\b`, 'g'), `${one}${name}${copy}`), part) + '\n';
    }
  }
  return text;
};

/** @param {string} text @param {number} at */
const position = (text, at) => ({ line: text.slice(0, at).split('\n').length - 1, character: at - text.lastIndexOf('\n', at - 1) - 1 });

for (const size of [50, 500, 5000]) {
  const text = program(size), compiler = open(module), all = /** @type {Record<string, number[][]>} */ ({});
  // In a view of the last component.
  const place = text.lastIndexOf('\n', text.lastIndexOf('Text(')) + 1, name = 'space', before = text.slice(0, place), after = text.slice(place);
  /** @param {string} what @param {string} typed @param {any} [message] @param {string} [method] */
  const ask = (what, typed, method, at = place + typed.length) => {
    const now = before + typed + after, files = [{ path: 'main.mos', text: now }], begin = performance.now(), used = cpu();
    const answer = compiler.ask(method ? { do: 'ask', files, message: { id: 1, method: `textDocument/${method}`, params: { textDocument: { uri: 'play:///main.mos' }, position: position(now, at) } } } : { do: 'check', files });
    (all[what] ??= []).push([cpu() - used, performance.now() - begin]);
    if (answer.error || method && answer.said[0].error) throw Error(JSON.stringify(answer).slice(0, 300));
    return method ? answer.said[0].result : answer;
  };
  const problems = ask('check', '');
  if (problems.errors) throw Error(`line ${problems.diagnostics[0].line}: ${problems.diagnostics[0].message}`);
  for (let i = 0; i < times; i++) {
    const other = `Text("${i}")\n`;
    // A first letter, with everything still unknown, and then more of the same word.
    const first = ask('completion', `${other}Text("", font: ${name[0]}`, 'completion'), next = ask('one letter more', `${other}Text("", font: ${name.slice(0, 2)}`, 'completion');
    if (!first.items.length || !next.items.length) throw Error('nothing is offered');
    if (!ask('hover', `${other}Text("", font: ${name.slice(0, 3)}`, 'hover', place + 2)) throw Error('there is no hover');
    if (!ask('signature', `${other}Text("${i}`, 'signatureHelp')) throw Error('there is no signature');
    ask('check', `${other}Text("", font: ${name.slice(0, 4)}`);
    if (!ask('hover after it', `${other}Text("", font: ${name.slice(0, 4)}`, 'hover', place + 2)) throw Error('there is no hover');
  }
  console.log(`${text.split('\n').length} lines, ${(compiler.memory / 1e6).toFixed(0)} MB`);
  for (const [what, each] of Object.entries(all)) {
    const [first, ...later] = each, sorted = [0, 1].map(which => later.map(times => times[which]).sort((a, b) => a - b));
    /** @param {number} part */
    const at = part => sorted.map(times => times[Math.floor((times.length - 1) * part)]);
    /** @param {number[]} times */
    const show = ([used, whole]) => `${used.toFixed(1).padStart(6)} (${whole.toFixed(1)})`.padEnd(16);
    console.log(`  ${what.padEnd(16)} first ${show(first)} median ${show(at(.5))} 95 % ${show(at(.95))} ms`);
  }
}
