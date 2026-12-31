// Pictures of a program: `node looks.mjs <folder> <width>x<height> [steps]`. A step is the name of a button to click, `key <name of a key>`,
// `dark on` or `dark off`, or `wait <ms>`.
// Time stands still but for `wait`: what moves is stopped where it is, and put to where it is then. After the start and after each step, a line of JSON with
// the picture as PNG in base 64, and at the end one with what the console said.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder, size, ...steps] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
const { address, close } = await serve(folder), browser = await chromium.launch(), { page, problems } = await open(browser, address, { viewport: { width, height } });

/** Moves what moves on by so many ms. What has begun since the last time starts now. */
const go = ms => page.evaluate(async ms => {
  const frame = () => new Promise(requestAnimationFrame), times = window.times ??= new Map;
  // A click is answered in a frame, and what it changes begins to move in the one after that.
  await frame(), await frame();
  for (const a of document.getAnimations()) {
    if (!times.has(a)) a.pause(), a.currentTime = 0, times.set(a, 0);
    const now = times.get(a) + ms;
    times.set(a, now);
    if (now >= a.effect.getComputedTiming().endTime) a.finish(), times.delete(a);
    else a.currentTime = now;
  }
  await frame(), await frame();
}, ms);
const show = async () => console.log(JSON.stringify((await page.screenshot({ caret: 'hide' })).toString('base64')));

await page.goto(address + '/');
await go(0);
await show();
for (const step of steps) {
  const [verb, what] = step.split(' ');
  if (verb === 'wait') await go(+what);
  else if (verb === 'dark') await page.emulateMedia({ colorScheme: what === 'on' ? 'dark' : 'light' }), await go(0);
  else {
    if (verb === 'key') await page.keyboard.press(what);
    else await page.getByRole('button', { name: step, exact: true }).click();
    await go(0);
  }
  await show();
}
console.log(JSON.stringify(problems));
await browser.close();
close();
