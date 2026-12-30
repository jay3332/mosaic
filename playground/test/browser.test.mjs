// The same in Chromium: `NODE_PATH=<folder with playwright> node --test test/browser.test.mjs`. It is skipped without Playwright.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}

const folder = fileURLToPath(new URL('..', import.meta.url)), types = { '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm' };
let server, browser, page;
/** Paths that were asked for. */
const asked = [];

before(async () => {
  if (!chromium) return;
  server = createServer(({ url }, answer) => {
    asked.push(url);
    if (url === '/') return answer.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Test</title>');
    const place = join(folder, url);
    if (existsSync(place)) answer.writeHead(200, { 'content-type': types[extname(url)] ?? 'text/plain' }).end(readFileSync(place));
    else answer.writeHead(404).end();
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  // The last test opens the module outside of a worker, which Chromium allows only up to 8 MB. The playground itself always has a worker.
  browser = await chromium.launch({ args: ['--enable-features=WebAssemblyUnlimitedSyncCompilation'] });
  page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
});
after(async () => {
  await browser?.close();
  server?.close();
});
const options = { skip: !chromium && 'there is no Playwright' };

test('questions, stops and new starts', options, async () => {
  const found = await page.evaluate(async () => {
    const { start } = await import('/compiler/index.js'), mosaic = globalThis.mosaic = start();
    const wrong = await mosaic.check({ 'main.mos': 'const a = b\n' });
    const stopped = await mosaic.stop().catch(({ kind, message }) => ({ kind, message }));
    const formatted = await mosaic.format({ 'main.mos': 'const  a = 1\n' });
    return { wrong, stopped, formatted, version: await mosaic.ready };
  });
  assert.equal(found.wrong.diagnostics[0].code, 'name.unknown');
  assert.equal(found.stopped.kind, 'stopped');
  assert.match(found.stopped.message, /somebody asked for it/);
  assert.equal(found.formatted.changed[0].text, 'const a = 1\n');
  assert.equal(found.version.interface, 1);
});

test('a new thread gets the module of the old one', options, async () => {
  asked.length = 0;
  const kinds = await page.evaluate(async () => {
    const { start } = await import('/compiler/index.js'), mosaic = start({ longest: 1 });
    await mosaic.ready.catch(() => {});
    const long = Array.from({ length: 20000 }, (_, i) => `export func f${i}(a: List<int>) -> List<int> = a.map(x => x + ${i})\n`).join('');
    const kinds = [];
    for (let i = 0; i < 3; i++) kinds.push(await mosaic.fix({ 'main.mos': long }).catch(({ kind }) => kind));
    mosaic.close();
    return kinds;
  });
  assert.deepEqual(kinds, ['time', 'time', 'time']);
  assert.equal(asked.filter(path => path === '/mosaic.wasm').length, 1);
});

test('a module that is not there', options, async () => {
  const kind = await page.evaluate(async () => {
    const { start } = await import('/compiler/index.js');
    return start({ address: '/nothing.wasm' }).check({}).catch(({ kind, message }) => `${kind}: ${message}`);
  });
  assert.equal(kind, "start: the compiler can't be loaded: 404 Not Found");
});

// A thread has less stack than a page: 85 % of it in Chromium 159, measured with a function that calls itself.
test('the deepest programs', options, async () => {
  const answers = await page.evaluate(async () => {
    const [{ compile, open }, { deepest }] = await Promise.all([import('/compiler/module.js'), import('/test/deep.mjs')]);
    const programs = deepest(open(await compile('/mosaic.wasm'))), answers = {};
    for (const [name, text, levels] of programs) for (const what of ['check', 'format', 'outline', 'fix']) {
      const answer = await globalThis.mosaic[what]({ 'main.mos': text }).then(({ ok }) => typeof ok, ({ kind, message }) => `${kind}: ${message}`);
      (answers[answer] ??= []).push(`${name} (${levels}): ${what}`);
    }
    return answers;
  });
  assert.deepEqual(Object.keys(answers), ['boolean'], JSON.stringify(answers, null, 2));
});
