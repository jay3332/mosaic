// Measures the programs in dist/ and apps/mosaic/, and writes results.json and RESULTS.md. See README.md.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { cpus, loadavg } from 'node:os';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';
import { install, operations, selectors, steps } from './programs.mjs';
import { report } from './report.mjs';
import { readOperations, readStart, record } from './trace.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(import.meta.url)('playwright');

const usage = `node run.mjs [options]

  --variants a,b    which to compare (default: all that are there). "vanilla", the hand-written one, is always measured
  --programs a,b    hello, counter, rows, todo (default: all)
  --only a,b        size, check, start, speed, memory (default: all)
  --samples n       pages opened per variant and program for start and speed (default 10)
  --repeats n       times each operation is done on one page (default 3)
  --clock c         what the tables show: cpu (default) is the time the page's main thread was running,
                    wall is all time that passed. results.json has both
  --note text       a sentence about the circumstances for RESULTS.md
  --out dir         where results.json and RESULTS.md go (default: here)
  --no-build        use dist/ as it is`;

const { values: options } = parseArgs({
  options: {
    variants: { type: 'string' }, programs: { type: 'string' }, only: { type: 'string' }, samples: { type: 'string', default: '10' },
    repeats: { type: 'string', default: '3' }, clock: { type: 'string', default: 'cpu' }, note: { type: 'string' },
    out: { type: 'string', default: here }, 'no-build': { type: 'boolean' }, help: { type: 'boolean' },
  },
});
if (options.help) {
  console.log(usage);
  process.exit();
}
function fail(text) {
  console.error(text);
  process.exit(1);
}
function choose(name, all, chosen = options[name]?.split(',') ?? all) {
  for (const one of chosen) if (!all.includes(one)) fail(`--${name}: there is no "${one}". There are ${all.join(', ')}.`);
  return all.filter(one => chosen.includes(one));
}
const known = ['vanilla', 'mosaic', 'solid', 'solid2', 'svelte', 'vue-vapor', 'preact', 'react'];
const samples = Number(options.samples), repeats = Number(options.repeats), { clock } = options;
if (!(samples >= 1 && repeats >= 1)) fail('--samples and --repeats are numbers from 1');
if (!['cpu', 'wall'].includes(clock)) fail('--clock is cpu or wall');
const programs = choose('programs', Object.keys(steps));
const parts = choose('only', ['size', 'check', 'start', 'speed', 'memory']);
const wanted = choose('variants', known);
if (!wanted.includes('vanilla')) wanted.unshift('vanilla');

if (!options['no-build']) {
  const { status } = spawnSync(process.execPath, [join(here, 'build.mjs'), '--variants', wanted.filter(name => name !== 'mosaic').join(',')], { stdio: 'inherit' });
  if (status) process.exit(status);
}

// ---- Pages

