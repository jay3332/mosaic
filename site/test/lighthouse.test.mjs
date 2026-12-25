// Measures the first page and a chapter as on a phone with a slow connection, with Lighthouse.

import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import lighthouse from 'lighthouse';
import { chromium } from 'playwright';
import { serve } from '../serve.mjs';

const PORT = 9333;
let site, browser;
before(async () => {
  site = await serve(join(dirname(fileURLToPath(import.meta.url)), '../dist'));
  browser = await chromium.launch({ args: [`--remote-debugging-port=${PORT}`] });
});
after(async () => {
  await browser?.close();
  site?.close();
});

for (const path of ['', 'guide/state', 'reference/Button', 'spec/types']) {
  test(`${path || 'first page'} is fast on a phone`, async t => {
    const { lhr } = await lighthouse(site.address + path, { port: PORT, output: 'json', logLevel: 'error', onlyCategories: ['performance', 'accessibility', 'best-practices', 'seo'] });
    const value = name => lhr.audits[name].numericValue;
    const scores = Object.fromEntries(Object.values(lhr.categories).map(c => [c.id, Math.round(c.score * 100)]));
    t.diagnostic(`${JSON.stringify(scores)}, largest text after ${Math.round(value('largest-contentful-paint'))} ms, blocked for ${Math.round(value('total-blocking-time'))} ms, moved by ${value('cumulative-layout-shift')}, ${Math.round(value('total-byte-weight') / 1000)} kB`);
    const failed = Object.values(lhr.categories).flatMap(c => c.auditRefs.filter(r => r.weight && lhr.audits[r.id].score !== null && lhr.audits[r.id].score < 0.9).map(r => r.id));
    assert.deepEqual(failed, []);
    if (path === '') assert.ok(value('largest-contentful-paint') < 1000, 'the first page takes longer than a second');
  });
}
