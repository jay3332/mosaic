// Goes through two lists with Tab and back: what has the focus is never behind the head that stays at the top.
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
  // How far the button is below the head of its list, and above the lower end.
  const look = () => page.evaluate(() => {
    const el = document.activeElement, own = el.getBoundingClientRect(), section = el.closest('[id^=list]');
    const head = section.querySelector('[id^=head]').getBoundingClientRect();
    return { name: el.textContent, above: own.top - head.bottom, below: innerHeight - own.bottom };
  });
  const names = [];
  for (const [key, times] of [['Tab', 24], ['Shift+Tab', 23]]) for (let i = 0; i < times; i++) {
    await page.keyboard.press(key);
    const { name, above, below } = await look();
    names.push(name);
    assert.ok(above > -1 && below > -1, `${key} ${i}: ${name} is ${above} below the head and ${below} above the end`);
  }
  assert.strictEqual(new Set(names).size, 24);
  // A press on something that can be seen in part moves nothing.
  await page.evaluate(() => { const el = document.querySelector('[id=box]') || document.scrollingElement; el.scrollTop = 20 });
  const before = await page.evaluate(() => (document.querySelector('[id=box]') || document.scrollingElement).scrollTop);
  await page.mouse.click(30, 200);
  assert.strictEqual(await page.evaluate(() => (document.querySelector('[id=box]') || document.scrollingElement).scrollTop), before);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
