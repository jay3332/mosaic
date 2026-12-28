// The programs to begin with are right, and so are the parts of the page that are made from others. `mosaic.wasm` has to be there.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { open } from '../compiler/module.js';
import { make, sizes } from '../page.mjs';

make();
const { examples } = await import('../made/programs.js'), { icons } = await import('../made/icons.js');
const compiler = open(new WebAssembly.Module(readFileSync(new URL('../mosaic.wasm', import.meta.url))));

test('every program is accepted, and the small ones are formatted', () => {
  assert.ok(examples.length > 20);
  for (const { name, text, isSmall } of examples) {
    const files = [{ path: 'main.mos', text }], { diagnostics } = compiler.ask({ do: 'check', files });
    assert.deepEqual(diagnostics.map((/** @type {any} */ { line, message }) => `${name}:${line}: ${message}`), []);
    if (isSmall) assert.deepEqual(compiler.ask({ do: 'format', files }).changed, [], name);
  }
});
test('each one says in a few words what it is about', () => {
  for (const { title, about } of examples) assert.ok(title && about.length < 120, title);
});
test('every icon of the page is there', () => {
  const page = ['index.html', 'page/main.js', 'page/preview.js', 'page/problems.js', 'page/programs.js'].map(file => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8')).join('\n');
  const used = [...page.matchAll(/data-icon="(\w+)"|icon\('(\w+)'\)|setIcon\([^,]*(?:\([^)]*\))?, '(\w+)'\)/g)].map(([, a, b, c]) => a ?? b ?? c);
  assert.ok(used.length > 10);
  for (const name of used) assert.ok(icons[name], name);
});
test('everything that is loaded is there, and the page asks for all of it at once', () => {
  const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8'), named = new Set([...html.replace(/<a [^>]*>/g, '').matchAll(/(?:href|src)="([^":#]+)"/g)].map(([, path]) => path)), files = sizes().map(({ file }) => file);
  for (const path of named) assert.ok(files.includes(path), `there is no ${path}`);
  // The threads load these, and the page loads the drawings when somebody looks at an icon: they are nearly as large as all the rest.
  const later = ['index.html', 'compiler/worker.js', 'compiler/module.js', 'compiler/player.js', 'made/drawings.js'];
  assert.ok(!named.has('made/drawings.js'));
  for (const file of files) assert.ok(named.has(file) || later.includes(file), `${file} isn't in index.html`);
});
