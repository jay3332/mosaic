// All tests of the runtime: `node run.mjs [part of a file name] [part of a test name]`. With NAMES=1 it also says which ones passed.
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { readFileSync, readdirSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Worker } from 'node:worker_threads';
import { parts } from '../names.js';
import { bundle } from '../build.mjs';
import { runTests, tests } from './check.js';
import { sockets } from './sockets.mjs';

const here = dirname(fileURLToPath(import.meta.url)), [file = '', name = ''] = process.argv.slice(2), files = readdirSync(here).filter(f => f.includes(file));
let failures = 0;
// A file that takes longer than two minutes hangs, maybe in a loop that leaves nothing else a turn. So another thread looks at the time, and ends everything.
const watch = new Worker(`let test, timer;
  require('node:worker_threads').parentPort.on('message', ([file, name]) => {
    if (test = name) return;
    clearTimeout(timer), timer = setTimeout(() => {
      require('node:fs').writeSync(1, 'FAILED  ' + file + ': hangs in ' + (test || 'no test') + '\\n'), process.kill(process.pid, 'SIGKILL');
    }, 120000);
  });`, { eval: true });
watch.unref();
const report = (where, { n, failed, passed = [] }) => {
  console.log(`${failed.length ? 'FAILED' : 'ok'}  ${where}: ${n - failed.length} of ${n}`);
  failed.forEach(f => console.log('  ' + f));
  if (process.env.NAMES) passed.forEach(name => console.log('  passed: ' + name));
  failures += failed.length;
};

for (const f of files.filter(f => f.endsWith('.node.mjs'))) {
  tests.length = 0, watch.postMessage([f]);
  await import(join(here, f));
  report(f, await runTests(name, test => watch.postMessage([f, test])));
}

