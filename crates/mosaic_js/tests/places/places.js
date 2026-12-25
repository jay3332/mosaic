// Serves the app in the folder in which this runs at the path that it is given, and uses it like a person.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const base = process.argv[2], home = base.replace(/\/$/, '');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url.slice(base.length);
  // Every place in the app is the same page.
  const file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch(), page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  const shows = async (place, count, clicks) => {
    try {
      await page.waitForFunction(text => document.body.innerText.includes(text), `place ${place}, ${count} in all`, { timeout: 5000 });
    } catch {
      assert.fail(`${place}, ${count}: ${await page.evaluate(() => document.body.innerText)} ${errors}`);
    }
    assert.strictEqual(page.url(), origin + home + place);
    assert.ok((await page.evaluate(() => document.body.innerText)).includes(`${clicks} clicks`), 'the page was loaded again');
  };
  // An address that a person opens. The files are found from there, too.
  await page.goto(origin + home + '/books/3?by=title');
  await shows('/books/3?by=title', 1, 0);
  await page.getByText('0 clicks').click();
  assert.strictEqual(await page.getByText('next').evaluate(link => link.closest('a').href), origin + home + '/books/4');
  await page.getByText('next').click();
  await shows('/books/4', 2, 1);
  // A link to where one is already adds nothing.
  await page.getByText('same').click();
  await shows('/books/4', 2, 1);
  await page.goBack();
  await shows('/books/3?by=title', 1, 1);
  await page.goForward();
  await shows('/books/4', 2, 1);
  await page.getByRole('button', { name: 'back' }).click();
  await shows('/books/3?by=title', 1, 1);
  // It's the same after loading the page again.
  await page.getByText('next').click();
  await shows('/books/4', 2, 1);
  await page.reload();
  await shows('/books/4', 2, 0);
  await page.goBack();
  await shows('/books/3?by=title', 1, 0);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
