// What the drawings of a program show: `node pixels.mjs <folder> <width>x<height> <webgl or none> [names of buttons]`. After the start and after each press, a line of JSON
// for all of them, in their order: `[[left, top, width, height, "red, green, blue and alpha of each pixel in base 64"], …]`, and at the end one with what the console said.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder, size, gl, ...buttons] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
const { address, close } = await serve(folder), browser = await chromium.launch(), { page, problems } = await open(browser, address, { viewport: { width, height } });
if (gl === 'none') {
  await page.addInitScript(() => {
    const { getContext } = HTMLCanvasElement.prototype;
    HTMLCanvasElement.prototype.getContext = function (kind, ...rest) { return kind === 'webgl2' ? null : getContext.call(this, kind, ...rest) };
  });
}
const show = async () => {
  await page.waitForTimeout(300);
  console.log(JSON.stringify(await page.evaluate(() => [...document.querySelectorAll('canvas')].map(el => {
    const { x, y } = el.getBoundingClientRect(), { data } = el.getContext('2d').getImageData(0, 0, el.width, el.height);
    let text = '';
    for (const byte of data) text += String.fromCharCode(byte);
    return [x, y, el.width, el.height, btoa(text)];
  }))));
};
await page.goto(address + '/');
await show();
for (const name of buttons) {
  await page.getByRole('button', { name }).click();
  await show();
}
console.log(JSON.stringify(problems));
await browser.close();
close();
