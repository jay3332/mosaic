// How long a key takes until its letter is on the screen, in the real page: `NODE_PATH=<folder with playwright> node typing.mjs [lines…]`.
//
// The time begins when the browser gets the key, and ends when the frame with the letter is painted. Browsers paint 60 times in a second, so half of 16.7 ms
// of it is waiting for the next frame. `busy` is how long the thread of the page has worked for each key, all together, which doesn't grow when other
// programs use the computer too.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { serve } from './serve.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const sizes = process.argv.slice(2).map(Number);
const lines = ['todo', 'settings', 'sketch', 'dashboard', 'chat', 'album'].map(name => readFileSync(new URL(`../examples/${name}.mos`, import.meta.url), 'utf8')).join('').repeat(30).split('\n');
const server = await serve(), browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
await page.goto(server.address);
await page.waitForFunction(() => /problem/.test(document.getElementById('problems-text')?.textContent ?? ''));
await page.evaluate(() => {
  const all = /** @type {any} */ (globalThis).times = /** @type {number[]} */ ([]);
  addEventListener('keydown', ({ timeStamp }) => requestAnimationFrame(() => {
    const { port1, port2 } = new MessageChannel;
    port1.onmessage = () => all.push(performance.now() - timeStamp);
    port2.postMessage(0);
  }), true);
});
const client = await page.context().newCDPSession(page);
await client.send('Performance.enable', { timeDomain: 'threadTicks' });
/** Milliseconds that the thread has worked. */
const busy = async () => (await client.send('Performance.getMetrics')).metrics.find(({ name }) => name === 'TaskDuration').value * 1000;
/** @param {number[]} values */
const say = values => {
  const all = values.sort((a, b) => a - b), at = (/** @type {number} */ part) => all[Math.min(Math.floor(all.length * part), all.length - 1)].toFixed(1).padStart(5);
  return `best ${at(0)}  median ${at(.5)}  95 % ${at(.95)}`;
};
for (const size of sizes.length ? sizes : [200, 2000]) {
  const text = lines.slice(0, size).join('\n');
  await page.evaluate(text => {
    const area = /** @type {HTMLTextAreaElement} */ (document.getElementById('text'));
    area.focus();
    area.setRangeText(text, 0, area.value.length, 'start');
    area.dispatchEvent(new InputEvent('input', { inputType: 'insertFromPaste', bubbles: true }));
    const middle = text.split('\n').slice(0, text.split('\n').length >> 1).join('\n').length;
    area.setSelectionRange(middle, middle);
  }, text);
  await page.waitForTimeout(1500);
  for (const [name, keys] of /** @type {const} */ ([['letters', 'abcdefghijklmnopqrstuvwxyz abcdefghijklmnopqrstuvwxyz'.split('')], ['Enter', Array(20).fill('Enter')]])) {
    await page.evaluate(() => /** @type {any} */ (globalThis).times.length = 0);
    const before = await busy();
    for (const key of keys) {
      await page.keyboard.press(key === ' ' ? 'Space' : key);
      await page.waitForTimeout(60);
    }
    const work = (await busy() - before) / keys.length, times = await page.evaluate(() => /** @type {any} */ (globalThis).times);
    console.log(`${String(size).padStart(5)} lines, ${name.padEnd(7)}  key to paint: ${say(times)} ms   busy: ${work.toFixed(1).padStart(5)} ms`);
  }
}
await browser.close();
server.close();
