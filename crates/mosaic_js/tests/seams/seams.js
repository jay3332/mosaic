// Opens the app in the folder in which this runs, and checks the rules of the program that the argument names.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url.slice(1), file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});
const same = assert.deepStrictEqual, light = 'rgb(254, 254, 254)', dark = 'rgb(34, 34, 34)';

const checks = {
  async themes(page) {
    const color = (id, name = 'backgroundColor', pseudo) => page.evaluate(([id, name, pseudo]) => {
      const el = document.getElementById(id);
      return el && getComputedStyle(pseudo ? el.closest('dialog') : el, pseudo)[name];
    }, [id, name, pseudo]);
    const press = name => page.getByRole('button', { name }).click(), shown = id => page.waitForFunction(id => document.getElementById(id)?.checkVisibility(), id);
    // The system's choice between light and dark is for the page and not for a part that has a theme.
    for (const scheme of ['light', 'dark']) {
      await page.emulateMedia({ colorScheme: scheme });
      const out = await color('out');
      assert(![light, dark].includes(out), out);
      for (const [surface, text, scrim] of [[light, 'rgb(17, 17, 17)', 'rgb(0, 51, 0)'], [dark, 'rgb(238, 238, 238)', 'rgb(51, 0, 0)']]) {
        same([await color('in'), await color('called'), await color('out')], [surface, dark, out]);
        await page.hover('#hinted'), await shown('hint'), same(await color('hint'), surface);
        await press('Menu'), await shown('menu'), same([await color('menu'), await color('words', 'color')], [surface, text]);
        await page.keyboard.press('Escape'), await page.waitForFunction(() => !document.getElementById('menu'));
        await press('Ask'), await shown('dialog'), same(await color('dialog'), surface);
        same(await page.evaluate(wanted => {
          const dialog = document.getElementById('dialog').closest('dialog');
          return [dialog, ...document.querySelectorAll('body *')].some(el => ['::backdrop', '::before', undefined].some(part => getComputedStyle(el, part).backgroundColor === wanted));
        }, scrim), true, scrim);
        await page.keyboard.press('Escape'), await page.waitForFunction(() => !document.getElementById('dialog'));
        await press('Night'), await page.waitForFunction(([id, old]) => getComputedStyle(document.getElementById(id)).backgroundColor !== old, ['in', surface]);
      }
    }
  },
  async sizes(page, printed) {
    const press = name => page.getByRole('button', { name }).click(), found = text => page.waitForFunction(text => document.getElementById('found').textContent === text, text);
    await found('w100 h50'), printed.length = 0;
    await press('Wider'), await found('w120 h50'), same(printed.splice(0), ['wide 120']);
    await press('Higher'), await found('w120 h60'), same(printed.splice(0), ['high 60']);
    await press('Other'), await found('w120 h65'), same(printed.splice(0), ['high 65']);
    await press('Wider'), await found('w140 h65'), same(printed.splice(0), ['wide 140']);
    await press('Higher'), await found('w140 h75'), same(printed.splice(0), ['high 75']);
    await press('Other'), await found('w140 h70'), same(printed.splice(0), ['high 70']);
  },
  async ids(page) {
    const press = name => page.getByRole('button', { name }).click(), focused = text => page.waitForFunction(text => document.activeElement.textContent === text, text);
    await press('Go'), await focused('narrow');
    await press('Other'), await press('Go'), await focused('wide');
  },
  async rings(page) {
    const ring = () => page.evaluate(() => getComputedStyle(document.activeElement).outlineColor), seen = [];
    for (let i = 0; i < 3; i++) await page.keyboard.press('Tab'), seen.push(await ring());
    same(seen, ['rgb(255, 0, 0)', 'rgba(0, 0, 0, 0)', 'rgba(0, 0, 0, 0)']);
  },
  async covers(page) {
    // What a press would find is what is painted last.
    const found = await page.evaluate(() => [...document.querySelectorAll('[aria-label=over], #last')].map(el => {
      const box = el.getBoundingClientRect();
      return document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2) === el;
    }));
    same(found, Array(7).fill(true));
  },
  async pictures(page) {
    const press = name => page.getByRole('button', { name }).click(), lines = () => page.evaluate(() => ['usual', 'own'].map(id => {
      const icon = document.getElementById(id);
      return parseFloat(getComputedStyle(icon.querySelector('path') ?? icon).strokeWidth);
    }));
    // The element that paints it is as large as the grid.
    const isPainted = () => page.evaluate(() => {
      const tiles = document.getElementById('tiles'), size = el => { const { width, height } = el.getBoundingClientRect(); return [width, height]; };
      return [tiles, ...tiles.querySelectorAll('*')].some(el => [undefined, '::before'].some(part => {
        const { backgroundImage, display } = getComputedStyle(el, part);
        return /radial/.test(backgroundImage) && display !== 'none' && size(el).join() === size(tiles).join() && size(el)[0] >= 200 && size(el)[1] >= 20;
      }));
    });
    for (const count of [1, 0]) {
      await page.waitForFunction(count => document.querySelectorAll('[aria-label^=tile]').length === count, count);
      same([count, await isPainted()], [count, true]), await press('Rows');
    }
    same(await lines(), [2, 3]);
    await press('Bold'), await page.waitForTimeout(100), same(await lines(), [5, 5]);
    await press('Bold'), await page.waitForTimeout(100), same(await lines(), [2, 3]);
  },
  async fingers(page) {
    const input = await page.context().newCDPSession(page), top = () => page.evaluate(() => document.querySelector('.Sy').scrollTop), moved = () => page.evaluate(() => document.getElementById('moved')?.textContent);
    const swipe = async (id, by) => {
      const box = await page.locator('#' + id).boundingBox(), at = y => [{ x: box.x + 20, y: box.y + 70 + y }], send = (type, touchPoints) => input.send('Input.dispatchTouchEvent', { type, touchPoints });
      await send('touchStart', at(0));
      for (let i = 1; i <= 10; i++) await send('touchMove', at(by * i / 10)), await page.waitForTimeout(16);
      await send('touchEnd', []), await page.waitForTimeout(200);
    };
    await swipe('own', -60), same(await top(), 0), assert.match(await moved(), /^moved -\d+(\.\d+)?px 0px$/);
    await swipe('given', -60), same(await top(), 0), assert.match(await moved(), /^moved -\d+(\.\d+)?px -\d+(\.\d+)?px$/);
    same(await page.evaluate(() => document.getElementById('say-polite').offsetHeight), 1);
    await swipe('rest', -60), assert(await top() > 20, 'a finger scrolls the rest');
  },
  async keys(page) {
    const top = () => page.evaluate(() => Math.round(document.querySelector('.Sy,[style*=overflow]')?.scrollTop ?? -1)), focus = () => page.evaluate(() => document.activeElement.id);
    // No button of the app is the first one: the root of `Field` can't have the focus, and what is in it can.
    await page.waitForFunction(() => document.activeElement.id === 'first');
    // What is `inert` is left out.
    await page.keyboard.press('Tab'), await page.keyboard.press('Tab'), same(await focus(), 'around');
    same(await top(), 0), await page.keyboard.press('ArrowDown');
    await page.waitForFunction(() => [...document.querySelectorAll('*')].some(el => Math.round(el.scrollTop) === 40));
    // The handler uses this one.
    await page.keyboard.press('End'), await page.waitForFunction(() => /used 10/.test(document.getElementById('asleep').textContent));
    same(await top(), 40);
    await page.evaluate(() => document.getElementById('asleep').getBoundingClientRect()).then(() => page.mouse.click(10, 70));
    same(await page.evaluate(() => document.getElementById('asleep').textContent), 'used 10');
  },
  async links(page) {
    const written = /<a[^>]*href="?([^" >]*)/g, html = fs.readFileSync('index.html', 'utf8');
    for (const [, href] of html.matchAll(written)) assert(/^(https:|mailto:|\/(?!\/))/.test(href), href);
    const all = await page.evaluate(() => [...document.querySelectorAll('[href]')].filter(el => el.localName !== 'link').map(el => el.getAttribute('href').trim()));
    same(all.sort(), ['/notes', 'https://a.example/', 'mailto:a@b.example']);
  },
};

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const browser = await chromium.launch(), errors = [], printed = [], page = await browser.newPage({ viewport: { width: 400, height: 600 } });
  page.on('pageerror', error => errors.push(error.stack)), page.on('console', message => printed.push(message.text()));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await checks[process.argv[2]](page, printed);
  same(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
