// Opens the app in the folder in which this runs, and looks where a view is halfway through its `exit`.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url.slice(1), file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const browser = await chromium.launch(), errors = [];
  /** Where the view with this color is, after everything that moves was put to one time. */
  const at = (page, color, time) => page.evaluate(([color, time]) => {
    document.getAnimations().forEach(a => { a.pause(), a.currentTime = time });
    const view = [...document.querySelectorAll('body *')].find(el => getComputedStyle(el).backgroundColor === color);
    return view && Math.round(view.getBoundingClientRect().left);
  }, [color, time]);
  for (const [button, left, inside] of [['Archive', 220, 290], ['Delete', 80, 10]]) {
    const page = await browser.newPage({ viewport: { width: 400, height: 600 } });
    page.on('pageerror', error => errors.push(error.stack));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    assert.strictEqual(await at(page, 'rgb(255, 0, 0)', 0), 150);
    await page.getByRole('button', { name: button }).click();
    // The button has transitions of its own, so this waits for those of both views that leave.
    await page.waitForFunction(() => ['rgb(255, 0, 0)', 'rgb(0, 255, 0)'].every(color =>
      [...document.querySelectorAll('body *')].some(el => getComputedStyle(el).backgroundColor === color && el.getAnimations().length)));
    assert.strictEqual(await at(page, 'rgb(255, 0, 0)', 500), left, button);
    assert.strictEqual(await at(page, 'rgb(0, 255, 0)', 500), inside, `${button}: what is inside goes twice as far`);
    assert.strictEqual(await at(page, 'rgb(255, 0, 255)', 500), 200, 'the value from before, because now the code stops');
    assert.strictEqual(await at(page, 'rgb(0, 0, 255)', 500), 150, 'what stays is where it was');
    await page.evaluate(() => document.getAnimations().forEach(a => a.finish()));
    await page.waitForFunction(() => ![...document.querySelectorAll('body *')].some(el => getComputedStyle(el).backgroundColor === 'rgb(255, 0, 0)'));
    await page.close();
  }
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
