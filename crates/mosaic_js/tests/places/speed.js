// Measures what it costs to read a large answer: in Node the ways to do it, and in a browser a whole program.
'use strict';
const { chromium } = require('playwright'), fs = require('fs'), http = require('http');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };
const size = 10_000_000, row = '{"id": 12345, "title": "Grüße vom Meer", "seconds": 214, "tags": ["sea", "ferry"]}, ';
const text = Buffer.from(row.repeat(Math.ceil(size / Buffer.byteLength(row)))), bytes = Buffer.alloc(size);
for (let i = 0, x = 1; i < size; i++) x = Math.imul(x, 1103515245) + 12345 | 0, bytes[i] = x >>> 16;

const fatal = buffer => { try { return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(buffer) } catch {} };
const ways = {
  // As it was: always a text, in which wrong bytes are lost.
  'answer.text()': answer => answer.text(),
  // As it is: a list of numbers, and `string.from_bytes` of it.
  'a list, then text': async answer => { const list = [...new Uint8Array(await answer.arrayBuffer())]; return fatal(new Uint8Array(list)) ?? list },
  // With `Bytes` as typed arrays.
  'a typed array, then text': async answer => { const array = new Uint8Array(await answer.arrayBuffer()); return fatal(array) ?? array },
  // The text first, and a list only for what is none.
  'text, else a list': async answer => { const buffer = await answer.arrayBuffer(); return fatal(buffer) ?? [...new Uint8Array(buffer)] },
};
const middle = all => all.sort((a, b) => a - b)[all.length >> 1].toFixed(1);

const server = http.createServer((request, response) => {
  const name = request.url.slice(1), data = { text, bytes }[name];
  if (data) return response.writeHead(200, { 'Content-Type': 'application/octet-stream' }).end(data);
  const file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
  response.writeHead(200, { 'Content-Type': types[file.split('.').at(-1)] ?? 'text/plain' });
  response.end(fs.readFileSync(file, 'utf8').replaceAll('http://server.example', `http://127.0.0.1:${server.address().port}`));
});

(async () => {
  for (const [kind, data] of Object.entries({ text, bytes })) {
    for (const [name, way] of Object.entries(ways)) {
      const all = [];
      for (let i = 0; i < 12; i++) {
        const answer = new Response(data), start = performance.now();
        await way(answer);
        if (i > 1) all.push(performance.now() - start);
      }
      console.log(`Node ${process.version}, 10 MB of ${kind}, ${name}: ${middle(all)} ms`);
    }
  }
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const browser = await chromium.launch(), page = await browser.newPage();
  page.on('pageerror', error => { console.error(error.stack), process.exit(1) });
  const end = new Promise((resolve, reject) => {
    setTimeout(() => reject(new Error('the page never comes to its end')), 60000).unref();
    page.on('console', message => message.text() === 'end' ? resolve() : console.log(`Page, ${message.text()}`));
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await end;
  for (const kind of ['text', 'bytes']) {
    const all = await page.evaluate(async kind => {
      const all = [];
      for (let i = 0; i < 7; i++) {
        const start = performance.now();
        await (await fetch('/' + kind)).text();
        all.push(performance.now() - start);
      }
      return all;
    }, kind);
    console.log(`Page, ${kind}, fetch and answer.text(): ${middle(all)} ms`);
  }
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
