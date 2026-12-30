// Pictures of a program with scenes: `node scenes.mjs <folder> <width>x<height> <card or soft> [steps]`. With `soft`, the browser has no WebGL.
// A step is `press <x> <y>`, `drag <x> <y> <by x> <by y>`, `finger` with the same and only in Chromium, `hover <x> <y>`, `wheel <x> <y> <by>`, `key <name of a key>`, `wait <ms>`, `cursor <what the mouse has to
// look like now>`, or the name of a button to click.
// Time stands still but for `wait`, and 1 ms after each other step. After the start and after each step, a line of JSON with the picture as PNG in base 64, and at
// the end one with what the console said.
import { launch } from './driver.mjs';
import { open, serve } from './run.mjs';

const [folder, size, by, ...steps] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
const early = `
  let now = 1000, last = 0;
  const frames = new Map, ownFrame = window.requestAnimationFrame.bind(window);
  performance.now = () => now;
  window.requestAnimationFrame = f => (frames.set(++last, f), last);
  window.cancelAnimationFrame = id => frames.delete(id);
  window.goOn = async ms => {
    now += ms;
    // Browsers tell of sizes and of what is in sight after a frame of their own, which takes long on a busy machine.
    for (let i = 0; i < 6; i++) {
      await new Promise(done => ownFrame(() => setTimeout(done, 5)));
      if (!i) dispatchEvent(new Event('resize'));
      const all = [...frames.values()];
      frames.clear();
      all.forEach(f => f(now));
    }
  };
  ${by === 'soft' ? "const get = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (kind, ...more) { return kind === 'webgl2' ? null : get.call(this, kind, ...more) };" : ''}
`;
const { address, close } = await serve(folder, early), browser = await launch(), { page, problems } = await open(browser, address, { viewport: { width, height } });
const show = async () => console.log(JSON.stringify((await page.screenshot({ caret: 'hide' })).toString('base64')));

await page.goto(address + '/');
// A canvas has another size before it has a picture.
const isPainted = async () => {
  await goOn(0);
  const all = [...document.querySelectorAll('.scene>canvas')];
  return all.length > 0 && all.every(c => c.width !== 300 || c.height !== 150);
};
const end = Date.now() + 60000;
while (!await page.evaluate(isPainted)) if (Date.now() > end) throw Error('no scene is painted');
await page.evaluate(() => goOn(0));
await show();
for (const step of steps) {
  const [verb, ...given] = step.split(' '), [x, y, dx, dy] = given.map(Number);
  let ms = 1;
  if (verb === 'wait') ms = x;
  else if (verb === 'press') await page.mouse.click(x, y);
  else if (verb === 'hover') await page.mouse.move(x, y);
  else if (verb === 'cursor') {
    const seen = await page.evaluate(() => getComputedStyle(document.querySelector('.scene')).cursor);
    if (seen !== given[0]) problems.push(`the cursor is ${seen} and not ${given[0]}`);
  } else if (verb === 'key') await page.keyboard.press(given[0]);
  else if (verb === 'wheel') await page.mouse.move(x, y), await page.mouse.wheel(0, dx);
  else if (verb === 'drag') {
    await page.mouse.move(x, y), await page.mouse.down();
    for (let i = 1; i <= 10; i++) await page.mouse.move(x + dx * i / 10, y + dy * i / 10), await page.evaluate(() => goOn(0));
    await page.mouse.up();
  } else if (verb === 'finger') {
    const own = await page.context().newCDPSession(page), send = (type, ...touchPoints) => own.send('Input.dispatchTouchEvent', { type, touchPoints });
    await send('touchStart', { x, y });
    for (let i = 1; i <= 10; i++) await send('touchMove', { x: x + dx * i / 10, y: y + dy * i / 10 }), await page.evaluate(() => goOn(0));
    await send('touchEnd');
  } else await page.getByRole('button', { name: step, exact: true }).click({ timeout: 5000 }).catch(error => problems.push(String(error)));
  // What begins now does so before time goes on.
  if (verb !== 'wait') await page.evaluate(() => goOn(0));
  await page.evaluate(ms => goOn(ms), ms);
  await show();
}
// A picture of the page reads what the card has painted, and some drivers say that this is slow.
console.log(JSON.stringify(problems.filter(problem => !problem.includes('GL Driver Message'))));
await browser.close();
close();
