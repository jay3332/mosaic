// Uses the program in Chromium, once from the server for development and once as it is built.
//   node look.mjs <folder with Playwright> <picture>
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { build, createServer, preview } from 'vite';

const [, , tools, picture] = process.argv;
const { chromium } = createRequire(join(tools, 'pages.mjs'))('playwright');
const browser = await chromium.launch();

const look = async (name, address) => {
  const page = await browser.newPage(), stopped = [];
  page.on('pageerror', error => stopped.push(error.message));
  page.on('console', said => said.type() === 'error' && stopped.push(said.text()));
  await page.goto(address);
  const inside = page.frameLocator('iframe'), stars = inside.locator('[role=radio]'), focused = () => page.evaluate(() => document.activeElement.id || document.activeElement.localName);
  const chosen = async count => {
    await page.waitForFunction(count => document.querySelector('#told').textContent === count, String(count));
    await inside.locator(`[role=radio]:nth-of-type(${count})[aria-checked=true]`).waitFor();
  };
  await inside.getByText('Emma').waitFor();
  assert.equal(await stars.count(), 5);
  await chosen(2);
  await page.waitForFunction(() => document.querySelector('iframe').offsetHeight === 84);
  await stars.nth(3).click();
  await chosen(4);
  await page.click('#title');
  await inside.getByText('Dune').waitFor();
  await chosen(4);
  // Tab goes in, the arrow up gives one more, and Tab goes out again.
  await page.keyboard.press('Tab');
  assert.equal(await focused(), 'iframe');
  await page.keyboard.press('ArrowUp');
  await chosen(5);
  await page.keyboard.press('Tab');
  assert.equal(await focused(), 'wrong');
  await page.screenshot({ path: picture });
  assert.deepEqual(stopped, []);
  await page.click('#wrong');
  await page.waitForTimeout(300);
  assert.match(stopped.join('\n'), /hear/);
  console.log(`${name}: values in, events out, keys. A wrong value: ${stopped[0].split('\n')[0]}`);
  await page.close();
};

const server = await createServer({ server: { port: 0, host: '127.0.0.1' } });
await server.listen();
await look('while developing', server.resolvedUrls.local[0]);
await server.close();
await build({ logLevel: 'warn' });
const built = await preview({ preview: { port: 4179, host: '127.0.0.1' } });
await look('built', built.resolvedUrls.local[0]);
await browser.close();
process.exit();
