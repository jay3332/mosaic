// Runs generated programs in Chromium, or in the browser that `MOSAIC_ENGINE` names: `firefox`, `webkit` or `safari`. See `driver.mjs`.
// `node run.mjs tests <folder> [part of a name]`: every test of a program that was built with `Entry::Tests`, each in a page of its own.
// `node run.mjs logs <folder>...`: the same for many programs, and gives everything as JSON: `[folder, [[name, error or null, printed lines], ...]]`, a line for each.
// `node run.mjs open <folder>...`: opens programs, and says what their consoles do. With `PICTURES=<folder>` it takes a picture of each.
import { createServer } from 'node:http';
import { createReadStream, existsSync, mkdirSync, readFileSync, statSync } from 'node:fs';
import { basename, extname, join, resolve, sep } from 'node:path';
import { WATCH, launch } from './driver.mjs';

const KINDS = {
  '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.map': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.wasm': 'application/wasm',
};

/** A server for one folder. A place without a file gets the first page. `early` is a script that runs before anything else in a page. */
export const serve = async (folder, early = '') => {
  early = WATCH + (early && `<script>${early}</script>`);
  const root = resolve(folder), server = createServer((request, answer) => {
    const path = decodeURIComponent(request.url.split('?')[0]);
    if (path === '/tests') return answer.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><body style="margin:0">');
    let file = resolve(join(root, path));
    if (file !== root && !file.startsWith(root + sep)) return answer.writeHead(403).end();
    const isFolder = file !== root && existsSync(file) && statSync(file).isDirectory();
    if (isFolder && !path.endsWith('/')) return answer.writeHead(301, { location: path + '/' }).end();
    if (isFolder) file = join(file, 'index.html');
    else if (path.endsWith('/') || !existsSync(file) && !extname(path)) file = join(root, 'index.html');
    if (!existsSync(file)) return answer.writeHead(404).end();
    answer.writeHead(200, { 'content-type': KINDS[extname(file)] || 'application/octet-stream' });
    if (early && file.endsWith('.html')) answer.end(readFileSync(file, 'utf8').replace(/<head[^>]*>|(?=<script)/, found => found + early));
    else createReadStream(file).pipe(answer);
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  return { address: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
};

/** A page that reaches nothing but its own server. */
export const open = async (browser, address, options) => {
  const page = await browser.newPage(options), problems = [];
  await page.route(url => /^(http|ws)/.test(url.protocol) && !url.href.startsWith(address), route => route.abort());
  page.on('console', message => {
    // Firefox's own remarks about scripts and WebGL are none of the program.
    if (/^(error|warning)$/.test(message.type()) && !message.text().startsWith('[JavaScript Warning:')) problems.push(`${message.type()}: ${message.text()}`);
  });
  page.on('pageerror', error => problems.push(String(error.stack || error).replaceAll(address, '').split('\n').slice(0, 6).join('\n    ')));
  return { page, problems };
};

/** Runs the tests with these numbers, one after the other in one page, each in a frame of its own. Gives a list of `[name, error or nothing, printed lines]`. */
export const runTests = async (browser, address, part = '') => {
  const { page, problems } = await open(browser, address, { viewport: { width: 1280, height: 800 } }), results = [];
  await page.goto(address + '/tests');
  const names = await page.evaluate(async () => {
    const frame = document.createElement('iframe');
    frame.src = '/';
    await new Promise(done => { frame.onload = done; document.body.append(frame) });
    return (frame.contentWindow.program?.tests || []).map(test => test[0]);
  });
  if (!names.length) results.push(['the program starts', problems.join('\n') || 'there are no tests']);
  for (const [i, name] of names.entries()) {
    if (!name.includes(part)) continue;
    problems.length = 0;
    const [error, printed] = await page.evaluate(async i => {
      document.body.textContent = '';
      const frame = document.createElement('iframe');
      frame.src = '/';
      frame.style.cssText = 'position:fixed;top:0;left:0;border:0;width:1280px;height:800px';
      await new Promise(done => { frame.onload = done; document.body.append(frame) });
      const { program: { tests, runTest }, console } = frame.contentWindow, [, test, given] = tests[i], printed = [];
      console.log = text => { printed.push(text) };
      const late = new Promise(done => setTimeout(done, 20000, 'it takes longer than 20 seconds'));
      // Only Chromium has the message in the stack.
      const say = error => error?.stack && !error.stack.includes(error.message) ? `${error}\n${error.stack}` : String(error?.stack || error);
      const ended = runTest(test, given).then(() => null, error => say(error).replaceAll(location.origin, '').split('\n').slice(0, 8).join('\n    '));
      return [await Promise.race([ended, late]), printed];
    }, i).catch(error => [String(error), []]);
    results.push([name, error || problems.join('\n') || null, printed]);
    if (error && process.env.SHOW) console.log(await page.frames().at(-1).evaluate(() => document.body.innerText).catch(String));
  }
  await page.close();
  return results;
};

const main = async ([what, ...args]) => {
  const browser = await launch();
  let failures = 0;
  if (what === 'tests') {
    const [folder, part] = args, { address, close } = await serve(folder), results = await runTests(browser, address, part);
    for (const [name, error] of results) if (error) failures++, console.log(`FAILED ${name}\n    ${error}`);
    console.log(`${results.length - failures} of ${results.length} tests`);
    close();
  } else if (what === 'logs') for (const folder of args) {
    const { address, close } = await serve(folder);
    console.log(JSON.stringify([folder, await runTests(browser, address)]));
    close();
  } else if (what === 'open') for (const folder of args) {
    const { address, close } = await serve(folder), { page, problems } = await open(browser, address, { viewport: { width: 900, height: 700 } });
    await page.goto(address + '/').then(() => page.waitForTimeout(+process.env.WAIT || 500)).catch(error => problems.push(String(error)));
    if (process.env.PICTURES) {
      mkdirSync(process.env.PICTURES, { recursive: true });
      await page.screenshot({ path: join(process.env.PICTURES, basename(resolve(folder)) + '.png') });
    }
    const count = await page.evaluate(() => document.querySelectorAll('body *').length).catch(() => 0);
    if (problems.length || !count) failures++;
    console.log(`${basename(resolve(folder))}: ${count} elements`);
    for (const problem of new Set(problems)) console.log('    ' + problem);
    await page.close();
    close();
  } else {
    console.log('node run.mjs tests <folder> [part of a name], node run.mjs logs <folder>..., or node run.mjs open <folder>...');
    failures = 1;
  }
  await browser.close();
  process.exitCode = failures ? 1 : 0;
};
if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) await main(process.argv.slice(2));
