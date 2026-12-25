// Says how long `show.wasm` takes from a changed letter to a painted picture, in a package of about 50 files:
//
//     node playground/build.mjs --show && node playground/preview-speed.mjs [times] [module]
import { readFileSync } from 'node:fs';
import { open } from './compiler/module.js';
import { many } from './many.mjs';

const times = +(process.argv[2] ?? 30), module = process.argv[3] ?? new URL('show.wasm', import.meta.url);
const compiled = new WebAssembly.Module(readFileSync(module));
const files = many(), packages = [{ name: 'many', uri: 'file:///many', folder: '', uses: {} }];

/** @param {number[]} all */
const middle = all => all.sort((a, b) => a - b)[all.length >> 1].toFixed(1).padStart(7);
console.log(`${Object.keys(files).length} files, ${times} changes. The best and the median in ms, on the clock and of the processor`);

for (const [component, path] of [[null, 'board/columns.mos'], ['board.columns.Columns', 'board/columns.mos'], ['player.main.Main', 'player/now.mos'], ['single.counter.Counter', 'single/counter.mos'], ['sheet.main.Main', 'sheet/formula.mos']]) {
  const player = open(compiled), file = path in files ? path : Object.keys(files).find(name => name.startsWith(path.split('/')[0]));
  const begin = performance.now();
  const around = { do: 'show', component, stage: true, packages, now: 0 };
  let answer = player.ask({ ...around, files: Object.entries(files).map(([path, text]) => ({ path, text })) });
  const first = performance.now() - begin;
  if (!answer.ok) {
    console.log(component, answer.reason ?? answer.error ?? answer.diagnostics.slice(0, 5).map(one => `${one.file}:${one.line}: ${one.message}`));
    continue;
  }
  player.ask({ do: 'frame', now: 0 });
  /** @type {{ show: number[], frame: number[], cpu: number[] }} */
  const all = { show: [], frame: [], cpu: [] };
  let now = 100;
  for (let i = 0; i < times; i++) {
    const text = `${files[file]}\nfunc typed${'x'.repeat(i % 20)}() -> int = ${i}\n`;
    const processor = process.cpuUsage(), start = performance.now();
    answer = player.ask({ ...around, files: [{ path: file, text }], gone: [], now });
    if (!answer.ok) throw Error(JSON.stringify(answer));
    const shown = performance.now();
    player.ask({ do: 'frame', now });
    const end = performance.now(), used = process.cpuUsage(processor);
    all.show.push(shown - start), all.frame.push(end - shown), all.cpu.push((used.user + used.system) / 1000);
    now += 100;
  }
  const say = Object.entries(all).map(([name, ms]) => `${name} ${Math.min(...ms).toFixed(1).padStart(6)} ${middle(ms)}`);
  console.log(`${(component ?? 'the app').padEnd(24)} first ${first.toFixed(0).padStart(5)}   ${say.join('   ')}   ${(player.memory / 1e6).toFixed(0)} MB`);
}