// Browser tests start with a line that says how to build them: without which parts, or with DEV, which the others don't have, whether with the style sheet of programs, and whether for pages of others.
const inBrowser = files.filter(f => f.endsWith('.page.js'));
if (inBrowser.length) {
  const { chromium } = createRequire(import.meta.url)('playwright');
  const css = readFileSync(join(here, '../reset.css'), 'utf8'), layout = /## Stylesheet\n+```css\n(.*?)```/s.exec(readFileSync(join(here, '../../../../docs/design/css-mapping.md'), 'utf8'))[1], pages = new Map, folder = join(here, '../../../../spec/model/scenarios');
  // What the specification's scenarios have to print.
  const scenarios = Object.fromEntries(readdirSync(folder).map(f => [f.slice(0, -4), /\/\* log\n(.*?)\*\//s.exec(readFileSync(join(folder, f), 'utf8'))[1].trimEnd().split('\n')]));
  let lastPart;
  const server = createServer((request, answer) => {
    const [, page, rest] = request.url.split('/');
    if (page === 'parts') {
      // Answers that come in parts. `closed` says whether the connection of the last one that went on was closed.
      const write = (text, wait) => new Promise(done => setTimeout(() => { answer.write(text), done() }, wait));
      if (rest === 'closed') return answer.end(`${lastPart}`);
      answer.writeHead(rest === 'missing' ? 404 : 200, { 'content-type': 'text/plain', ...rest === 'short' && { 'content-length': 10 } });
      (async () => {
        await write('one', 0), await write('two', 100);
        if (rest === 'short') return setTimeout(() => answer.destroy(), 100);
        if (rest !== 'on') return answer.end();
        lastPart = 'open', answer.on('close', () => { lastPart = 'closed' });
      })();
    } else if (page === 'echo') {
      // For tests of `http`.
      const body = [];
      request.on('data', part => body.push(part)).on('end', () => {
        const status = rest === 'moved' ? 302 : +rest || 200, wait = rest === 'slow' ? 5000 : 0;
        setTimeout(() => answer.writeHead(status, { 'content-type': 'text/plain', 'x-method': request.method, ...rest === 'moved' && { location: '/echo/200?moved' } }).end(Buffer.concat([Buffer.from(request.headers['x-test'] + ':'), ...body])), wait);
      });
    } else if (page === 'pictures') {
      answer.writeHead(200, { 'content-type': 'application/octet-stream' }).end(readFileSync(join(here, '../../../mosaic_image/tests/data', basename(rest))));
    } else if (page === 'films') {
      answer.writeHead(200, { 'content-type': 'video/webm' }).end(readFileSync(join(here, '../../../mosaic_media/tests/files', basename(rest))));
    } else answer.writeHead(200, { 'content-type': 'text/html' }).end(pages.get(page) || pages.get(request.headers.referer?.split('/')[3]) || '');
  });
  sockets(server);
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  // Without a window it would let everything play at once, which it does nowhere else.
  // Its microphone beeps, and is never the one of this computer.
  const browser = await chromium.launch({ args: ['--autoplay-policy=document-user-activation-required', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'] });
  for (const f of inBrowser) for (const small of [false, true]) {
    watch.postMessage([f]);
    const [first] = readFileSync(join(here, f), 'utf8').split('\n'), without = /without ([A-Z, ]+)/.exec(first)?.[1].split(/, */) || (first.includes('with DEV') ? [] : ['DEV']), unwanted = first.includes('with GUEST') ? without : [...without, 'GUEST'];
    const sheet = first.includes('with the real sheet') ? `@layer { ${css} ${layout} }`
      : css + ' #stage * { box-sizing: border-box; margin: 0; padding: 0; border: 0 solid } .L { position: fixed; inset: 0 auto auto 0; max-width: 100%; max-height: 100% }';
    const code = await bundle('start', Object.keys(parts).filter(p => !unwanted.includes(p)), {
      small, contents: `import ${JSON.stringify(join(here, f))}; import { runTests } from ${JSON.stringify(join(here, 'check.js'))}; globalThis.runTests = runTests;`,
    });
    const id = f.replace(/\W/g, '-') + small;
    pages.set(id, `<!doctype html><meta charset=utf-8><style>${sheet}</style><body><script>scenarios = ${JSON.stringify(scenarios)}</script><script type=module>${code.replaceAll('</script', '<\\/script')}</script>`);
    const context = await browser.newContext({ viewport: { width: 800, height: 600 }, hasTouch: true, permissions: ['clipboard-read', 'clipboard-write'] }), page = await context.newPage(), errors = [];
    page.on('pageerror', e => errors.push(`${e.name}: ${e.message}\n${e.stack}`));
    page.on('console', line => { if (line.type() === 'debug') watch.postMessage([f, line.text()]) });
    let touching, memory;
    // Real input: `await input('press', 'Tab')`.
    const input = async (kind, ...values) => {
      if (kind === 'press') await page.keyboard.press(...values);
      else if (kind === 'type') await page.keyboard.type(...values);
      else if (kind === 'keydown') await page.keyboard.down(...values);
      else if (kind === 'keyup') await page.keyboard.up(...values);
      else if (kind === 'compose') await (await context.newCDPSession(page)).send(...values);
      else if (kind === 'memory') {
        // What is left when everything that can go is gone: nodes, listeners and kB.
        memory ||= await context.newCDPSession(page);
        for (let i = 0; i < 3; i++) await memory.send('HeapProfiler.collectGarbage');
        const { nodes, jsEventListeners } = await memory.send('Memory.getDOMCounters'), { usedSize } = await memory.send('Runtime.getHeapUsage');
        return [nodes, jsEventListeners, Math.round(usedSize / 1024)];
      } else if (kind === 'layouts') {
        // How many times the page was laid out.
        memory ||= await context.newCDPSession(page);
        await memory.send('Performance.enable');
        return (await memory.send('Performance.getMetrics')).metrics.find(m => m.name === 'LayoutCount').value;
      } else if (kind === 'media') await page.emulateMedia(...values);
      else if (kind === 'touch') {
        // `touch('Start', x, y)`, `touch('Move', x, y)`, `touch('End')`
        touching ||= await context.newCDPSession(page);
        const [type, x, y] = values;
        await touching.send('Input.dispatchTouchEvent', { type: 'touch' + type, touchPoints: type === 'End' ? [] : [{ x, y }] });
      } else await page.mouse[kind](...values);
    };
    await page.exposeFunction('input', input);
    await page.goto(`http://127.0.0.1:${server.address().port}/${id}/`);
    const result = await page.evaluate(name => globalThis.runTests ? runTests(name, test => console.debug(test)) : { n: 1, failed: ['the script did not start'] }, name).catch(e => ({ n: 1, failed: [String(e)] }));
    const expected = await page.evaluate(() => globalThis.expectedErrors || 0).catch(() => 0);
    if (errors.length !== expected) result.failed.push(`${errors.length} errors, ${expected} expected: ${errors.join('\n')}`);
    report(f + (small ? ', small' : ''), result);
    await context.close();
  }
  await browser.close();
  server.close(), server.closeAllConnections();
}
process.exitCode = failures ? 1 : 0;
