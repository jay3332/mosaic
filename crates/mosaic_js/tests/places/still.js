// Goes through a site in which only links do something, with a mouse and with keys. The first argument says whether it has a script: people must not notice it.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' }, hasScript = process.argv[2] === 'true';

const server = http.createServer((request, response) => {
  const name = request.url.slice(1), own = [name, name + '/index.html', 'index.html'].find(file => fs.existsSync(file) && fs.statSync(file).isFile());
  response.writeHead(200, { 'Content-Type': types[own.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(own));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch(), context = await browser.newContext(), page = await context.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  const shows = async (place, text) => {
    try {
      await page.waitForFunction(text => document.body.innerText.includes(text), text, { timeout: 5000 });
    } catch {
      assert.fail(`${place}: ${await page.evaluate(() => document.body.innerText)} ${errors}`);
    }
    assert.strictEqual(page.url(), origin + place);
  };
  const link = name => page.getByRole('link', { name, exact: true });
  await page.goto(origin);
  await shows('/', 'Welcome');
  assert.strictEqual(await page.evaluate(() => document.scripts.length > 0), hasScript);
  await link('About').click();
  await shows('/about', 'About us');
  assert.strictEqual(await page.title(), 'Site');
  await page.goBack();
  await shows('/', 'Welcome');

  // Enter follows a link, and Space doesn't.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  assert.ok(await link('About').evaluate(e => e === document.activeElement));
  await page.keyboard.press('Space');
  await page.waitForTimeout(300);
  await shows('/', 'Welcome');
  await page.keyboard.press('Enter');
  await shows('/about', 'About us');
  await link('Back home').focus();
  await page.keyboard.press('Enter');
  await shows('/', 'Welcome');

  // A link in a new tab leaves the page as it is.
  const [tab] = await Promise.all([context.waitForEvent('page'), link('Team').click({ modifiers: ['ControlOrMeta'] })]);
  await tab.waitForURL(origin + '/about/team');
  await tab.getByText('Ada').waitFor();
  await shows('/', 'Welcome');
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
