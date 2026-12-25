// Looks at every single page on the smallest phone and on a large screen: nothing may stick out, whatever its content is.

import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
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
  // Opening each page takes a quarter of an hour. So one page of each kind is opened, and the others with the same style are put into it.
  const styles = path => (readFileSync(join(dist, path === '' || path.endsWith('/') ? `${path}index.html` : `${path}.html`), 'utf8').match(/<style.*?<\/style>|<link rel=stylesheet[^>]*>/gs) ?? []).join('').replaceAll('../', '');
  const kinds = Map.groupBy(paths, styles);
  const site = await serve(dist);
  const browser = await playwright.chromium.launch();
  const look = async width => {
    const wide = [];
    const page = await browser.newPage({ viewport: { width, height: 800 } });
    for (const of of kinds.values()) {
      await page.goto(site.address + of[0]);
      await page.evaluate(async () => { for (const font of document.fonts) await font.load() });
      wide.push(...await page.evaluate(async ([addresses, width]) => {
        const wide = [];
        for (const address of addresses) {
          const other = new DOMParser().parseFromString(await (await fetch(address)).text(), 'text/html');
          // The room of a picture is reserved without it.
          for (const picture of other.images) picture.src = 'data:,';
          document.body.replaceWith(other.body);
          const needs = document.documentElement.scrollWidth;
          if (needs > width) wide.push(`${address} needs ${needs}px of ${width}px`);
        }
        return wide;
      }, [of.map(path => site.address + path), width]));
    }
    return wide;
  };
  try {
    const wide = await Promise.all(WIDTHS.map(look));
    assert.deepEqual(wide.flat(), []);
  } finally {
    await browser.close();
    site.close();
  }
});
