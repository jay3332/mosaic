// Serves the app in the folder in which this runs, and the addresses that it asks. Answers as the server in `crates/mosaic_interp/tests/bodies.rs` does,
// and prints what the page prints.
'use strict';
const { chromium } = require('playwright'), fs = require('fs'), http = require('http'), path = require('path');
const packed = path.join(__dirname, '../../../mosaic_interp/tests/http/packed.gz');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };
let origin, isClosed = false;
const x = count => Buffer.alloc(count, 'x');
// Answers that come in parts, with a pause behind each: the length that is said, and what is sent.
const inParts = {
  events: [, [Buffer.from('id: 1\ndata: Gr\xc3', 'latin1'), Buffer.from('\xbc\xc3\x9fe\n\n: still here\n\nevent: b', 'latin1'), '\r\ndata: 1\r', '\ndata: 2\r\n\r\ndata: never']],
  lines: [, ['{"a": 1}\n{"a"', ': 2}']],
  cut: [10, ['xxx', 'xx']],
  film: [3e6, [x(1.5e6), x(1.5e6)]],
  'cut-film': [3e6, [x(1.5e6)]],
  silent: [, ['x']],
};
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

const send = async (response, name) => {
  const [length, parts] = inParts[name];
  response.writeHead(200, length && { 'Content-Length': length });
  for (const part of parts) response.write(part), await pause(50);
  // One is never closed by the server, and others break.
  if (name !== 'silent') length > parts.join('').length ? response.destroy() : response.end();
};
const server = http.createServer((request, response) => {
  const parts = [];
  request.on('data', part => parts.push(part)).on('end', () => {
    const type = request.headers['content-type'], name = request.url.slice(1);
    const answer = (status, body, headers = { 'Content-Type': 'text/plain' }) => response.writeHead(status, headers).end(body);
    if (name === 'same') return answer(200, Buffer.concat(parts), type === undefined ? {} : { 'Content-Type': type, 'X-Sent-Type': type });
    if (name === 'mark') return answer(200, Buffer.from('\u{feff}hi'));
    if (name === 'none') return answer(204);
    if (name === 'missing') return answer(404, Buffer.from([255, 110, 111]));
    if (name === 'broken') return answer(500, 'a' + 'ä'.repeat(40000));
    if (name === 'trailer') return response.writeHead(200, { 'Content-Type': 'text/plain', Trailer: 'X-T' }).write('hello'), response.addTrailers({ 'X-T': 'trailer' }), response.end();
    if (name === 'packed') return answer(200, fs.readFileSync(packed), { 'Content-Encoding': 'gzip' });
    if (name === 'led') return answer(302, 'moved', { Location: '/lines' });
    if (name.startsWith('lead/')) return answer(+name.slice(5), 'moved', { Location: '/seen' });
    const seen = `${request.method}, ${type ?? 'nothing'}, ${Buffer.concat(parts).length} bytes`;
    if (inParts[name]) return void send(response, name);
    if (name === 'live') {
      // Goes on behind the event that the program has already.
      const last = Buffer.from(request.headers['last-event-id'] ?? '', 'latin1').toString();
      if (last && last !== '日') return answer(204);
      response.writeHead(200, { 'Content-Type': 'text/event-stream', ...last && { 'Content-Length': 1000 } });
      response.write(last ? 'id: 2\ndata: b\n\n' : 'retry: 100\nid: 日\ndata: a\n\n');
      return void pause(50).then(() => last ? response.destroy() : response.end());
    }
    if (name === 'on') {
      isClosed = false, response.writeHead(200);
      const timer = setInterval(() => response.write('x'), 5);
      return void response.on('close', () => { isClosed = true, clearInterval(timer) });
    }
    if (name === 'closed') return answer(200, `${isClosed}`);
    if (name === 'seen') return answer(200, seen, { 'X-Seen': seen });
    const file = fs.existsSync(name) && fs.statSync(name).isFile() ? name : 'index.html';
    // The page asks where it comes from.
    const text = fs.readFileSync(file, 'utf8').replaceAll('http://server.example', origin);
    answer(200, text, { 'Content-Type': types[file.split('.').at(-1)] ?? 'text/plain' });
  });
});

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch(), page = await browser.newPage();
  page.on('pageerror', error => { console.error(error.stack), process.exit(1) });
  const end = new Promise((resolve, reject) => {
    setTimeout(() => reject(new Error('the page never comes to its end')), 20000).unref();
    page.on('console', message => {
      // Browsers complain about statuses such as 404 by themselves.
      if (message.type() === 'error') return;
      console.log(message.text());
      if (message.text() === 'end') resolve();
    });
  });
  await page.goto(origin + '/');
  await end;
  await browser.close();
  server.close();
})().catch(error => { console.error(error); process.exit(1) });
