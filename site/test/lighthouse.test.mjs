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

// How long a script blocks the page depends on what else the computer does, so a page that is too slow is measured again. One that is really slow
// is slow every time.
const TRIES = 3;

for (const path of ['', 'guide/state', 'reference/Button', 'spec/types']) {
  test(`${path || 'first page'} is fast on a phone`, async t => {
    let failed;
    for (let i = 0; i < TRIES; i++) {
      const { lhr } = await lighthouse(site.address + path, { port: PORT, output: 'json', logLevel: 'error', onlyCategories: ['performance', 'accessibility', 'best-practices', 'seo'] });
      const value = name => lhr.audits[name].numericValue;
      const scores = Object.fromEntries(Object.values(lhr.categories).map(c => [c.id, Math.round(c.score * 100)]));
      t.diagnostic(`${JSON.stringify(scores)}, largest text after ${Math.round(value('largest-contentful-paint'))} ms, blocked for ${Math.round(value('total-blocking-time'))} ms, moved by ${value('cumulative-layout-shift')}, ${Math.round(value('total-byte-weight') / 1000)} kB`);
      failed = Object.values(lhr.categories).flatMap(c => c.auditRefs.filter(r => r.weight && lhr.audits[r.id].score !== null && lhr.audits[r.id].score < 0.9).map(r => r.id));
      if (path === '' && value('largest-contentful-paint') >= 1000) failed.push('the first page takes longer than a second');
      if (!failed.length) break;
    }
    assert.deepEqual(failed, []);
  });
}
