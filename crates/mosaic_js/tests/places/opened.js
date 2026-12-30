// Opens addresses and files with a page as a browser does when somebody has installed it. The queue is made up, because a test can't install a page.
'use strict';
const { chromium } = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const base = process.argv[2], home = base.replace(/\/$/, '');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' }, asked = [];

const server = http.createServer((request, response) => {
  asked.push(request.url);
  const name = request.url.slice(base.length), file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] || 'text/plain' });
  response.end(fs.readFileSync(file));
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`, browser = await chromium.launch(), page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  // As browsers do: each page hears of what it was loaded for, and of the last thing again after a reload.
  await page.addInitScript(() => {
    const isFirst = !sessionStorage.getItem('last'), waiting = [{ targetURL: isFirst ? location.href : sessionStorage.getItem('last'), files: [] }];
    let consumer;
    globalThis.launched = launch => { sessionStorage.setItem('last', launch.targetURL), consumer ? consumer(launch) : waiting.push(launch) };
    sessionStorage.setItem('last', waiting[0].targetURL);
    Object.defineProperty(globalThis, 'launchQueue', { value: { setConsumer: f => { consumer = f, waiting.splice(0).forEach(f) } } });
  });
  const shows = async (place, text) => {
    try {
      await page.waitForFunction(text => document.body.innerText.includes(text), text, { timeout: 5000 });
    } catch {
      assert.fail(`${place}: ${await page.evaluate(() => document.body.innerText)} ${errors}`);
    }
    assert.strictEqual(page.url(), origin + home + place);
  };
  const opened = address => `${origin}${home}/#opened=${encodeURIComponent(address)}`;
  const launch = (targetURL, ...names) => page.evaluate(([targetURL, names]) => launched({
    targetURL, files: names.map(name => ({ kind: 'file', name, getFile: async () => new File(['Tea'], name) })),
  }), [targetURL, names]);

  // The page is loaded with an address. The first place is behind it.
  await page.goto(opened('web+todo:/lists/7'));
  await shows('/lists/7', 'list 7');
  assert.deepStrictEqual(await page.evaluate(() => history.state), ['/', '/lists/7']);
  await page.reload();
  await shows('/lists/7', 'list 7');
  assert.deepStrictEqual(await page.evaluate(() => history.state), ['/', '/lists/7']);

  // It is there already, and isn't loaded again.
  await page.evaluate(() => { globalThis.isSame = true });
  await launch(opened('web+todo://lists/8'));
  await shows('/lists/8', 'list 8');
  await launch(`${origin}${home}/lists/9`);
  await shows('/lists/9', 'list 9');
  // Nobody has these schemes here, and the start of the program changes nothing.
  for (const address of ['todo:/lists/1', 'com.example.todo:/lists/1', 'https://example.org/lists/1']) await launch(opened(address));
  await launch(`${origin}${home}/`);
  await shows('/lists/9', 'list 9');

  // Files wait until somebody asks for them.
  await launch(`${origin}${home}/`, 'a.todo', 'b.todo');
  await launch(opened('web+todo:/'));
  await shows('/', 'file a.todo');
  await shows('/', 'file b.todo');
  assert.strictEqual(await page.evaluate(() => globalThis.isSame), true);
  assert.ok(asked.every(url => !url.includes('opened')), `${asked}`);
  assert.deepStrictEqual(errors, []);
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
