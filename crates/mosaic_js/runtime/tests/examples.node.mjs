// The programs in examples/: do they work, and do they use the classes and rules of docs/design/css-mapping.md?
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { example } from '../build.mjs';
import { same, test } from './check.js';

const here = dirname(fileURLToPath(import.meta.url)), read = file => readFileSync(join(here, file), 'utf8').replace(/\/\*[^]*?\*\//g, '');
const reset = read('../reset.css'), sheet = /## Stylesheet\n+```css\n(.*?)```/s.exec(read('../../../../docs/design/css-mapping.md'))[1];
const rules = css => [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selectors, body]) => [selectors.trim().split(/,\s*(?![^()]*\))/), body.trim()]);
/** The elements of the page: their classes, texts and boxes. */
const boxes = () => [...document.body.querySelectorAll('*')].filter(el => !el.closest('script') && !(el instanceof SVGElement && el.localName !== 'svg')).map(el => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return [el.localName, el.getAttribute('class'), x, y, width, height].join(' ');
});

/** Opens an example, does `steps`, and looks at the page after each, in a wide and a narrow window. */
const check = async (name, ...steps) => {
  const files = await example(name, false), [, layer] = /@layer \{\n(.*?)\n\}/s.exec(read(`../examples/${name}/app.css`));
  // Each rule is one of the two sheets, with only the selectors that are needed, and in the same order.
  const all = rules(reset + sheet), found = rules(layer).map(([selectors, body]) => all.findIndex(([s, b], i) => b === body && selectors.every(x => s.includes(x))));
  same(rules(layer).filter((_, i) => found[i] < 0), []), same(found, [...new Set(found)].sort((a, b) => a - b));
  const browser = await createRequire(import.meta.url)('playwright').chromium.launch();
  try {
    const page = await browser.newPage(), errors = [];
    page.on('pageerror', e => errors.push(e.stack));
    await page.route('**', route => {
      const file = new URL(route.request().url()).pathname.slice(1) || 'index.html';
      return route.fulfill({ body: files[file] ?? '', contentType: file.endsWith('.js') ? 'text/javascript' : 'text/html' });
    });
    await page.emulateMedia({ reducedMotion: 'reduce' }), await page.goto('http://example.test/');
    const known = new Set([...(files['index.html'] + sheet).matchAll(/\.([a-zA-Z]\w*)/g)].map(m => m[1]));
    for (const step of [() => {}, ...steps]) {
      await step(page), await page.waitForTimeout(300);
      for (const width of [1000, 330]) {
        await page.setViewportSize({ width, height: 420 }), await page.waitForTimeout(50);
        const [style, own] = [page.locator('style'), await page.evaluate(boxes)], text = await style.textContent();
        await style.evaluate((el, text) => { el.textContent = text }, text.replace(layer, () => reset + sheet));
        same(own, await page.evaluate(boxes)), await style.evaluate((el, text) => { el.textContent = text }, text);
        same(own.flatMap(b => b.split(' ').slice(1, -4)).filter(c => c && !known.has(c)), []);
      }
    }
    same(errors, []);
  } finally {
    await browser.close();
  }
};
const texts = (page, selector) => page.locator(selector).allTextContents();

test('hello', () => check('hello', async page => same(await texts(page, 'body p'), ['Hello, world'])));
test('counter', () => check('counter', async page => {
  same(await page.locator('button').first().isDisabled(), true), await page.click('text=More'), await page.click('text=More'), await page.click('text=Less');
  same([await texts(page, 'p'), await page.locator('button').first().isDisabled()], [['1'], false]);
}));
test('rows', () => check('rows', async page => {
  await page.click('#run'), await page.click('#swaprows'), same((await texts(page, '#tbody p')).filter((_, i) => i < 3 || i > 997), ['1', '999', '3', '2', '1000']);
  await page.click('#tbody > :nth-child(3) > :nth-child(3)'), await page.click('#tbody > :nth-child(3) > :nth-child(2)');
  same([(await texts(page, '#tbody p')).slice(0, 4), await page.locator('[aria-selected=true] p').allTextContents()], [['1', '999', '4', '5'], ['4']]);
  // What `for` makes says that it fills the width, which makes no difference in a column that stretches: the class isn't needed.
  const before = await page.evaluate(boxes);
  await page.evaluate(() => document.querySelectorAll('.a, #tbody').forEach(el => el.classList.add('fx'))), same((await page.evaluate(boxes)).map(b => b.replace(/ (Y a|C) fx/, ' $1')), before);
  await page.click('#clear'), await page.click('#run'), await page.click('#add'), await page.click('#update'), same((await texts(page, '#tbody > :nth-child(11) > button')).join('').endsWith(' !!!'), true);
}));
test('to-do', () => check('todo', async page => {
  same(await page.locator('h1 + p').allTextContents(), ['0 left']), await page.keyboard.type('Buy milk'), await page.keyboard.press('Enter');
  await page.keyboard.type('Call Ana about the things that she said she would bring along with her on Sunday'), await page.click('text=Add'), await page.click('[role=checkbox] >> nth=0');
  same([await texts(page, 'h1 + p'), (await texts(page, 'li')).map(t => t.slice(0, 8))], [['1 left'], ['Buy milk', 'Call Ana']]);
}, async page => {
  await page.click('li >> nth=1 >> button >> nth=1'), await page.keyboard.type('!');
}, async page => {
  await page.keyboard.press('Enter'), same((await texts(page, 'li'))[1].endsWith('Sunday!'), true);
}, async page => {
  await page.click('text=Clear done'), same(await texts(page, '[role=status]'), ['Cleared 1 done']);
}, async page => {
  await page.click('text=Open'), await page.click('text=Done'), same(await texts(page, 'h3'), ['Nothing here']);
}, async page => {
  await page.reload(), same([await texts(page, 'h1 + p'), await texts(page, 'li')], [['1 left'], ['Call Ana about the things that she said she would bring along with her on Sunday!']]);
}));
