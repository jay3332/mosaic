// Serves the app in the folder in which this runs, and leaves a page of it that wants to ask first.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url.slice(1).replace(/[?].*/, '');
  const file = [name, `${name}/index.html`, `${name}.html`].find(name => fs.existsSync(name) && fs.statSync(name).isFile()) ?? 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch(), page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  page.on('console', message => message.text().includes('never') && errors.push('the page was told'));
  const shows = async (text, place) => {
    try {
      await page.waitForFunction(([text, place]) => document.body.innerText.includes(text) && location.pathname + location.search === place, [text, place], { timeout: 5000 });
    } catch {
      assert.fail(`${text}, ${place}: ${page.url()} ${await page.evaluate(() => document.body.innerText)} ${errors}`);
    }
  };
  const press = name => page.getByRole('button', { name }).click();
  // How often the browser asks before it leaves the page.
  let asked = 0;
  page.on('dialog', async dialog => { asked++, assert.strictEqual(dialog.type(), 'beforeunload'), await dialog.accept() });

  await page.goto(origin + '/');
  await shows('home', '/');
  await page.getByText('write').click();
  await shows('writing 2 to nowhere', '/write');
  await press('change');
  // The program's own wish, one that stays on the page, and the button of the browser.
  await press('other');
  await shows('writing 2 to /other', '/write');
  await press('sort');
  await shows('writing 3 to /other', '/write?by=name');
  await page.goBack();
  await shows('writing 2 to /other', '/write');
  await page.goBack();
  await shows('writing 2 to /', '/write');
  await page.waitForTimeout(100);
  await shows('writing 2 to /', '/write');
  // It is left all the same, as the browser would have done it.
  await press('discard');
  await shows('home', '/');
  await page.goForward();
  await shows('writing 2 to nowhere', '/write');
  // Somebody saves, and goes on in the same turn.
  await press('change');
  await press('save');
  await shows('other', '/other');
  assert.deepStrictEqual(await page.evaluate(() => history.state), ['/', '/write', '/other']);
  await page.goBack();
  await shows('writing 2 to nowhere', '/write');
  // The browser asks by itself, only while something waits.
  await page.reload();
  await shows('writing 2 to nowhere', '/write');
  assert.strictEqual(asked, 0);
  await press('change');
  await page.reload();
  await shows('writing 2 to nowhere', '/write');
  assert.strictEqual(asked, 1);
  await press('change');
  await press('change');
  await page.reload();
  assert.strictEqual(asked, 1);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
