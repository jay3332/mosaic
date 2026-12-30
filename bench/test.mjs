// What has to be true of the results and the page, with numbers that are made up: node --test bench/test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { page, slowerPages, slowerPrograms } from './page.mjs';
import { clean, personal, reasons } from './results.mjs';

const about = (more = {}) => ({
  date: '2030-01-02 03:04 UTC', form: 'full', shared: false, machine: { system: 'Example 1', arch: 'x64', cores: 8, card: 'Example Card' },
  versions: { mosaic: 'mosaic 9.9.9', commit: 'abcdef123', changed: false, node: 'v22.0.0', chromium: '199.0.1.2' }, ...more,
});
const stats = (ratio, off = 0.01) => ({ median: ratio, q1: ratio - off, q3: ratio + off, min: ratio - off, n: 10, ratio, ratioQ1: ratio - off, ratioQ3: ratio + off });
const variant = ratio => ({
  size: { raw: 9000, gzip: 3000 * ratio, brotli: 2500 * ratio, js: { raw: 9, gzip: 9, brotli: 9 } },
  check: { steps: 6, exact: false, content: true, errors: ['http://127.0.0.1:4000/x failed'], difference: { step: 'more', is: '/home/somebody/x', should: 'y' } },
  start: { cpu: { script: stats(ratio), layout: stats(ratio), total: stats(ratio) }, paint: stats(ratio) },
  speed: { click100: { cpu: { script: stats(ratio), layout: stats(ratio), total: stats(ratio) } } },
});
const web = {
  date: '2030-01-02', clock: 'cpu', samples: 10, repeats: 3, note: 'the laptop of somebody', versions: { svelte: '5.0.0' },
  machine: { cpu: 'Exact Processor 9000', cores: 8, chromium: '199.0.1.2', node: 'v22.0.0', load: { start: 0.1, min: 0.1, median: 1, max: 1.2 } },
  programs: { counter: { vanilla: variant(1), control: variant(0.5), mosaic: variant(1.5), svelte: variant(1.2), react: variant(1.495) } },
};
const run = (toolkit, title, times) => ({
  toolkit, title, program: 'counter', hasProbe: false, size: 3e6 * times, right: true, libraries: { '/usr/lib/libexample.so.1': 5e6 },
  starts: [10, 11, 12].map(first => ({ first: first * times, ms: first * times, cpu: 5 * times })), sessions: Array.from({ length: 10 }, () => ({ idle: { memory: 2e7 * times, own: 1e7, cpu: times, wakeups: 1, processes: 1 } })),
});
const native = {
  date: '2030-01-02 03:04 UTC', system: 'Example 1, 6.1.0-secret, x64', processor: '8 × Exact Processor 9000', fonts: 10, note: null, versions: { mosaic: 'abcdef123', gtk: '4.0' }, skipped: {},
  commands: ['node run.mjs --samples 10'], display: 'the display of this computer', renderer: 'Example Card', others: { median: 0, highest: 1, values: [0] }, scale: 1, toolkits: ['mosaic', 'gtk'], samples: [10, 10],
  problems: ["GTK 4 counter at a start in round 1: /home/somebody/x isn't there"], programs: [run('mosaic', 'Mosaic', 2), run('gtk', 'GTK 4', 1)],
};
const large = [{ components: 100, parts: { check: { taken_with: 'Exact Processor 9000, 8 of 8 threads, mosaic 9.9.9', date: '2030-01-02T03:04:05Z', rounds: { mosaic: 10 }, samples: { time: { mosaic: [1] } }, failed: { slint: 'after "time", /home/somebody/slint is gone' } } } }];
const result = clean(about(), { web, native, large });

test('nothing about the person or the exact computer is kept', () => {
  const text = JSON.stringify(result);
  for (const secret of ['Exact Processor', 'secret', 'somebody', '/usr/lib', '127.0.0.1']) assert.ok(!text.includes(secret), secret);
  assert.deepEqual(personal(text, ['my-laptop', 'somebody', '/home/somebody']), []);
  assert.equal(result.native.programs[0].libraries['libexample.so.1'], 5e6);
  assert.equal(result.large[0].parts.check.failed.slint, 'after "time"');
});

test('what is left is found', () => {
  for (const text of ['"/home/x/y"', 'at /tmp/abc/d', 'on my-laptop now', '//10.0.0.1:80', 'a.b@example.com', 'C:\\\\Users\\\\x']) assert.notDeepEqual(personal(text, ['my-laptop']), [], text);
  for (const text of ['npm:solid-js@2.0.6', '143.0.7499.4', 'https://rustup.rs/x/y', 'Card/PCIe/SSE2', 'my-laptops']) assert.deepEqual(personal(text, ['my-laptop', '']), [], text);
});

test('only full and quiet runs on a computer of one\'s own are on the page', () => {
  assert.deepEqual(reasons(result), { web: [], native: [] });
  const empty = page([]);
  assert.match(empty, /no numbers here yet/);
  for (const more of [{ form: 'short' }, { shared: true }, { versions: { ...about().versions, commit: undefined } }, { versions: { ...about().versions, changed: true } }]) {
    assert.equal(page([{ ...result, ...more }]), empty);
  }
  const virtual = { ...result, native: { ...result.native, display: 'a virtual display' } }, busy = { ...result, web: { ...result.web, machine: { ...result.web.machine, load: { start: 9 } } } };
  assert.deepEqual([reasons(virtual).native.length, reasons(busy).web.length], [1, 1]);
  assert.doesNotMatch(page([virtual]), /### Programs with a window/);
});

test('two computers never share a table', () => {
  const other = { ...result, date: '2031-01-02 03:04 UTC', machine: { ...result.machine, system: 'Example 2' } };
  assert.deepEqual(page([result, other]).match(/^## Example.*$/gm), ['## Example 2, x64, 8 cores, Example Card', '## Example 1, x64, 8 cores, Example Card']);
});

test('the page says where Mosaic takes more, unless the spreads touch', () => {
  const pages = slowerPages(result.web);
  assert.ok(pages.some(line => line.startsWith('`counter`, 100 clicks: 1.50× (1.49× – 1.51×). Less take Hand-written, 1.00× (0.99× – 1.01×); Svelte 5, 1.20×')), pages.join('\n'));
  assert.ok(!pages.some(line => /100 clicks.*React|Hand-written again/.test(line)));
  assert.ok(slowerPrograms(result.native).some(line => line.startsWith('Counter, first picture in ms: 22')));
  const text = page([result]);
  assert.doesNotMatch(text, /<su[bp]>|undefined|NaN/);
  assert.match(text, /\]\(native\/README\.md\)/);
});
