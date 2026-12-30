// Opens the first version of the app, uses it, and loads one version after the other as `mosaic run` does. The arguments are what each has to say.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

let version = 0;
const server = http.createServer((request, response) => {
  const name = `${version}${request.url === '/' ? '/index.html' : request.url}`;
  if (!fs.existsSync(name)) return response.writeHead(404), response.end();
  response.writeHead(200, { 'Content-Type': types[name.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(name));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 400, height: 200 } });
  const text = () => page.evaluate(() => {
    const texts = [], walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) if (walker.currentNode.data.trim()) texts.push(walker.currentNode.data.trimEnd());
    return texts.join(' | ');
  });
  /** Waits for it, because a page can load itself once more. */
  const says = async wanted => {
    let found;
    for (const end = Date.now() + 10000; Date.now() < end; await new Promise(resolve => setTimeout(resolve, 20))) {
      found = await text().catch(() => '');
      if (found === wanted) return;
    }
    assert.strictEqual(found, wanted);
  };
  const errors = [];
  page.on('console', message => message.type() === 'error' && errors.push(message.text()));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const press = name => page.getByRole('button', { name, exact: true }).click();
  await press('Go');
  await press('Go');
  await press('two');
  await page.getByRole('button', { name: 'two', exact: true }).focus();
  const versions = process.argv.slice(2);
  await says(versions[0]);
  for (version = 1; version < versions.length; version++) {
    await page.evaluate(() => { window.isOld = true; dispatchEvent(new Event('mosaic:leave')); setTimeout(() => location.reload()) });
    // The old page can say the same as the new one.
    await page.waitForFunction(() => !window.isOld);
    await says(versions[version]);
    // The last one starts twice: with the old state, which ends it, and without.
    if (version < versions.length - 1) assert.strictEqual(await page.evaluate(() => document.activeElement.textContent.trim()), 'two', 'the focus stays with its item');
  }
  // Each page but the last has a `defer` that stops, which the next one tells. What else was under way has ended all the same.
  assert.strictEqual(errors.filter(text => text.includes('program.panic: no end')).length, versions.length - 1, errors.join('\n'));
  // Somebody who loads the page by hand begins again.
  version = 1;
  await page.reload();
  await press('Go');
  await page.reload();
  assert.ok((await text()).startsWith('B: | dot'), 'loaded by hand');
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
