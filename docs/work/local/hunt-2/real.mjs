// Runs the first test of a kept page in Chromium: node real.mjs <folder>
import { createServer } from 'node:http';
import { readFileSync, existsSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.cwd() + '/')('playwright');
const folder = process.argv[2];
const css = readFileSync(folder + '/app.css', 'utf8');
const server = createServer((q, a) => {
  if (q.url.startsWith('/app.js')) a.writeHead(200, { 'content-type': 'text/javascript' }).end(readFileSync(folder + '/app.js'));
  else a.writeHead(200, { 'content-type': 'text/html' }).end(`<!doctype html><meta charset=utf-8><style>${css}</style><body>`);
});
await new Promise(d => server.listen(0, '127.0.0.1', d));
const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
page.on('console', m => console.log(m.text()));
page.on('pageerror', e => console.log('pageerror', e.message));
await page.goto(`http://127.0.0.1:${server.address().port}/`);
console.log(await page.evaluate(async () => {
  const { tests, runTest } = await import('/app.js');
  return runTest(tests[0][1], tests[0][2]).then(() => 'ends', e => 'stops: ' + (e.code || '') + ' ' + e.message);
}));
await browser.close(); server.close();
