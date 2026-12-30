// `node cards.mjs <folder> <how> <number>...`: runs the functions with these numbers of the module `app.js` in Chromium, whose WebGPU computes with the processor,
// and gives as a line of JSON for each what it prints, how it ends, and how often a worker sent something to the card. `how` is `right`, or `none`: there is no card,
// or `lost`: it is lost with the third thing that it gets, or `full`: it has no memory for lists.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const [, , folder, how, ...numbers] = process.argv;
// Stands before the script of each worker.
const WATCH = `{
  const say = new BroadcastChannel('card'), how = '${how}';
  if (how === 'none') Object.defineProperty(navigator, 'gpu', { value: undefined });
  else if (navigator.gpu) {
    const { submit } = GPUQueue.prototype, { requestDevice } = GPUAdapter.prototype, { createBuffer } = GPUDevice.prototype;
    let device, count = 0;
    GPUAdapter.prototype.requestDevice = async function (what) { return device = await requestDevice.call(this, what) };
    GPUQueue.prototype.submit = function (all) { say.postMessage(1); if (how === 'lost' && ++count > 2) device.destroy(); return submit.call(this, all) };
    if (how === 'full') GPUDevice.prototype.createBuffer = function (what) { if (what.size > 1000) throw RangeError('no memory'); return createBuffer.call(this, what) };
  }
}
`;
const PAGE = `<!doctype html><script type="module">
import { runs, isOver } from './app.js';
let failed;
const all = { submits: 0 };
new BroadcastChannel('card').onmessage = () => { all.submits++ };
addEventListener('error', e => { e.preventDefault(); failed(e.error) });
addEventListener('unhandledrejection', e => { e.preventDefault(); failed(e.reason) });
window.runCase = async n => {
  const printed = [], before = all.submits;
  console.log = text => { printed.push(text) };
  const end = await new Promise(done => {
    failed = error => done(String(error?.message).split('\\n')[0]);
    try {
      const task = runs[n](), look = () => isOver(task) ? done('ends') : setTimeout(look, 1);
      look();
    } catch (error) { failed(error) }
  });
  await new Promise(done => setTimeout(done, 20));
  return [printed, end, { submits: all.submits - before }];
};
window.hasCard = async () => !!await navigator.gpu?.requestAdapter();
window.isReady = true;
</script>`;
const server = createServer((request, answer) => {
  const [name] = request.url.slice(1).split('?');
  if (!name) return answer.setHeader('Content-Type', 'text/html'), answer.end(PAGE);
  try {
    const text = readFileSync(join(folder, name), 'utf8');
    answer.setHeader('Content-Type', 'text/javascript');
    answer.end(name === 'work.js' ? WATCH + text : text);
  } catch { answer.statusCode = 404, answer.end() }
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const browser = await chromium.launch({ args: ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--disable-gpu-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
try {
  const page = await browser.newPage();
  for (const n of numbers) {
    // A stop ends the program, so each has a page of its own.
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.isReady);
    if (n === numbers[0]) console.log(JSON.stringify(await page.evaluate(() => hasCard())));
    console.log(JSON.stringify(await page.evaluate(n => runCase(n), +n)));
  }
} finally {
  await browser.close();
  server.close();
}
