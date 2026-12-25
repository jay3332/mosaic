// `node first.mjs <folder> <place>...`: looks at pages that have their first screen as HTML. A line of JSON for each place and each kind of visitor: whether
// the page shows the same before the script runs as after it, how many of its elements the script kept and how many it has at the end, what the console says,
// and the title before the script, with the one after it if that is another one.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder, ...places] = process.argv.slice(2), { address, close } = await serve(folder), browser = await chromium.launch();
/** Everything that is seen: texts, and where all elements are. */
const look = page => page.evaluate(() => JSON.stringify([...document.querySelectorAll('body *:not(script)')].map(el => {
  const { x, y, width, height } = el.getBoundingClientRect(), own = [...el.childNodes].filter(n => n.nodeType === 3).map(n => n.data).join('');
  return [el.localName, own, ...[x, y, width, height].map(Math.round), getComputedStyle(el).color, getComputedStyle(el).backgroundColor];
})));
const visitors = {
  usual: {},
  dark: { colorScheme: 'dark' },
  german: { locale: 'de-DE' },
  small: { viewport: { width: 400, height: 700 } },
};
for (const place of places) for (const [visitor, options] of Object.entries(visitors)) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US', ...options });
  const { page, problems } = await open(context, address);
  // Holds the script back until the page was looked at.
  let go;
  const held = new Promise(done => { go = done });
  await page.route('**/app.js', async route => { await held; await route.continue() });
  await page.goto(address + place, { waitUntil: 'commit' });
  await page.waitForFunction(() => document.body && document.styleSheets.length && document.readyState !== 'loading');
  const before = await look(page), title = await page.title(), hasScript = await page.evaluate(() => !!document.querySelector('script[src]'));
  await page.evaluate(() => { window.first = new Set(document.querySelectorAll('body *')) });
  go();
  if (hasScript) await page.waitForLoadState('load');
  const kept = await page.evaluate(() => {
    const all = [...document.querySelectorAll('body *')];
    return [all.filter(el => window.first.has(el)).length, all.length];
  });
  const last = await page.title();
  console.log(JSON.stringify([place, visitor, before === '[]' ? 'empty' : before === await look(page) ? 'same' : 'different', ...kept, problems.map(text => text.split('\n')[0]), title, ...last === title ? [] : [last]]));
  await context.close();
}
await browser.close();
close();
