// Opens every single page on the smallest phone and on a large screen: nothing may stick out, whatever its content is.

import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import playwright from 'playwright';
import { serve } from '../serve.mjs';

const dist = join(dirname(fileURLToPath(import.meta.url)), '../dist');
const WIDTHS = [320, 1920];

test('no page is wider than the window', async () => {
  const paths = readdirSync(dist, { recursive: true })
    .filter(file => file.endsWith('.html'))
    .map(file => file.replaceAll('\\', '/').replace(/(^|\/)index\.html$/, '$1').replace(/\.html$/, ''));
  assert.ok(paths.length > 500);
  const site = await serve(dist);
  const browser = await playwright.chromium.launch();
  const wide = [];
  const look = async () => {
    const page = await browser.newPage();
    // Their room is reserved without them.
    await page.route(/\.webp$/, route => route.abort());
    for (let path; (path = paths.pop()) !== undefined;) {
      await page.goto(site.address + path, { waitUntil: 'domcontentloaded' });
      await page.evaluate(() => document.fonts.ready);
      for (const width of WIDTHS) {
        await page.setViewportSize({ width, height: 800 });
        const needs = await page.evaluate(() => document.documentElement.scrollWidth);
        if (needs > width) wide.push(`${path} needs ${needs}px of ${width}px`);
      }
    }
  };
  try {
    await Promise.all(Array.from({ length: 4 }, look));
  } finally {
    await browser.close();
    site.close();
  }
  assert.deepEqual(wide.sort(), []);
});
