// Looks at a page of each kind in a browser, in every width and in both looks.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { after, before, describe, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import playwright from 'playwright';
import { html } from '../lib/render.mjs';
import { searchIndex } from '../lib/search.mjs';
import { serve } from '../serve.mjs';

const dist = join(dirname(fileURLToPath(import.meta.url)), '../dist');
const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');

/** One of each kind, and those that have the widest content. */
const PAGES = ['', 'packages', 'guide/', 'guide/state', 'guide/finished-app', 'tutorials/', 'tutorials/timer', 'reference/', 'reference/icons', 'reference/Base', 'reference/Button', 'reference/List', 'reference/words', 'reference/language/layout-model', 'reference/command', 'reference/messages/', 'reference/messages/type.mismatch', 'examples/', 'examples/apps/board', 'examples/invite_row', 'examples/apps/sheet', 'examples/ports/puzzles/', 'examples/ports/puzzles/net-params', 'agents/', 'agents/mosaic/', 'spec/', 'spec/types', 'spec/layout', 'spec/appendix-diagnostics', 'status', 'not/there'];
const WIDTHS = [320, 390, 768, 1280, 1920];

const browsers = (process.env.BROWSERS ?? 'chromium').split(',');
for (const name of browsers) {
  describe(name, () => {
    let site, browser;
    before(async () => {
      site = await serve(dist);
      browser = await playwright[name].launch();
    });
    after(async () => {
      await browser?.close();
      site?.close();
    });

    /** `change` makes another page of what the server sends. */
    const open = async (path, { change, ...options } = {}) => {
      const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options });
      const page = await context.newPage();
      const wrong = [];
      page.on('console', message => message.type() === 'error' && !/404 \(Not Found\)/.test(message.text()) && wrong.push(message.text()));
      page.on('pageerror', error => wrong.push(String(error)));
      page.on('request', request => new URL(request.url()).origin !== new URL(site.address).origin && !request.url().startsWith('data:') && wrong.push(`asks another server: ${request.url()}`));
      if (change) await page.route(site.address + path, async route => route.fulfill({ contentType: 'text/html', body: change(await (await route.fetch()).text()) }));
      await page.goto(site.address + path);
      return { page, wrong, close: () => context.close() };
    };

    for (const path of PAGES) {
      test(`${path || 'first page'} fits everywhere`, async () => {
        for (const colorScheme of ['light', 'dark']) {
          const { page, wrong, close } = await open(path, { colorScheme });
          for (const width of WIDTHS) {
            await page.setViewportSize({ width, height: 800 });
            const wide = await page.evaluate(() => {
              const most = document.documentElement.clientWidth;
              if (document.documentElement.scrollWidth <= most) return [];
              const out = [...document.querySelectorAll('body *')].filter(e => e.getBoundingClientRect().right > most + 0.5 && !e.closest('pre,.table,.scroll,svg,[popover],dialog')).slice(0, 3).map(e => `${e.tagName}.${e.className}: ${e.textContent.trim().slice(0, 40)}`);
              return out.length ? out : ['something that only the page itself shows'];
            });
            assert.deepEqual(wide, [], `at ${width}px something sticks out`);
          }
          assert.deepEqual(wrong, []);
          await close();
        }
      });

      if (name !== 'chromium') continue;
      test(`${path || 'first page'} can be used by everybody`, async () => {
        for (const colorScheme of ['light', 'dark']) {
          for (const width of [390, 1280]) {
            const { page, close } = await open(path, { colorScheme, viewport: { width, height: 800 } });
            await page.evaluate(axe);
            const { violations } = await page.evaluate(() => axe.run({ runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'] }));
            // axe reads no formulas, and takes a header with nothing else for an empty one.
            const real = violations.map(v => ({ ...v, nodes: v.nodes.filter(n => !(v.id === 'empty-table-header' && n.html.includes('<math'))) })).filter(v => v.nodes.length);
            assert.deepEqual(real.map(v => `${v.id}: ${v.help}\n${v.nodes.slice(0, 3).map(n => `  ${n.html.slice(0, 160)}\n  ${n.failureSummary}`).join('\n')}`), [], `${colorScheme}, ${width}px`);
            await close();
          }
        }
      });
    }

    test('icons are found by their names and by what they mean', async () => {
      const { page, wrong, close } = await open('reference/icons');
      const field = page.getByRole('searchbox', { name: 'Search icons' });
      await field.fill('delete');
      const trash = page.locator('.icons li', { hasText: /^trash$/ });
      const anchor = page.locator('.icons li', { hasText: /^anchor$/ });
      await page.locator('.icons li[title]', { hasText: /^trash$/ }).waitFor();
      assert.ok(await trash.isVisible());
      assert.ok(!(await anchor.isVisible()));
      await field.fill('anch');
      assert.ok(await anchor.isVisible());
      assert.equal(await page.getByRole('status').textContent(), '1 icon');
      await field.fill('no such thing');
      assert.equal(await page.getByRole('status').textContent(), 'No icons');
      assert.deepEqual(wrong, []);
      await close();
    });

    // The list has hardly any packages yet, so these are made up.
    const made = Array.from({ length: 300 }, (_, i) => ({ name: `package_${i}${i === 7 ? '_with_a_name_that_nobody_wants_to_type_twice' : ''}`, about: i % 3 ? `Number ${i}` : `${'A sentence as long as it may be, about what it is for. '.repeat(4).slice(0, 190)} ${i}`, git: `https://github.com/somebody/package-${i}`, words: i === 150 ? ['package_1'] : [], license: i % 2 ? 'MIT' : undefined, version: i % 5 ? '1.0.0' : undefined }));
    const shelf = list => page => page.replace(/<ul class=packages>[^]*?<\/ul>/, '').replace('\n</article>', () => `\n${html([{ type: 'packages', list }], {})}\n</article>`);

    for (const count of [1, 300]) {
      test(`a list with ${count === 1 ? 'one package' : `${count} packages`} fits everywhere`, async () => {
        for (const colorScheme of ['light', 'dark']) {
          const { page, wrong, close } = await open('packages', { colorScheme, change: shelf(made.slice(-count)) });
          for (const width of WIDTHS) {
            await page.setViewportSize({ width, height: 800 });
            const { most, covered } = await page.evaluate(() => ({
              most: document.documentElement.scrollWidth - document.documentElement.clientWidth,
              covered: [...document.querySelectorAll('.packages li')].filter(li => li.querySelector('div').getBoundingClientRect().right > li.querySelector('figure').getBoundingClientRect().left && li.querySelector('div').getBoundingClientRect().bottom > li.querySelector('figure').getBoundingClientRect().top).length,
            }));
            assert.deepEqual({ most, covered }, { most: 0, covered: 0 }, `at ${width}px`);
            assert.equal(await page.getByRole('button', { name: 'Copy' }).first().isVisible(), true);
          }
          if (name === 'chromium') {
            await page.evaluate(axe);
            const { violations } = await page.evaluate(() => axe.run({ runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'] }));
            assert.deepEqual(violations.map(v => `${v.id}: ${v.nodes[0].html.slice(0, 160)}`), [], colorScheme);
          }
          assert.deepEqual(wrong, []);
          await close();
        }
      });
    }

    test('packages are found, the best ones first, and all are there without a script', async () => {
      const { page, wrong, close } = await open('packages', { change: shelf(made) });
      const field = page.getByRole('searchbox', { name: 'Search packages' });
      const shown = () => page.locator('.packages li:visible b').allTextContents();
      await field.fill('PACKAGE_1');
      assert.deepEqual((await shown()).slice(0, 3), ['package_1', 'package_150', 'package_10']);
      assert.equal(await page.locator('.seek [role=status]').textContent(), '111 packages');
      await field.fill('no such thing');
      assert.equal(await page.locator('.seek [role=status]').textContent(), 'No packages');
      await field.fill('');
      assert.deepEqual(await shown(), made.map(p => p.name));
      assert.deepEqual(wrong, []);
      await close();
      const still = await open('packages', { change: shelf(made), javaScriptEnabled: false });
      assert.equal(await still.page.locator('.packages li:visible').count(), 300);
      await still.close();
    });

    test('the search leads to a package, and packages leave room for pages', async () => {
      const { page, wrong, close } = await open('packages', { change: shelf(made) });
      let loads = 0;
      await page.route(`${site.address}search.json`, async route => {
        loads++;
        const index = await (await route.fetch()).json();
        const { pages } = searchIndex({ pages: new Map([['packages', { path: 'packages', title: 'Packages', blocks: [{ type: 'packages', list: made }] }]]) });
        const section = index.sections.push('Made up') - 1;
        index.pages.push(...pages.slice(1).map(([path, title, , parts]) => [path, title, section, parts]));
        await route.fulfill({ json: index });
      });
      assert.equal(loads, 0);
      await page.keyboard.press('/');
      const field = page.getByRole('combobox', { name: 'Search' });
      await field.fill('package');
      await page.locator('#the-found li').first().waitFor();
      const places = await page.locator('#the-found a').evaluateAll(all => all.map(a => a.hash));
      assert.equal(places.filter(hash => hash.startsWith('#package-package_')).length, 4);
      assert.ok(places.length > 4, places.join());
      await field.fill('package_299');
      await page.keyboard.press('Enter');
      await page.waitForURL(`${site.address}packages#package-package_299`);
      const seen = name => page.waitForFunction(id => {
        const { top, bottom } = document.querySelector('.packages li:target')?.id === id ? document.getElementById(id).getBoundingClientRect() : {};
        return bottom > top && bottom > 0 && top < innerHeight;
      }, `package-${name}`);
      await seen('package_299');
      // The search of the page hides it: once the link leads to where the address is already, and once the address changes.
      const own = page.getByRole('searchbox', { name: 'Search packages' });
      await own.fill('package_150');
      await page.keyboard.press('Control+k');
      await field.fill('package_299');
      await page.keyboard.press('Enter');
      await seen('package_299');
      assert.equal(await own.inputValue(), '');
      await own.fill('package_150');
      await page.evaluate(() => (location.hash = '#package-package_298'));
      await seen('package_298');
      assert.equal(await page.locator('.packages li:visible').count(), made.length);
      assert.equal(loads, 1);
      assert.deepEqual(wrong, []);
      await close();
    });

    test('nothing moves while a page loads', async t => {
      if (name !== 'chromium') return t.skip('only Chromium measures it');
      for (const path of ['', 'guide/state', 'reference/Button', 'spec/types']) {
        for (const width of [390, 1280]) {
          const { page, close } = await open(path, { viewport: { width, height: 800 } });
          await page.waitForTimeout(500);
          const shift = await page.evaluate(() => new Promise(done => {
            let sum = 0;
            new PerformanceObserver(list => list.getEntries().forEach(e => (sum += e.value))).observe({ type: 'layout-shift', buffered: true });
            setTimeout(() => done(sum), 100);
          }));
          assert.ok(shift < 0.005, `${path} at ${width}px moves by ${shift}`);
          await close();
        }
      }
    });

    test('everything can be read without a script', async () => {
      for (const path of ['', 'guide/state', 'reference/Button']) {
        const { page, close } = await open(path, { javaScriptEnabled: false, viewport: { width: 390, height: 800 } });
        assert.ok(await page.locator('h1').isVisible());
        const hidden = await page.locator('article p, article pre, article h2, .landing main p').evaluateAll(list => list.filter(e => !e.checkVisibility()).length).catch(() => 0);
        assert.equal(hidden, 0);
        await close();
      }
    });

    test('the search finds things by what they are for', async () => {
      const { page, wrong, close } = await open('guide/state');
      await page.keyboard.press('/');
      const field = page.getByRole('combobox', { name: 'Search' });
      await field.waitFor();
      const first = async words => {
        await field.fill(words);
        await page.locator('#the-found li').first().waitFor();
        return page.locator('#the-found li a').first().evaluate(a => a.href);
      };
      assert.match(await first('button'), /reference\/Button$/);
      assert.match(await first('type.mismatch'), /messages\/type\.mismatch$/);
      assert.match(await first('layout'), /layout/i);
      assert.match(await first('useState'), /from-react|state/);
      await field.fill('zzzzqqq');
      await page.getByText('Nothing has all of these words.').waitFor();
      await field.fill('date');
      await page.keyboard.press('ArrowDown');
      assert.equal(await page.locator('#the-found li[aria-selected=true]').evaluate(li => [...li.parentNode.children].indexOf(li)), 1);
      const target = await page.locator('#the-found li').nth(1).locator('a').evaluate(a => a.href);
      await page.keyboard.press('Enter');
      await page.waitForURL(target);
      assert.deepEqual(wrong, []);
      await close();
    });

    test('light and dark can be chosen, and the choice stays', async () => {
      const { page, close } = await open('', { colorScheme: 'light' });
      const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor + getComputedStyle(document.documentElement).backgroundColor);
      const light = await background();
      await page.getByRole('button', { name: 'Dark' }).click();
      const dark = await background();
      assert.notEqual(dark, light);
      await page.goto(`${site.address}guide/state`);
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');
      await page.getByRole('button', { name: 'Light' }).click();
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), '');
      await close();
    });

    test('the pages are at hand on a phone', async () => {
      const { page, close } = await open('guide/state', { viewport: { width: 390, height: 800 } });
      const link = page.getByRole('link', { name: 'Components' });
      assert.equal(await link.isVisible(), false);
      await page.getByRole('button', { name: 'All pages' }).click();
      await link.waitFor();
      await page.keyboard.press('Escape');
      assert.equal(await link.isVisible(), false);
      await close();
    });

    test('a phone shows the heading at once, and what can be pressed is large enough for a finger', async () => {
      for (const path of PAGES) {
        const { page, close } = await open(path, { viewport: { width: 390, height: 800 } });
        const top = await page.locator('h1').evaluate(h => h.getBoundingClientRect().top);
        assert.ok(top <= 130, `${path}: the heading begins after ${top}px`);
        const small = await page.locator('.go,.top a,.top button,.foot a,.pages a,summary').evaluateAll(list => list.filter(e => e.checkVisibility() && e.getBoundingClientRect().height < 44).map(e => e.outerHTML.slice(0, 100)));
        assert.deepEqual(small, [], path);
        await close();
      }
    });

    test('programs of the guide fit on a phone', async () => {
      const { page, close } = await open('guide/lists', { viewport: { width: 390, height: 800 } });
      const wide = await page.locator('pre').evaluateAll(list => list.filter(e => e.scrollWidth > e.clientWidth).map(e => e.textContent.slice(0, 60)));
      assert.deepEqual(wide, []);
      await close();
    });

    test('the menu of a phone leads to every part', async () => {
      const { page, close } = await open('', { viewport: { width: 390, height: 800 }, javaScriptEnabled: false });
      const link = page.getByRole('navigation', { name: 'Mosaic' }).getByRole('link', { name: 'Reference' });
      assert.equal(await link.isVisible(), false);
      await page.getByRole('button', { name: 'Menu' }).click();
      await link.click();
      await page.waitForURL(/reference\/$/);
      await close();
    });

    test('a group of the reference opens', async () => {
      const { page, close } = await open('reference/', { viewport: { width: 390, height: 800 } });
      const link = page.locator('.groups').getByRole('link', { name: /^IconButton/ });
      assert.equal(await link.isVisible(), false);
      await page.locator('.groups summary', { hasText: 'Buttons' }).click();
      await link.waitFor();
      await close();
    });

    test('a key press leads past the bar', async t => {
      if (name === 'webkit') return t.skip('Safari reaches links with Option and Tab');
      const { page, close } = await open('guide/state');
      await page.keyboard.press('Tab');
      assert.equal(await page.evaluate(() => document.activeElement.className), 'skip');
      await page.keyboard.press('Enter');
      assert.equal(new URL(page.url()).hash, '#the-text');
      await close();
    });
  });
}
