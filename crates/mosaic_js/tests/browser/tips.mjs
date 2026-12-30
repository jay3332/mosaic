// What people get from the tooltip of an `IconButton`: `node tips.mjs <folder>` with `tests/programs/tips.mos`. Prints a line of JSON for each kind of window:
// its name, and what is wrong.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const [folder] = process.argv.slice(2), { address, close } = await serve(folder), browser = await chromium.launch();
const ADD = 'Add one more guest to the list', TAKE = 'Take the last guest off the list', SAVE = 'Save what is on the list';
const windows = {
  usual: { viewport: { width: 640, height: 400 } },
  // Browsers make all text larger by making everything larger: half as many pixels, each twice as large.
  'text at 200 %': { viewport: { width: 320, height: 200 }, deviceScaleFactor: 2 },
};

for (const [name, options] of Object.entries(windows)) {
  const { page, problems } = await open(browser, address, options), wrong = [];
  const check = (is, what) => { if (!is) wrong.push(what) };
  await page.goto(address + '/');
  /** The tooltip that is shown: its text and its edges. */
  const shown = () => page.evaluate(() => {
    const found = [...document.querySelectorAll('[popover]')].filter(el => el.matches(':popover-open'));
    if (found.length > 1) return { text: found.length + ' tooltips' };
    if (!found[0]) return null;
    const { left, right, top, bottom } = found[0].getBoundingClientRect();
    return { text: found[0].innerText.trim(), left, right, top, bottom };
  });
  /** Waits until there is only the tooltip with this text, or none at all. */
  const until = async (text, what) => {
    for (const end = Date.now() + 5000; Date.now() < end; await page.waitForTimeout(10)) if ((await shown())?.text === text) return;
    wrong.push(what);
  };
  const button = label => page.getByRole('button', { name: label, exact: true }), focused = () => page.evaluate(() => document.activeElement.ariaLabel);
  const middle = ({ x, y, width, height }) => [x + width / 2, y + height / 2], away = () => page.mouse.move(options.viewport.width / 2, options.viewport.height / 2);

  await away();
  for (const label of [ADD, TAKE, SAVE]) {
    // It comes after a moment.
    const box = await button(label).boundingBox();
    await page.evaluate(() => {
      window.came = undefined;
      document.addEventListener('pointerover', () => { window.began = performance.now() }, { once: true });
      const look = () => { if (document.querySelector(':popover-open')) window.came = performance.now() - window.began; else requestAnimationFrame(look) };
      look();
    });
    await page.mouse.move(...middle(box));
    await until(label, `${label}: no tooltip with the pointer`);
    const waited = await page.waitForFunction(() => window.came, null, { timeout: 5000 }).then(came => came.jsonValue(), () => undefined);
    check(waited >= 390, `${label}: it comes after ${waited} ms`);
    // On a side that has room for it, and all of it in the window.
    await page.waitForTimeout(300);
    const tip = await shown() || {}, { width, height } = options.viewport;
    check(tip.left >= 0 && tip.right <= width && tip.top >= 0 && tip.bottom <= height, `${label}: it sticks out of the window: ${JSON.stringify(tip)}`);
    check(label === SAVE ? tip.bottom <= box.y : tip.top >= box.y + box.height, `${label}: it is over the button: ${JSON.stringify(tip)}`);
    // It stays while the pointer goes to it, and is on it.
    const [x, y] = middle(box), to = Math.min(Math.max(x, tip.left + 4), tip.right - 4), end = (tip.top + tip.bottom) / 2;
    for (let i = 1; i <= 20; i++) await page.mouse.move(x + (to - x) * i / 20, y + (end - y) * i / 20);
    await page.waitForTimeout(700);
    check((await shown())?.text === label, `${label}: it goes while the pointer is on it`);
    await away();
    await until(undefined, `${label}: it stays when the pointer is gone`);
    // Escape closes it, and it stays closed.
    await page.mouse.move(...middle(box));
    await until(label, `${label}: it doesn't come back`);
    await page.keyboard.press('Escape');
    await until(undefined, `${label}: Escape doesn't close it`);
    await page.waitForTimeout(600);
    check(!await shown(), `${label}: it comes back after Escape`);
    await away();
  }

  // The keyboard gets to it at once, and Escape closes it without taking the focus away.
  for (const label of [ADD, TAKE, SAVE]) {
    await page.keyboard.press('Tab');
    await until(label, `${label}: no tooltip with the keyboard`);
    check(await focused() === label, `${label}: Tab goes to ${await focused()}`);
  }
  await page.keyboard.press('Escape');
  await until(undefined, "Escape doesn't close it with the keyboard");
  check(await focused() === SAVE, 'Escape takes the focus away');
  // A press hides it, and does what the button is for.
  await button(ADD).click();
  await until(undefined, "a press doesn't hide it");
  check(await page.getByText('1 guests').count() === 1, 'the button does nothing');
  await away();

  // Screen readers hear the name once, whether the tooltip is there or not.
  const reader = await page.context().newCDPSession(page);
  const heard = async () => {
    const { nodes } = await reader.send('Accessibility.getFullAXTree');
    return nodes.filter(node => !node.ignored && node.name?.value === ADD).map(node => node.role.value);
  };
  check(String(await heard()) === 'button', `a screen reader hears ${await heard()}`);
  await page.mouse.move(...middle(await button(ADD).boundingBox()));
  await until(ADD, 'no tooltip for a screen reader');
  check(String(await heard()) === 'button', `with the tooltip, a screen reader hears ${await heard()}`);

  console.log(JSON.stringify([name, [...wrong, ...problems]]));
  await page.close();
}
await browser.close();
close();
