// Runs a module in a page of Chromium: `node page.mjs project script.mjs`. The page can load the packages of the project by
// their names, and nothing from elsewhere. The module calls `end(code, text)`, which is what this program does then.
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { existsSync, readdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { extname, join, sep } from 'node:path';

const [, , folder, script] = process.argv;
const project = realpathSync(folder);
const { chromium } = createRequire(import.meta.url)('playwright');

/** The path of `exports` for a page. */
const target = value => {
  if (typeof value === 'string') return value;
  for (const key in value) if (['browser', 'module', 'import', 'default'].includes(key)) {
    const found = target(value[key]);
    if (found) return found;
  }
};
const imports = {};
const modules = join(project, 'node_modules');
for (const name of readdirSync(modules).flatMap(it => it[0] === '@' ? readdirSync(join(modules, it)).map(own => `${it}/${own}`) : [it])) {
  const file = join(modules, name, 'package.json');
  if (!existsSync(file)) continue;
  const { exports, module, main } = JSON.parse(readFileSync(file, 'utf8'));
  const path = exports ? target(exports['.'] ?? exports) : module ?? main ?? 'index.js';
  if (path) imports[name] = `/node_modules/${name}/${path.replace(/^\.\//, '')}`;
}

const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.cjs': 'text/javascript', '.json': 'application/json', '.css': 'text/css' };
const server = createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url, 'http://x').pathname);
  if (path === '/') {
    response.setHeader('content-type', 'text/html');
    return response.end(`<!DOCTYPE html><meta charset="utf-8"><script type="importmap">${JSON.stringify({ imports })}</script>
<div id="place" style="width: 400px; height: 300px"></div><canvas id="canvas" width="400" height="300"></canvas>`);
  }
  let file;
  try { file = realpathSync(join(project, path)) } catch {}
  if (!file?.startsWith(project + sep) || !statSync(file).isFile()) return response.writeHead(404).end();
  let text = readFileSync(file, extname(file) in types ? 'utf8' : undefined);
  // A page can't load older packages without help. This is what tools make of them.
  const isOld = path.includes('/node_modules/') && /\.c?js$/.test(path) && !/^\s*(import|export)\b/m.test(text) && /\bexports\b/.test(text);
  if (isOld) {
    const names = new Set([...text.matchAll(/\bexports\.([\w$]+)\s*=/g)].map(it => it[1]));
    names.delete('default');
    text = `const module = { exports: {} };\n(function (module, exports) {\n${text}\n}).call(globalThis, module, module.exports);\nexport default module.exports;\n`
      + [...names].map(name => `const _${name} = module.exports.${name}; export { _${name} as ${name} };\n`).join('');
  }
  response.setHeader('content-type', types[extname(file)] ?? 'application/octet-stream');
  response.end(text);
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
const page = await browser.newPage();
await page.route(url => url.origin !== origin && !['data:', 'blob:'].includes(url.protocol), route => route.abort());
const ended = new Promise(done => page.exposeFunction('end', (code, text) => done([code, text])).then(async () => {
  page.on('pageerror', error => done([1, `the page failed: ${error.stack ?? error}`]));
  await page.goto(origin);
  await page.evaluate(path => { import(path).catch(e => globalThis.end(3, String(e?.message ?? e).split('\n')[0])) }, `/${script}`);
}));
const late = new Promise(done => setTimeout(() => done([3, 'it takes too long']), 90000));
const [code, text] = await Promise.race([ended, late]);
process.stdout.write(text);
await browser.close();
process.exit(code);
