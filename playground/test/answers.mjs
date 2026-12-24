// Asks the module what `mosaic_tools` was asked on this machine, and says where the answers are different:
//
//     cargo run --release -p mosaic_play --example answers -- [rounds] [seed] | node playground/test/answers.mjs [module]
//
// Places come as bytes on one side and as UTF-16 units on the other. Each fix is made here as a page can make it, in a string, and must give what the bytes give.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { open } from '../compiler/module.js';

const module = new WebAssembly.Module(readFileSync(process.argv[2] ?? new URL('../mosaic.wasm', import.meta.url)));
let compiler = open(module), programs = 0, problems = 0, fixes = 0, longest = [0, 0], wrong = 0;

/** Pieces are put into a text from its end on, so places before them stay right. */
const edited = (text, edits, from, to) => edits.toSorted((a, b) => b[from] - a[from] || b[to] - a[to]).reduce((text, edit) => text.slice(0, edit[from]) + edit.text + text.slice(edit[to]), text);

const compare = ({ files, problems: expected, likely, fixed }) => {
  const texts = Object.fromEntries(files.map(({ path, text }) => [path, text]));
  /** A place of the module in bytes. Those in the library have texts that the page doesn't have. */
  const bytes = place => {
    const text = texts[place.file];
    return text === undefined ? { file: place.file } : { file: place.file, start: Buffer.byteLength(text.slice(0, place.from)), end: Buffer.byteLength(text.slice(0, place.to)) };
  };
  const wanted = at => texts[at.file] === undefined ? { file: at.file } : at;
  const begin = performance.now(), found = compiler.ask({ do: 'check', files, limit: 1e6 });
  const took = performance.now() - begin;
  if (took > longest[0]) longest = [took, programs];
  assert.deepEqual(found.diagnostics.map(({ code, message, notes = [], related = [], fixes = [], ...at }) => ({ code, message, notes, at: bytes(at), labels: related.map(label => ({ at: bytes(label), message: label.message })), fixes: fixes.map(fix => fix.title) })),
    expected.map(({ code, message, notes, at, labels, fixes }) => ({ code, message, notes, at: wanted(at), labels: labels.map(label => ({ at: wanted(label.at), message: label.message })), fixes: fixes.map(fix => fix.title) })));
  found.diagnostics.forEach((problem, i) => problem.fixes?.forEach((fix, k) => {
    const native = expected[i].fixes[k].edits.map(({ at, text }) => ({ ...at, text }));
    const changed = new Map(compiler.ask({ do: 'apply', files, edits: fix.edits }).changed.map(file => [file.file, file]));
    for (const file of new Set(native.map(edit => edit.file))) {
      const text = texts[file], here = edit => edit.file === file;
      const after = edited(text, fix.edits.filter(here), 'from', 'to');
      // `latin1` has one character for each byte.
      const asBytes = text => Buffer.from(text).toString('latin1');
      const right = Buffer.from(edited(asBytes(text), native.filter(here).map(edit => ({ ...edit, text: asBytes(edit.text) })), 'start', 'end'), 'latin1').toString();
      assert.equal(after, right, fix.title);
      const made = changed.get(file);
      if (made) assert.equal(edited(text, made.changes, 'from', 'to'), made.text);
      else assert.equal(after.replaceAll('\r\n', '\n'), text.replaceAll('\r\n', '\n'));
    }
    fixes++;
  }));
  const all = compiler.ask({ do: 'fix', files, likely });
  assert.deepEqual(all.changed.map(({ file, text }) => ({ file, text })), fixed);
  for (const { file, text, changes } of all.changed) assert.equal(edited(texts[file], changes, 'from', 'to'), text);
  problems += found.diagnostics.length;
};

/** Node's own reader of lines also ends them at U+2028, which these programs have. */
async function* lines(input) {
  let rest = [];
  for await (let piece of input) {
    for (let end; (end = piece.indexOf(10)) >= 0; piece = piece.subarray(end + 1)) {
      yield Buffer.concat([...rest, piece.subarray(0, end)]).toString();
      rest = [];
    }
    rest.push(piece);
  }
}

for await (const line of lines(process.stdin)) {
  const program = JSON.parse(line);
  programs++;
  try {
    compare(program);
  } catch (error) {
    compiler = open(module);
    if (++wrong <= 5) console.log(`program ${programs}: ${error.message.slice(0, 2000)}\n${JSON.stringify(program.files).slice(0, 3000)}\n`);
  }
}
console.log(`${programs} programs, ${problems} problems, ${fixes} fixes, the longest check ${longest[0].toFixed(0)} ms for program ${longest[1]}, ${wrong} programs with other answers`);
process.exitCode = wrong || !programs ? 1 : 0;
