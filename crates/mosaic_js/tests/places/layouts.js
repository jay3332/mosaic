// A list of 500 items with a `layout` each, which have no height before that has run: only those near the visible part may ever be made.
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
  // Also those that are there for a moment only.
  await page.addInitScript(() => {
    globalThis.made = new Set;
    new MutationObserver(list => {
      for (const { addedNodes } of list) for (const n of addedNodes) for (const [text] of (n.textContent || '').matchAll(/item \d+/g)) made.add(text);
    }).observe(document, { subtree: true, childList: true });
  });
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  await page.getByText('item 0', { exact: true }).waitFor();
  const here = () => page.evaluate(() => [...document.querySelectorAll('#box *')].filter(n => !n.children.length && /^item/.test(n.textContent)).length);
  const made = () => page.evaluate(() => made.size);
  assert.ok(await made() < 60, `${await made()} items were made at first`);
  await page.evaluate(async () => {
    document.getElementById('box').scrollTop = 10000;
    for (let i = 0; i < 4; i++) await new Promise(requestAnimationFrame);
  });
  assert.ok(await page.getByText('item 250', { exact: true }).isVisible());
  assert.ok(await here() < 60, `${await here()} items are there`);
  assert.ok(await made() < 120, `${await made()} items were made`);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
