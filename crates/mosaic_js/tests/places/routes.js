// Follows links between the routes of the app in the folder in which this runs.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url.slice(1), file = name && fs.existsSync(name) ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch(), page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  const shows = async (place, text) => {
    try {
      await page.waitForFunction(text => document.body.innerText.includes(text), text, { timeout: 5000 });
    } catch {
      assert.fail(`${place}: ${await page.evaluate(() => document.body.innerText)} ${errors}`);
    }
    assert.strictEqual(page.url(), origin + place);
  };
  await page.goto(origin);
  await shows('/', 'next');
  await page.getByText('next').click();
  await shows('/books/4', 'book 4');
  // The same route with another name in its place keeps its component, which has to hear of it.
  await page.getByText('another').click();
  await shows('/books/5', 'book 5');
  await page.goBack();
  await shows('/books/4', 'book 4');
  await page.getByText('home').click();
  await shows('/', 'next');
  await page.goBack();
  await shows('/books/4', 'book 4');
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
