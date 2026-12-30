// `node left_out.mjs <folder> <place>...`: looks at pages whose first screen leaves out what depends on the time. A line of JSON for each place in a wide and a small window: the texts that
// are seen before the script runs, how many elements that are seen then have another place, size or text after it (the height of what scrolls can change), how many the script has kept and how many there
// were, the texts at the end that weren't seen before, whether something is still hidden, and what the console says.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder, ...places] = process.argv.slice(2), { address, close } = await serve(folder), browser = await chromium.launch();
/** Notes everything that is seen. */
const look = () => {
  const ownText = el => [...el.childNodes].filter(n => n.nodeType === 3).map(n => n.data).join('').trim();
  return new Map([...document.querySelectorAll('body *:not(script)')].filter(el => el.checkVisibility({ visibilityProperty: true })).map(el => {
    const { x, y, width, height } = el.getBoundingClientRect(), scrolls = el.matches('.scroll, .Sy, .Sy > *');
    // Browsers lay out in 64ths of a pixel.
    return [el, [ownText(el), ...[x, y, width, scrolls ? 0 : height].map(n => Math.round(n * 64))]];
  }));
};
for (const place of places) for (const [width, height] of [[1280, 800], [360, 640]]) {
  const context = await browser.newContext({ viewport: { width, height }, locale: 'en-US' });
  const { page, problems } = await open(context, address);
  let go;
  const held = new Promise(done => { go = done });
  await page.route('**/app.js', async route => { await held; await route.continue() });
  await page.goto(address + place, { waitUntil: 'commit' });
  await page.waitForFunction(() => document.body && document.styleSheets.length && document.readyState !== 'loading');
  await page.evaluate(`window.look = ${look}; window.first = look(); window.all = [...document.querySelectorAll('body *:not(script)')]`);
  go();
  await page.waitForLoadState('load');
  const found = await page.evaluate(() => {
    const last = look(), texts = seen => [...seen.values()].map(([text]) => text).filter(text => text), before = texts(first);
    return [
      before,
      [...first].filter(([el, was]) => JSON.stringify(was) !== JSON.stringify(last.get(el))).length,
      all.filter(el => el.isConnected).length,
      all.length,
      texts(last).filter(text => !before.includes(text)),
      // What measures texts is never shown.
      [...document.querySelectorAll('body *')].some(el => getComputedStyle(el).visibility === 'hidden' && !el.closest('[aria-hidden=true][style*="contain: layout style"]')),
    ];
  });
  console.log(JSON.stringify([place, width, ...found, problems.map(text => text.split('\n')[0])]));
  await context.close();
}
await browser.close();
close();
