// From the key to the picture, in a package of 47 files: a digit of a color is typed, and the pixel that has this color is watched. In ms.
import { loadavg } from 'node:os';
import { join } from 'node:path';
import { begin, large, line, out, preview } from './editor.mjs';

const count = Number(process.argv[2] ?? 25);
const pause = Number(process.argv[3] ?? 400);
const { browser, page } = await begin(large(), 'shown.mos');
await line(page, 5);
const panel = await preview(page);
await page.waitForTimeout(3000);
await page.keyboard.press('End');
await page.keyboard.press('ArrowLeft');

await panel.evaluate(() => {
  globalThis.seen = [];
  const pixel = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  let last;
  (function look() {
    pixel.drawImage(document.querySelector('#window canvas'), 10, 10, 1, 1, 0, 0, 1, 1);
    const now = pixel.getImageData(0, 0, 1, 1).data.join();
    if (last && now !== last) seen.push(Date.now());
    last = now;
    requestAnimationFrame(look);
  })();
});
await page.evaluate(() => {
  globalThis.keys = [];
  addEventListener('keydown', event => /^\d$/.test(event.key) && keys.push(Date.now()), true);
});

const all = [], asked = [], shown = [], painted = [];
for (let i = 0; i < count; i++) {
  await page.keyboard.press('Shift+ArrowLeft');
  await page.waitForTimeout(pause);
  await panel.evaluate(() => { seen.length = 0; times.length = 0; });
  await page.keyboard.type(i % 2 ? '2' : '9');
  await panel.waitForFunction(() => seen.length, null, { timeout: 10000 });
  const key = await page.evaluate(() => keys.at(-1));
  const [picture, times] = await panel.evaluate(() => [seen[0], globalThis.times]);
  const [question, answer] = ['asked', 'shown'].map(what => times.find(([name]) => name === what)[1]);
  all.push(picture - key);
  asked.push(question - key);
  shown.push(answer - question);
  painted.push(picture - answer);
}
const middle = list => list.sort((a, b) => a - b)[list.length >> 1];
console.log(`${count} keys, load ${loadavg()[0].toFixed(0)}: median ${middle(all)}, best ${all[0]}, worst ${all.at(-1)}`);
console.log(`medians: until the module is asked ${middle(asked)}, show ${middle(shown)}, painted ${middle(painted)}`);
await page.screenshot({ path: join(out, 'key.png') });
await browser.close();
