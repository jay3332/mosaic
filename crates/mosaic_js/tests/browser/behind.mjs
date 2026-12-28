// Whether an effect that changes nothing shows what is behind it: `node behind.mjs <folder> <width>x<height> [scale] [names of buttons]`. `wheel` scrolls under
// the last canvas, `types Label: text` writes into a field, `selects Label` selects all in one, `selects "text"` selects a text of the page, and `moves Name` presses a button and tells in how many of 8 looks the canvas has changed. After the start and after each other step, a line of JSON:
// `[pixels that are off by more than 24, greatest difference, all pixels]`, between the last canvas of the page and the page without it. With
// `PICTURES=<folder>` both are written there.
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder, size, scale = '1', ...buttons] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
const { address, close } = await serve(folder), browser = await chromium.launch();
const { page, problems } = await open(browser, address, { viewport: { width, height }, deviceScaleFactor: +scale });
// Another server, which allows every page to read its pictures.
await page.route('https://pictures.test/**', route => route.fulfill({
  contentType: 'image/svg+xml', headers: { 'access-control-allow-origin': '*' },
  body: '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path fill="#c02060" d="M0 0h40v40H0z"/><path fill="#ffe080" d="M0 0h20v20H0z"/></svg>',
}));
let count = 0;
const read = () => page.evaluate(() => [...document.querySelectorAll('canvas')].at(-1).toDataURL());
const compare = async () => {
  // Until nothing changes any more.
  let shown, last;
  do last = shown, await page.waitForTimeout(200), shown = await read(); while (shown !== last);
  const clip = await page.evaluate(() => {
    const el = [...document.querySelectorAll('canvas')].at(-1), { x, y, width, height } = el.getBoundingClientRect();
    el.style.visibility = 'hidden';
    return { x, y, width, height };
  });
  const without = 'data:image/png;base64,' + (await page.screenshot({ clip })).toString('base64');
  if (process.env.PICTURES) [[shown, 'effect'], [without, 'page']].forEach(([url, name]) => writeFileSync(join(process.env.PICTURES, `${name}${count}.png`), Buffer.from(url.split(',')[1], 'base64')));
  count++;
  console.log(JSON.stringify(await page.evaluate(async urls => {
    const [a, b] = await Promise.all(urls.map(async url => {
      const image = new Image;
      image.src = url;
      await image.decode();
      const c = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height }).getContext('2d');
      c.drawImage(image, 0, 0);
      return c.getImageData(0, 0, image.width, image.height);
    }));
    if (a.width !== b.width || a.height !== b.height) return ['other sizes', a.width, a.height, b.width, b.height];
    let off = 0, worst = 0;
    for (let i = 0; i < a.data.length; i += 4) {
      const by = Math.max(...[0, 1, 2, 3].map(k => Math.abs(a.data[i + k] - b.data[i + k])));
      if (by > 24) off++;
      worst = Math.max(worst, by);
    }
    return [off, worst, a.data.length / 4];
  }, [shown, without])));
  await page.evaluate(() => { [...document.querySelectorAll('canvas')].at(-1).style.visibility = '' });
};
await page.goto(address + '/');
await compare();
for (const name of buttons) {
  if (name === 'wheel') {
    const { x, y } = await page.evaluate(() => { const { x, y } = [...document.querySelectorAll('canvas')].at(-1).getBoundingClientRect(); return { x, y } });
    await page.mouse.move(x + 20, y + 20);
    // `wheel` doesn't wait until something scrolls, which can take longer on a busy computer than `compare` looks for a change.
    await page.evaluate(() => { window.scrolled = new Promise(done => addEventListener('scroll', done, { capture: true, once: true })).then(() => true) });
    await page.mouse.wheel(0, 130);
    await page.evaluate(() => window.scrolled);
  } else if (name.startsWith('types ')) {
    const [, label, text] = /^types (.*?): (.*)$/.exec(name);
    await page.getByLabel(label).focus(), await page.keyboard.press('End'), await page.keyboard.type(text);
  } else if (name.startsWith('selects "')) {
    await page.evaluate(text => {
      const all = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      while (all.nextNode()) {
        const at = all.currentNode.data.indexOf(text);
        if (at >= 0) return getSelection().setBaseAndExtent(all.currentNode, at, all.currentNode, at + text.length);
      }
      throw Error(`no ${text}`);
    }, name.slice(9, -1));
  } else if (name.startsWith('selects ')) await page.getByLabel(name.slice(8)).selectText();
  else await page.getByRole('button', { name: name.replace('moves ', '') }).click();
  if (!name.startsWith('moves ')) {
    await compare();
    continue;
  }
  let changes = 0, last = await read();
  for (let i = 0; i < 8; i++) {
    await page.waitForTimeout(60);
    const now = await read();
    changes += now !== last, last = now;
  }
  console.log(changes);
}
console.log(JSON.stringify(problems));
await browser.close();
close();
