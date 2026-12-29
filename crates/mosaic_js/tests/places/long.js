// A list of 500 items that only has those near the visible part: Tab and Shift+Tab go to the next one, also when the one with the focus is far away.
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
  const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 400, height: 300 } }), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  await page.waitForSelector('button,[role=button]');
  const focused = () => page.evaluate(() => document.activeElement.textContent);
  const count = () => page.evaluate(() => document.querySelectorAll('button,[role=button]').length);
  // Two frames later everything that a scroll asks for is there.
  const scroll = to => page.evaluate(async to => {
    document.getElementById('box').scrollTop = to;
    for (let i = 0; i < 4; i++) await new Promise(requestAnimationFrame);
  }, to);
  for (let i = 0; i < 6; i++) await page.keyboard.press('Tab');
  assert.strictEqual(await focused(), 'item 5');
  for (const [key, name] of [['Tab', 'item 6'], ['Shift+Tab', 'item 5'], ['Shift+Tab', 'item 4']]) {
    await scroll(15000);
    assert.ok(await count() < 100, 'only a few items are there');
    assert.ok(await page.getByText('item 375', { exact: true }).isVisible());
    await page.keyboard.press(key);
    assert.strictEqual(await focused(), name);
    assert.ok(await page.evaluate(() => { const own = document.activeElement.getBoundingClientRect(); return own.top > -1 && own.bottom < innerHeight + 1 }), name + ' can be seen');
  }
  // Nothing is held any more once the focus is somewhere else.
  await page.evaluate(() => document.activeElement.blur());
  await scroll(10000), await scroll(15000);
  assert.strictEqual(await page.getByText('item 4', { exact: true }).count(), 0);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
