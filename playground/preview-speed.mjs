// Says how long `show.wasm` takes from a changed letter to a painted picture, in a package of about 50 files: in Node and, with Playwright, in a page of
// Chromium, where it is the time until the canvas of a `Stage` has the picture.
//
//     node playground/build.mjs --show --fast && NODE_PATH=<folder with playwright> node playground/preview-speed.mjs [times] [module]
//
// With `MOSAIC_PROGRAM=<mosaic>` also the way of a panel in an editor: a letter goes to `mosaic lsp`, and its answer to `show.wasm`.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { loadavg, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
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

/** Asks the language server as an editor does. */
const editor = program => {
  const child = spawn(program, ['lsp'], { stdio: ['pipe', 'pipe', 'inherit'] }), waiting = new Map();
  let read = Buffer.alloc(0), last = 0;
  const send = message => {
    const text = JSON.stringify({ jsonrpc: '2.0', ...message });
    child.stdin.write(`Content-Length: ${Buffer.byteLength(text)}\r\n\r\n${text}`);
  };
  child.stdout.on('data', data => {
    read = Buffer.concat([read, data]);
    for (let end; (end = read.indexOf('\r\n\r\n')) >= 0;) {
      const from = end + 4, to = from + +/Content-Length: (\d+)/i.exec(read.subarray(0, end))[1];
      if (read.length < to) break;
      const message = JSON.parse(read.subarray(from, to));
      read = read.subarray(to);
      if (message.method && message.id != null) send({ id: message.id, result: null });
      else waiting.get(message.id)?.(message);
    }
  });
  return {
    notify: (method, params) => send({ method, params }),
    ask: (method, params) => new Promise((done, fail) => {
      waiting.set(++last, ({ result, error }) => error ? fail(Error(error.message)) : done(result));
      send({ id: last, method, params });
    }),
    end: () => child.kill(),
  };
};

if (process.env.MOSAIC_PROGRAM) {
  const folder = mkdtempSync(join(tmpdir(), 'many-')), uri = path => pathToFileURL(join(folder, 'src', path)).href;
  const server = editor(process.env.MOSAIC_PROGRAM), player = open(compiled);
  try {
    for (const [path, text] of Object.entries(files)) {
      mkdirSync(dirname(join(folder, 'src', path)), { recursive: true });
      writeFileSync(join(folder, 'src', path), text);
    }
    writeFileSync(join(folder, 'mosaic.toml'), 'name = "many"\n');
    await server.ask('initialize', { processId: process.pid, rootUri: pathToFileURL(folder).href, capabilities: {} });
    server.notify('initialized', {});
    const path = 'board/columns.mos', textDocument = { uri: uri(path) }, all = { server: [], show: [], frame: [], all: [] };
    const line = files[path].split('\n').findIndex(line => line.includes('component Columns')) + 1;
    server.notify('textDocument/didOpen', { textDocument: { ...textDocument, languageId: 'mosaic', version: 0, text: files[path] } });
    for (let i = 0, have; i <= times; i++) {
      // As fast as somebody writes, so that the check of the last letter still runs, too.
      await new Promise(done => setTimeout(done, 150));
      const start = performance.now(), text = `${files[path]}\nfunc typed${'x'.repeat(i % 20)}() -> int = ${i}\n`;
      server.notify('textDocument/didChange', { textDocument: { ...textDocument, version: i + 1 }, contentChanges: [{ text }] });
      const said = await server.ask('mosaic/preview', { textDocument, position: { line, character: 0 }, have });
      if (said.component !== 'board.columns.Columns' || i && said.files.length !== 1) throw Error(`${said.component} and ${said.files.length} files`);
      have = said.revision;
      const heard = performance.now(), { files: changed, gone, packages, component } = said;
      const answer = player.ask({ do: 'show', stage: true, files: changed, gone, packages, component, now: 150 * i });
      if (!answer.ok) throw Error(JSON.stringify(answer));
      const shown = performance.now();
      player.ask({ do: 'frame', now: 150 * i });
      const end = performance.now();
      if (i) all.server.push(heard - start), all.show.push(shown - heard), all.frame.push(end - shown), all.all.push(end - start);
      else console.log(`With the language server   first ${(end - start).toFixed(0).padStart(5)}`);
    }
    console.log(`After it                 ${Object.entries(all).map(([name, ms]) => `${name} ${Math.min(...ms).toFixed(1).padStart(6)} ${middle(ms)}`).join('   ')}`);
  } finally {
    server.end();
    rmSync(folder, { recursive: true, force: true });
  }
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
