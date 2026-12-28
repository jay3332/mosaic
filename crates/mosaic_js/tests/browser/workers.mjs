// `node workers.mjs <folder> <base>`: opens `programs/workers_page.mos` in several ways, with workers and where there can't be any, and does the same in each. Gives as a line of
// JSON for each: what the page shows after each step, or `right`, what it prints, its errors, how often `work.js` was asked for, how many workers there are at the end, how long the
// page stood still at most while it computed something heavy, and how long that took, in ms.
import { readFileSync, existsSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join } from 'node:path';
import { launch } from './driver.mjs';

const [, , folder, base] = process.argv, browser = await launch();
const KINDS = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' };
const POLICY = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src data:";
const WAYS = {
  plain: {}, deep: { place: 'deep/place' }, policy: { policy: POLICY }, forbidden: { policy: POLICY + "; worker-src 'none'" }, missing: { without: true },
  other: { change: text => text.replace(/work\.js\?\w{12}/g, 'work.js?000000000000') }, old: { early: 'delete globalThis.Worker;' },
};
// What the page prints, its errors and how many workers it has, for all engines.
const WATCH = `{
  const watched = globalThis.watched = { printed: [], errors: [], workers: 0 };
  console.log = text => { watched.printed.push(text) };
  addEventListener('error', e => { if (e.error) watched.errors.push(e.error.message) });
  if (globalThis.Worker) globalThis.Worker = class extends Worker {
    constructor(address) { super(address), watched.workers++ }
    terminate() { super.terminate(), watched.workers-- }
  };
}`;
const HEAVY = 60000000;
/** The same in JavaScript. */
const busy = n => { let h = 7; for (let i = 0; i < n; i++) h = (h * 31 + i) % 1000003; return h };
const fresh = () => Object.assign(Array.from({ length: 20000 }, (_, i) => i), { word: 'row 1' });
const sum = rows => rows.filter(i => `row ${i}`.includes(rows.word)).reduce((a, i) => a + i / 7, 0);
let rows;
const count = word => rows.filter(i => `row ${i}`.includes(word)).length;
const print = value => console.log(JSON.stringify(value));

for (const [way, { place = '', policy, without, change, early }] of Object.entries(WAYS)) {
  let asked = 0;
  rows = fresh();
  const server = createServer((request, answer) => {
    const path = request.url.split('?')[0].slice(base.length);
    if (path === 'work.js') asked++;
    let file = join(folder, path);
    // Every place has the same page, if it has none of its own.
    if (!extname(file)) file = [join(file, 'index.html'), join(folder, '404.html')].find(existsSync) ?? join(folder, 'index.html');
    if (!request.url.startsWith(base) || !existsSync(file) || without && path === 'work.js') return answer.writeHead(404).end();
    let text = readFileSync(file, 'utf8');
    if (path === 'work.js' && change) text = change(text);
    text = text.replace('<meta', `<script>${WATCH}${early ?? ''}</script><meta`);
    answer.writeHead(200, { 'content-type': KINDS[extname(file)], ...policy && { 'content-security-policy': policy } }).end(text);
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const address = `http://127.0.0.1:${server.address().port}`, page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  await page.goto(address + base + place);
  // What the page says in a line that begins like this, as soon as it is what `is` wants.
  const line = async (start, is) => {
    for (let end = Date.now() + 30000; ;) {
      const lines = await page.evaluate(() => document.body.innerText.split('\n')), found = lines.find(line => line.startsWith(start));
      if (found === is) return found;
      if (Date.now() > end) return `${lines.join('; ')}, and not ${is}`;
      await page.waitForTimeout(20);
    }
  };
  const press = name => page.evaluate(name => { [...document.querySelectorAll('button, a')].find(el => el.innerText === name).click() }, name), seen = [];
  const see = async (start, is) => { const found = await line(start, is); seen.push(found === is ? 'right' : found) };

  await see('found', `found ${sum(rows)} of ${count('row 1')}`);
  await press('Word'), rows.word = 'row 19';
  await see('found', `found ${sum(rows)} of ${count('row 19')}`);
  await press('Change'), rows.push(19);
  await see('found', `found ${sum(rows)} of ${count('row 19')}`);
  await press('Small'), await see('computed', `computed ${busy(3) + rows.length}, sorted -1 0`);
  await press('Sort'), await see('computed', `computed ${busy(3) + rows.length}, sorted 19999 20001`);
  // How long nothing else could happen in the page.
  await page.evaluate(() => {
    let last = performance.now();
    globalThis.longest = 0, globalThis.watching = setInterval(() => { const now = performance.now(); longest = Math.max(longest, now - last), last = now }, 1);
  });
  const start = Date.now();
  await press('Heavy'), await see('computed', `computed ${busy(HEAVY) + rows.length}, sorted 19999 20001`);
  const time = Date.now() - start, longest = await page.evaluate(() => { clearInterval(watching); return longest });
  // Nobody waits for a work of something that is gone.
  await press('Heavy'), await press('Away');
  await see('Away', 'Away from');
  await page.evaluate(() => history.back()), rows = fresh();
  await see('found', `found ${sum(rows)} of ${count('row 1')}`);
  await press('Stop');
  for (let i = 0; i < 500 && !await page.evaluate(() => watched.errors.length); i++) await page.waitForTimeout(10);
  await see('nothing', 'nothing yet, sorted -1 0');
  const { printed, errors, workers } = await page.evaluate(() => watched);
  print([way, seen, printed, errors, asked, workers, Math.round(longest), time]);
  await page.close(), server.close();
}
await browser.close();
