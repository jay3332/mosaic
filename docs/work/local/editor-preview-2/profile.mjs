// Asks again and again after a letter, for a profile. The module needs its names: take target/wasm32-unknown-unknown/release/mosaic_play.wasm.
// node --cpu-prof --cpu-prof-dir=profiles profile.mjs <module> <program> 150 completion && node phases.mjs profiles/*.cpuprofile
import { readFileSync } from 'node:fs';
import { open } from '../../../../playground/compiler/module.js';
const c = open(new WebAssembly.Module(readFileSync(process.argv[2])));
const text = readFileSync(process.argv[3], 'utf8'), n = +process.argv[4], method = process.argv[5] ?? 'hover';
const place = text.lastIndexOf('\n', text.lastIndexOf('Text(')) + 1;
for (let i = 0; i < n; i++) { const now = text.slice(0, place) + `Text("${i}")\nText("", font: s` , whole = now + text.slice(place); const at = method === 'hover' ? place + 2 : now.length; const line = whole.slice(0, at).split('\n').length - 1, character = at - whole.lastIndexOf('\n', at - 1) - 1;
  c.ask({ do: 'ask', files: [{ path: 'main.mos', text: whole }], message: { id: 1, method: 'textDocument/' + method, params: { textDocument: { uri: 'play:///main.mos' }, position: { line, character } } } }); }
