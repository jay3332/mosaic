// `node stop.mjs <folder>`: stops `programs/stop.mos` twice, and gives as a line of JSON what `on stop` has stored, what the page still shows, and the errors in the console.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { address, close } = await serve(process.argv[2]), browser = await chromium.launch();
const { page, problems } = await open(browser, address, {});
await page.goto(address + '/');
for (const name of ['Short', 'Long', 'Long']) await page.getByRole('button', { name }).click();
await page.waitForTimeout(100);
const [stored, text] = await page.evaluate(() => [{ ...localStorage }, document.querySelector('p').textContent]);
console.log(JSON.stringify([stored['app.stop:draft'], stored['app.stop:problem'], text, problems.map(problem => problem.split('\n')[0])]));
await browser.close();
close();
