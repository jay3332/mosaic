// Compares pictures by WebGL 2 with those of the software renderer, in the Chromium that comes with Playwright, and takes the
// context away while something is shown:
//
//   RUSTFLAGS="-C target-feature=+simd128" cargo build --release -p mosaic_gpu --example web --target wasm32-unknown-unknown
//   node tests/web.cjs <target>/wasm32-unknown-unknown/release/examples/web.wasm [<pictures> [<first>]]
//
// `MOSAIC_CHROME` is another Chrome, and `MOSAIC_CHROME_ARGS` has other arguments for it. Without them it paints with software, since computers for
// tests have no graphics processor, and SwiftShader is exact.
const fs = require('fs');
const http = require('http');
const path = require('path');
const { chromium } = require('playwright');

const wasm = process.argv[2];
const pictures = Number(process.argv[3] ?? 200);
const first = Number(process.argv[4] ?? 0);
const files = {
  '/': ['text/html', () => '<!doctype html><link rel="icon" href="data:,"><canvas></canvas>'],
  '/gl.js': ['text/javascript', () => fs.readFileSync(path.join(__dirname, '../web/gl.js'))],
  '/web.wasm': ['application/wasm', () => fs.readFileSync(wasm)],
};

// Everything below runs in the page.
async function test({ pictures, first }) {
  const { connect } = await import('/gl.js');
  const canvas = document.querySelector('canvas');
  const painter = connect(canvas);
  const module = await WebAssembly.compileStreaming(fetch('/web.wasm'));
  const log = [];
  for (const { module: from, name } of WebAssembly.Module.imports(module)) {
    if (from !== 'mosaic_gl' || !painter.imports[name]) log.push(`wrong: there is no ${from} ${name}`);
  }
  if (log.length) return log;

  // A program can start without WebGL 2, and hears that there is none. This canvas is used for something else.
  const taken = document.createElement('canvas');
  taken.getContext('2d');
  const { exports: without } = await WebAssembly.instantiate(module, { mosaic_gl: connect(taken).imports });
  const length = without.start();
  const said = new TextDecoder().decode(new Uint8Array(without.memory.buffer, without.text(), length));
  if (!said.startsWith('error: ')) log.push(`wrong: without WebGL 2 it says "${said}"`);

  const { exports } = await WebAssembly.instantiate(module, { mosaic_gl: painter.imports });
  painter.memory = exports.memory;
  const say = (length) => {
    const text = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, exports.text(), length));
    log.push(text);
    return text;
  };

  // The canvas has to show what the software renderer paints.
  const shows = (width, height, before, now) => {
    if (say(exports.frame(width, height, before, now)).startsWith('error')) return;
    const copy = new OffscreenCanvas(width, height).getContext('2d');
    copy.drawImage(canvas, 0, 0);
    const is = copy.getImageData(0, 0, width, height).data;
    const right = new Uint8Array(exports.memory.buffer, exports.pixels(), 4 * width * height);
    let far = 0;
    for (let i = 0; i < right.length; i++) far = Math.max(far, Math.abs(is[i] - right[i]));
    log.push(`${far <= 2 && canvas.width === width ? 'ok' : 'wrong'} canvas of ${width} by ${height}: ${far}`);
  };
  const frames = () => {
    shows(320, 240, 0, 40);
    for (let x = 40; x < 240; x += 37) shows(320, 240, x, x + 37);
    shows(401, 299, 0, 200);
    shows(401, 299, 200, 30);
  };

  say(exports.start());
  say(exports.distances());
  for (let i = 0; ; i++) {
    const length = exports.scene(i);
    if (length === 0) break;
    say(length);
  }
  for (let i = 0; ; i++) {
    const length = exports.texture(i);
    if (length === 0) break;
    say(length);
  }
  for (let i = 0; ; i++) {
    const length = exports.program(i);
    if (length === 0) break;
    say(length);
  }
  for (let i = 0n; i < 5n; i++) say(exports.random_pictures(1n + 40n * i, 40n));
  for (let i = 0; i < pictures; i += 100) say(exports.random_calls(BigInt(first + i), BigInt(Math.min(100, pictures - i))));
  frames();

  // The graphics processor is taken away, and comes back, several times.
  const gl = canvas.getContext('webgl2');
  const extension = gl.getExtension('WEBGL_lose_context');
  const event = (name) => new Promise((done) => canvas.addEventListener(name, done, { once: true }));
  const fails = (text, what) => {
    if (!text.startsWith('error: ')) log.push(`wrong: ${what}`);
  };
  fails(say(exports.second()), 'two of them paint the same canvas');
  for (let i = 0; i < 5; i++) {
    const lost = event('webglcontextlost');
    extension.loseContext();
    // It may be noticed at once, or after the event.
    if (i % 2) await lost;
    fails(say(exports.frame(401, 299, 30, 60)), 'a lost context is not noticed');
    fails(say(exports.start()), 'something starts without a context');
    if (i % 2 === 0) await lost;
    const restored = event('webglcontextrestored');
    // Not in the same task as the event before.
    setTimeout(() => extension.restoreContext(), 50);
    await restored;
    say(exports.start());
    frames();
  }

  // It goes and comes back while the program does nothing. What the program had made is gone all the same.
  const [lost, restored] = [event('webglcontextlost'), event('webglcontextrestored')];
  extension.loseContext();
  await lost;
  setTimeout(() => extension.restoreContext(), 50);
  await restored;
  fails(say(exports.frame(401, 299, 30, 60)), 'it is not noticed that everything is gone');
  say(exports.start());
  say(exports.scene(0));
  frames();
  return log;
}

(async () => {
  const server = http.createServer((request, response) => {
    const file = files[request.url];
    response.writeHead(file ? 200 : 404, { 'content-type': file?.[0] ?? 'text/plain' });
    response.end(file?.[1]());
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const software = '--use-angle=swiftshader --enable-unsafe-swiftshader';
  const args = (process.env.MOSAIC_CHROME_ARGS ?? software).split(' ').filter(Boolean);
  const browser = await chromium.launch({ args, executablePath: process.env.MOSAIC_CHROME });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (error) => errors.push(`${error}`));
    page.on('console', (message) => errors.push(message.text()));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    const log = await page.evaluate(test, { pictures, first });
    console.log(log.join('\n'));
    if (errors.length) console.log(`The browser says:\n${errors.join('\n')}`);
    const bad = log.filter((line) => line.startsWith('wrong'));
    const expected = log.filter((line) => line.startsWith('error')).length === 12;
    console.log(`Chromium ${browser.version()}: ${bad.length || !expected ? 'failed' : 'passed'}`);
    process.exitCode = bad.length || !expected ? 1 : 0;
  } finally {
    await browser.close();
    server.close();
  }
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
