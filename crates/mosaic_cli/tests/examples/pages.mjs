// Opens the pages of a folder in Chromium, without a window, and says which of them make mistakes:
//   node pages.mjs dist/web counter todo
// With the file of axe-core in `AXE`, it also asks that about each page, light and wide, dark and narrow. What it may find is in `axe.txt`.
import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const [root, ...names] = process.argv.slice(2);
const axe = process.env.AXE && readFileSync(process.env.AXE, 'utf8');
const known = readFileSync(new URL('axe.txt', import.meta.url), 'utf8').split('\n').filter(line => line && !line.startsWith('#')).map(line => line.split(' ').slice(0, 2).join(' '));
const options = {
  runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'],
  // It wants all that is written on a card in its name. `mosaic audit` looks for the words that people would call it by.
  rules: { 'label-content-name-mismatch': { enabled: false } },
};
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png' };

// Each program has a server of its own, because it takes itself for the only one there.
const serve = folder =>
  createServer((request, answer) => {
    const path = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
    const file = join(folder, path.endsWith('/') ? path + 'index.html' : path);
    if (existsSync(file)) answer.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
    else answer.writeHead(404).end();
  });

// A page that never gives its thread back answers nothing, and can't be closed either.
const inTime = (work, else_) => {
  let timer;
  const late = new Promise(done => (timer = setTimeout(() => done(else_()), 60_000)));
  return Promise.race([work, late]).finally(() => clearTimeout(timer));
};

const ask = async (page, name) => {
  await page.evaluate(axe);
  const found = new Map();
  // The other two pairs would take as long again.
  for (const [colorScheme, width] of [['light', 1280], ['dark', 390]]) {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width, height: 800 });
    // Colors and places need a moment.
    await page.waitForTimeout(500);
    const { violations } = await page.evaluate(options => axe.run(options), options);
    for (const { id, nodes } of violations) if (!known.includes(`${name} ${id}`)) found.set(id, `axe has ${id} for ${nodes[0].html.slice(0, 120)}`);
  }
  return found.values();
};

const browser = await chromium.launch();
const open = async name => {
  const server = serve(join(root, name));
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const page = await inTime(browser.newPage(), () => null);
  if (!page) {
    server.close();
    console.log(JSON.stringify([name, "the browser doesn't answer"]));
    return;
  }
  const wrong = [];
  page.on('pageerror', error => wrong.push(error.message));
  page.on('response', answer => {
    const here = answer.url().startsWith(`http://127.0.0.1:${server.address().port}/`);
    if (here && answer.status() >= 400 && !answer.url().endsWith('/favicon.ico')) wrong.push(`${answer.status()} ${new URL(answer.url()).pathname}`);
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`).catch(error => wrong.push(error.message));
  await page.waitForTimeout(1000);
  const count = page.evaluate(() => document.querySelectorAll('body *').length).catch(() => 0);
  if (!(await inTime(count, () => wrong.push("the page doesn't answer")))) wrong.push('the page is empty');
  else if (axe) wrong.push(...(await inTime(ask(page, name).catch(error => [error.message]), () => ['axe has no answer'])));
  await inTime(page.close(), () => {});
  server.close();
  server.closeAllConnections();
  console.log(JSON.stringify([name, wrong.slice(0, 3).join(' | ').slice(0, 300)]));
};
const waiting = [...names];
const work = async () => {
  for (let name; (name = waiting.shift()); ) await open(name);
};
await Promise.all([work(), work(), work(), work()]);
await inTime(browser.close(), () => {});
process.exit();
