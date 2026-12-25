// Says how long the compiler takes for a program of 200 lines, in Node and, with Playwright, on its thread in Chromium.
//
//     node playground/build.mjs && NODE_PATH=<folder with playwright> node playground/speed.mjs [times]
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { open } from './compiler/module.js';

const times = +(process.argv[2] ?? 60), read = path => readFileSync(new URL(path, import.meta.url));

/** Two of the examples in one file, and empty comments until it has 200 lines. */
const program = () => {
  const lines = ['settings', 'counter'].flatMap(name => read(`../examples/${name}.mos`).toString().trimEnd().replace('//!', '//').split('\n'));
  while (lines.length < 200) lines.push('//');
  return lines.slice(0, 200).join('\n') + '\n';
};

/** Runs in Node and in the page. `ask` gets a program and answers, or gives a promise of it. */
const measure = async (ask, text, times) => {
  const all = [];
  for (let i = 0; i <= times; i++) {
    // Somebody types a name, letter by letter, in the middle of the program.
    const typed = text.replace('\n\n', `\n\nconst typed${'x'.repeat(i % 20)} = ${i}\n`), begin = performance.now();
    const { errors, diagnostics } = await ask(typed);
    all.push(performance.now() - begin);
    if (errors) throw Error(`line ${diagnostics[0].line}: ${diagnostics[0].message}`);
  }
  const [first, second] = all, next = all.slice(1).sort((a, b) => a - b);
  return { first, second, best: next[0], median: next[next.length >> 1], '95 %': next[Math.floor(next.length * 0.95)] };
};
const say = (where, found) => console.log(where.padEnd(10), Object.entries(found).map(([name, ms]) => `${name} ${ms.toFixed(1)} ms`.padEnd(18)).join(''));

const wasm = read('mosaic.wasm'), text = program(), compiler = open(new WebAssembly.Module(wasm));
say('Node', await measure(text => compiler.ask({ do: 'check', files: [{ path: 'main.mos', text }] }), text, times));

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}
if (chromium) {
  const types = { js: 'text/javascript', wasm: 'application/wasm' };
  const server = createServer(({ url }, answer) => {
    const type = types[url.split('.').pop()];
    if (type) answer.writeHead(200, { 'content-type': type }).end(read(`.${url}`));
    else answer.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Speed</title>');
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    // The first check has the loading of the module in it.
    say('Chromium', await page.evaluate(`(async () => {
      const { start } = await import('/compiler/index.js'), mosaic = start(), measure = ${measure};
      return measure(text => mosaic.check({ 'main.mos': text }), ${JSON.stringify(text)}, ${times});
    })()`));
  } finally {
    await browser.close();
    server.close();
  }
} else console.log('Chromium   there is no Playwright');
