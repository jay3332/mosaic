// Types a password, and looks at what `mosaic run` keeps of the page while it loads it anew.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };

const server = http.createServer((request, response) => {
  const name = request.url === '/' ? 'index.html' : request.url.slice(1);
  if (!fs.existsSync(name)) return response.writeHead(404), response.end();
  response.writeHead(200, { 'Content-Type': types[name.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(name));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 400, height: 400 } });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const errors = [];
  page.on('console', message => message.type() === 'error' && errors.push(message.text()));
  const field = name => page.getByLabel(name, { exact: true });
  for (const [word, isHidden] of [['hunter2', true], ['a"\\b', true], ['da', true], ['', false]]) {
    await field('Name').fill('Ada');
    await field('Password').fill(word);
    await page.getByRole('button', { name: 'Copy', exact: true }).click();
    const kept = await page.evaluate(() => {
      window.isOld = true;
      dispatchEvent(new Event('mosaic:leave'));
      setTimeout(() => location.reload());
      return sessionStorage.getItem('mosaic.state');
    });
    const inside = JSON.stringify(word).slice(1, -1);
    assert.ok(kept.includes('Ada'), kept);
    // A short one may still stand inside of another text.
    if (isHidden) assert.ok(!kept.includes(word.length < 4 ? `"${inside}"` : inside), kept);
    // Each page has a `defer` that stops with the password in its message.
    const { stops } = JSON.parse(kept);
    assert.strictEqual(stops.length, 3, kept);
    // Every other `defer` runs all the same: further out in the same call, in the call beside it, and around both.
    assert.ok(/two 1\b.*one 1\b.*around/.test(kept), kept);
    assert.deepStrictEqual(stops.slice(0, 2), ['program.panic: two stops', 'program.panic: one stops'], kept);
    await page.waitForFunction(() => !window.isOld && document.querySelector('input'));
    assert.strictEqual(await field('Name').inputValue(), 'Ada');
    assert.strictEqual(await field('Password').inputValue(), '', 'the password starts again');
  }
  assert.strictEqual(errors.filter(text => text.includes('a field for passwords')).length, 2, errors.join('\n'));
  assert.ok(!errors.join().includes('hunter2'), errors.join('\n'));
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
