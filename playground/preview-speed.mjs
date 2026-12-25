// Says how long `show.wasm` takes from a changed letter to a painted picture, in a package of about 50 files: in Node and, with Playwright, in a page of
// Chromium, where it is the time until the canvas of a `Stage` has the picture.
//
//     node playground/build.mjs --show --fast && NODE_PATH=<folder with playwright> node playground/preview-speed.mjs [times] [module]
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { loadavg } from 'node:os';
import { open } from './compiler/module.js';
import { many } from './many.mjs';

const times = +(process.argv[2] ?? 30), module = process.argv[3] ?? new URL('show.wasm', import.meta.url);
const compiled = new WebAssembly.Module(readFileSync(module));
const files = many(), packages = [{ name: 'many', uri: 'file:///many', folder: '', uses: {} }];

/** @param {number[]} all */
const middle = all => all.sort((a, b) => a - b)[all.length >> 1].toFixed(1).padStart(7);
console.log(`${Object.keys(files).length} files, ${times} changes, with a load of ${loadavg()[0].toFixed(0)}. The best and the median in ms, on the clock and of the processor`);

for (const [component, path] of [[null, 'player/main.mos'], ['board.columns.Columns', 'board/columns.mos'], ['notes.main.Main', 'notes/markup.mos'], ['single.counter.Counter', 'single/counter.mos'], ['sheet.main.Main', 'sheet/formula.mos']]) {
  const player = open(compiled), file = path;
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
    if (!answer.ok || answer.left_out.length) throw Error(JSON.stringify(answer));
    const shown = performance.now();
    player.ask({ do: 'frame', now });
    const end = performance.now(), used = process.cpuUsage(processor);
    all.show.push(shown - start), all.frame.push(end - shown), all.cpu.push((used.user + used.system) / 1000);
    now += 100;
  }
  const say = Object.entries(all).map(([name, ms]) => `${name} ${Math.min(...ms).toFixed(1).padStart(6)} ${middle(ms)}`);
  console.log(`${(component ?? 'the app').padEnd(24)} first ${first.toFixed(0).padStart(5)}   ${say.join('   ')}   ${(player.memory / 1e6).toFixed(0)} MB`);
}

/** Runs in the page. A square in the corner has another color after each change, so that it can be seen when the picture is there. */
const measure = async (files, times) => {
  const { Stage } = await import('/compiler/stage.js'), stage = new Stage(document.querySelector('main'), { address: '/module.wasm' });
  const program = color => ({ ...files, 'shown.mos': `import board.columns.{Columns}\nexport component Shown {\n  Column {\n    Box(width: 40px, height: 40px, background: #${color})\n    Columns()\n  }\n}\n` });
  const context = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true }), all = [];
  for (let i = 0; i <= times; i++) {
    const color = [40 + i, 200 - i, 90], begin = performance.now();
    const answer = await stage.show(program(color.map(part => part.toString(16).padStart(2, '0')).join('')), { stage: true, component: 'shown.Shown' });
    if (!answer?.ok) throw Error(JSON.stringify(answer));
    for (let is; is !== color.join();) {
      await new Promise(done => requestAnimationFrame(done));
      const canvas = document.querySelector('canvas');
      context.drawImage(canvas, 10, 10, 1, 1, 0, 0, 1, 1);
      is = context.getImageData(0, 0, 1, 1).data.slice(0, 3).join();
    }
    all.push(performance.now() - begin);
  }
  return all;
};

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}
if (chromium) {
  const types = { js: 'text/javascript', wasm: 'application/wasm' }, read = path => readFileSync(new URL(path, import.meta.url));
  const server = createServer(({ url }, answer) => {
    const type = types[url.split('.').pop()];
    if (type) answer.writeHead(200, { 'content-type': type }).end(url === '/module.wasm' ? readFileSync(module) : read(`.${url}`));
    else answer.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Speed</title><main style="width: 800px; height: 600px"></main>');
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    const [first, ...all] = await page.evaluate(`(${measure})(${JSON.stringify(files)}, ${times})`);
    console.log(`Chromium, all of it       first ${first.toFixed(0).padStart(5)}   painted ${Math.min(...all).toFixed(1).padStart(6)} ${middle(all)}`);
  } finally {
    await browser.close();
    server.close();
  }
} else console.log('Chromium   there is no Playwright');
