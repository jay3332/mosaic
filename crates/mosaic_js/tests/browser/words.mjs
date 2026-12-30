// Whether views that keep words whole are as large when the browser does it as with a width that was measured: `node words.mjs <folder>` with
// `tests/programs/words.mos`. Prints how many pairs there are, and those that differ. A number of ten digits also breaks only where its row has no
// room for it.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { address, close } = await serve(process.argv[2]), browser = await chromium.launch();
const { page, problems } = await open(browser, address, { viewport: { width: 1000, height: 700 } });
await page.goto(address + '/');
await page.waitForSelector('[aria-label="measured 0"]');
const [count, wrong] = await page.evaluate(() => {
  const all = [...document.querySelectorAll('[aria-label^="measured "]')], wrong = [];
  for (const el of all) {
    const name = el.ariaLabel.replace('measured', 'whole'), other = document.querySelector(`[aria-label="${name}"]`);
    const [a, b] = [el, other].map(el => el.getBoundingClientRect());
    // Browsers lay out in 64ths of a pixel.
    if (Math.abs(a.width - b.width) > 0.1 || Math.abs(a.height - b.height) > 0.1) wrong.push(`${name}: ${b.width}x${b.height} and not ${a.width}x${a.height}`);
  }
  for (const size of [1, 2]) {
    const rows = [...document.querySelectorAll(`[aria-label="number ${size}"]`)];
    const numbers = rows.map(row => [...row.querySelectorAll('*')].find(el => el.childNodes.length === 1 && el.firstChild.nodeType === 3 && el.textContent === '1,234,567,890').getBoundingClientRect());
    // The first row has room for everything.
    const whole = numbers[0];
    if (rows.length !== 7) wrong.push(`${rows.length} rows of size ${size}`);
    rows.forEach((row, i) => {
      const { left, width } = row.getBoundingClientRect(), it = numbers[i];
      const isWhole = Math.abs(it.width - whole.width) < 0.1 && Math.abs(it.height - whole.height) < 0.1;
      if (isWhole !== width >= whole.width || it.right > left + width + 0.1) wrong.push(`${it.width}x${it.height} in ${width}, whole ${whole.width}x${whole.height}`);
    });
  }
  return [all.length, wrong];
});
console.log(JSON.stringify([count, [...wrong, ...problems]]));
await browser.close();
close();