const folder = (variant, program) => variant === 'mosaic' ? join(here, 'apps/mosaic', program) : join(here, 'dist', variant, program);
const has = (variant, program) => existsSync(join(folder(variant, program), 'index.html'));
const variants = wanted.filter(variant => programs.some(program => has(variant, program)));
for (const variant of wanted) if (!variants.includes(variant)) console.log(`No pages of ${variant}, so it is left out`);

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.wasm': 'application/wasm' };
const server = createServer((request, response) => {
  const [, variant, program, ...rest] = new URL(request.url, 'http://localhost').pathname.split('/');
  const root = folder(variant, program), file = resolve(root, rest.join('/') || 'index.html');
  // With these two headers, a page gets precise clocks.
  const headers = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp', 'Cache-Control': 'no-store' };
  if (!known.includes(variant) || !file.startsWith(root) || !existsSync(file)) return response.writeHead(404, headers).end();
  response.writeHead(200, { ...headers, 'Content-Type': types[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const address = (variant, program) => `http://127.0.0.1:${server.address().port}/${variant}/${program}/index.html`;

const browser = await chromium.launch();
// Without this, a crash of the browser or a signal to end would leave the harness waiting for answers forever.
let finished = false;
browser.on('disconnected', () => { if (!finished) fail('\nThe browser is gone, so nothing was written'); });

/** Opens a page in a process of its own, calls `use`, and closes it. */
async function withPage(variant, program, use) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(String(error)));
  page.on('console', message => { if (message.type() === 'error' && !/favicon/.test(message.location().url)) errors.push(message.text()); });
  const tools = {
    page, errors,
    async open() {
      await page.goto(address(variant, program));
      await page.waitForFunction(() => performance.getEntriesByName('first-contentful-paint').length > 0);
      await page.evaluate(install, [program, selectorsOf(variant, program)]);
    },
  };
  try {
    return await use(tools);
  } catch (error) {
    error.message = `${variant}/${program}: ${error.message}${errors.length ? `\nThe page reported: ${errors.join('\n')}` : ''}`;
    throw error;
  } finally {
    await context.close();
  }
}

function selectorsOf(variant, program) {
  const file = join(folder(variant, program), 'bench.json');
  return { ...selectors[program], ...(existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')).selectors : {}) };
}

// ---- What is measured

function size(variant, program) {
  const sizes = { raw: 0, gzip: 0, brotli: 0, js: { raw: 0, gzip: 0, brotli: 0 } };
  for (const name of ['index.html', 'app.css', 'app.js']) {
    const file = join(folder(variant, program), name);
    if (!existsSync(file)) continue;
    const data = readFileSync(file);
    const each = { raw: data.length, gzip: gzipSync(data, { level: 9 }).length, brotli: brotliCompressSync(data, { params: { [constants.BROTLI_PARAM_SIZE_HINT]: data.length } }).length };
    for (const key in each) {
      sizes[key] += each[key];
      if (name === 'app.js') sizes.js[key] = each[key];
    }
  }
  return sizes;
}

/** What the page shows at the start and after every step. */
const walk = (variant, program) => withPage(variant, program, async ({ page, open, errors }) => {
  const states = [];
  const frame = () => page.evaluate(() => new Promise(done => requestAnimationFrame(() => setTimeout(done))));
  await open();
  states.push(['start', await page.evaluate(() => bench.snapshot())]);
  for (const [name, kind, target, index, text] of steps[program]) {
    try {
      if (kind === 'press') await page.keyboard.press(text);
      else {
        const element = (await page.evaluateHandle(([target, index]) => bench.find(target, index), [target, index])).asElement();
        if (!element) throw new Error(`"${target}" is not on the page`);
        if (kind === 'click') await element.click({ force: true, timeout: 20000 });
        else {
          await element.selectText();
          await page.keyboard.type(text);
        }
      }
      await frame();
      states.push([name, await page.evaluate(() => bench.snapshot())]);
    } catch (error) {
      states.push([name, { exact: `failed: ${error.message}`, content: `failed: ${error.message}` }]);
      break;
    }
  }
  let keyed;
  if (program === 'rows') {
    // Elements must follow their data: swapping moves them, and new data gets new ones.
    keyed = await page.evaluate(async () => {
      await bench.click('run');
      bench.mark();
      await bench.click('swaprows');
      const swapped = bench.positions([1, 998, 5]).join() === '998,1,5';
      await bench.click('remove', 3);
      const removed = bench.positions([3, 5]).join() === '-1,4';
      bench.mark();
      await bench.click('run');
      return swapped && removed && bench.positions([0, 500]).join() === '-1,-1';
    });
  }
  return { states, keyed, errors: [...errors] };
});

function compare({ states, keyed, errors }, wanted) {
  const difference = kind => {
    for (const [i, [name, state]] of wanted.states.entries()) {
      const is = states[i]?.[1][kind] ?? 'nothing', should = state[kind];
      if (is === should) continue;
      let at = 0;
      while (is[at] === should[at]) at++;
      const part = text => text.slice(Math.max(0, at - 80), at + 80).trim();
      return { step: name, is: part(is), should: part(should) };
    }
  };
  const exact = difference('exact'), content = difference('content');
  return { steps: wanted.states.length, exact: !exact, content: !content, keyed, errors, difference: content ?? exact };
}

async function start(variant, program, wait = 300) {
  const result = await withPage(variant, program, async ({ page }) => {
    // Nothing else is asked of the page while it is recorded, because that would be recorded, too.
    const events = await record(browser, async () => {
      await page.goto(address(variant, program));
      await new Promise(done => setTimeout(done, wait));
    });
    const time = readStart(events);
    return time && { ...time, paint: await page.evaluate(() => performance.getEntriesByName('first-contentful-paint')[0].startTime) };
  });
  return result ?? start(variant, program, wait * 3);
}

const speed = (variant, program) => withPage(variant, program, async ({ page, open }) => {
  const session = await page.context().newCDPSession(page), list = operations[program];
  const click = (target, index) => page.evaluate(([target, index]) => bench.click(target, index), [target, index]);
  const run = ({ name, click: target, index }, timed) => target ? page.evaluate(args => bench.click(...args), [target, index, timed && name])
    : page.evaluate(args => bench.act(...args), [name, timed]);
  const prepare = async operation => { for (const target of operation.prepare ?? []) await click(target); };
  await open();
  for (let i = 0; i < 5; i++) for (const operation of list) {
    if (operation.once) continue;
    await prepare(operation);
    await run(operation, false);
  }
  const events = await record(browser, async () => {
    for (let i = 0; i < repeats; i++) for (const operation of list) {
      if (operation.once && i < repeats - 1) continue;
      await prepare(operation);
      await session.send('HeapProfiler.collectGarbage');
      if (operation.untimed) {
        await click(operation.click);
        continue;
      }
      await run(operation, true);
      if (operation.rows === undefined) continue;
      const rows = await page.evaluate(() => bench.count());
      if (rows !== operation.rows) throw new Error(`${rows} rows after "${operation.name}", not ${operation.rows}`);
    }
  });
  return readOperations(events);
});

const memory = variant => withPage(variant, 'rows', async ({ open, page }) => {
  const session = await page.context().newCDPSession(page);
  await session.send('Performance.enable');
  const heap = async () => {
    for (let i = 0; i < 3; i++) await session.send('HeapProfiler.collectGarbage');
    const { metrics } = await session.send('Performance.getMetrics');
    const { JSHeapUsedSize, Nodes, JSEventListeners } = Object.fromEntries(metrics.map(({ name, value }) => [name, value]));
    return { bytes: JSHeapUsedSize, nodes: Nodes, listeners: JSEventListeners };
  };
  const cycles = async count => { for (let i = 0; i < count; i++) for (const name of ['run', 'clear']) await page.evaluate(name => bench.click(name), name); };
  await open();
  const result = { ready: await heap() };
  await page.evaluate(() => bench.click('run'));
  result.rows1k = await heap();
  await page.evaluate(() => bench.click('clear'));
  await cycles(4); // The first one is what has just been done.
  result.cycles5 = await heap();
  await cycles(10);
  result.cycles15 = await heap();
  return result;
});

// ---- Statistics

function quantile(values, q) {
  const sorted = [...values].sort((a, b) => a - b), at = (sorted.length - 1) * q, low = Math.floor(at);
  return sorted[low] + (sorted[Math.min(low + 1, sorted.length - 1)] - sorted[low]) * (at - low);
}
const median = values => quantile(values, .5);
const round = value => Math.round(value * 1000) / 1000;

/** Turns a list of equally shaped objects of numbers into one of { median, q1, q3, min, n }. */
function summarize(list) {
  if (typeof list[0] === 'number') return { median: round(median(list)), q1: round(quantile(list, .25)), q3: round(quantile(list, .75)), min: round(Math.min(...list)), n: list.length };
  return Object.fromEntries(Object.keys(list[0]).map(key => [key, summarize(list.map(one => one[key]))]));
}

function shuffle(list) {
  const result = [...list];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

const loads = [loadavg()[0]];

/** Calls `measure` for each variant and round, in another order each time, so that disturbances hit all of them alike. */
async function interleave(name, chosen, rounds, measure) {
  const collected = Object.fromEntries(chosen.map(variant => [variant, []]));
  for (let i = 1; i <= rounds; i++) {
    process.stderr.write(`\r${name}: ${i} of ${rounds}   `);
    for (const variant of shuffle(chosen)) collected[variant].push(await measure(variant));
    loads.push(loadavg()[0]);
  }
  process.stderr.write('\n');
  return collected;
}

// ---- The run

const versions = JSON.parse(readFileSync(join(here, 'package.json'), 'utf8'));
const results = {
  date: new Date().toISOString().slice(0, 10), clock, samples, repeats, note: options.note,
  machine: { cpu: cpus()[0].model, cores: cpus().length, chromium: browser.version(), node: process.version },
  versions: { ...versions.dependencies, ...versions.devDependencies },
  programs: {},
};

try {
  for (const program of programs) {
    const chosen = variants.filter(variant => has(variant, program));
    const into = results.programs[program] = Object.fromEntries(chosen.map(variant => [variant, {}]));
    if (parts.includes('size')) for (const variant of chosen) into[variant].size = size(variant, program);
    if (parts.includes('check')) {
      const wanted = await walk('vanilla', program);
      for (const variant of chosen) {
        const check = into[variant].check = compare(variant === 'vanilla' ? wanted : await walk(variant, program), wanted);
        console.log(`${program}/${variant}: ${check.exact ? 'same page' : check.content ? 'same content, other elements' : `WRONG after "${check.difference.step}"`}${check.keyed === false ? ', not keyed' : ''}`);
        if (check.difference) console.log(`  is     ${check.difference.is.replaceAll('\n', '\n         ')}\n  should ${check.difference.should.replaceAll('\n', '\n         ')}`);
        if (check.errors.length) console.log(`  errors: ${check.errors.join('\n')}`);
      }
    }
    // Variants that do the wrong thing aren't timed.
    const right = chosen.filter(variant => into[variant].check?.content !== false);
    if (parts.includes('start')) {
      const all = await interleave(`${program}, start`, right, samples, variant => start(variant, program));
      for (const variant of right) into[variant].start = summarize(all[variant]);
    }
    if (parts.includes('speed') && operations[program].length) {
      const all = await interleave(`${program}, speed`, right, samples, variant => speed(variant, program));
      for (const variant of right) {
        const byName = {};
        for (const [name, time] of all[variant].flat()) (byName[name] ??= []).push(time);
        into[variant].speed = Object.fromEntries(Object.entries(byName).map(([name, times]) => [name, summarize(times)]));
      }
    }
    if (parts.includes('memory') && program === 'rows') {
      const all = await interleave('memory', right, Math.min(samples, 5), memory);
      for (const variant of right) into[variant].memory = summarize(all[variant]);
    }
  }
} finally {
  finished = true;
  await browser.close();
  server.close();
}
results.machine.load = { start: round(loads[0]), min: round(Math.min(...loads)), median: round(median(loads)), max: round(Math.max(...loads)) };

writeFileSync(join(options.out, 'results.json'), JSON.stringify(results, null, 1) + '\n');
writeFileSync(join(options.out, 'RESULTS.md'), report(results));
console.log(`Wrote ${join(options.out, 'RESULTS.md')} and results.json`);
if (Object.values(results.programs).some(of => Object.values(of).some(({ check }) => check && !(check.content && check.keyed !== false)))) process.exitCode = 1;
