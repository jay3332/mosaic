// The module by itself: `node build.mjs`, then `node --test test/*.test.mjs`.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { Stopped, open } from '../compiler/module.js';

const module = new WebAssembly.Module(readFileSync(new URL('../mosaic.wasm', import.meta.url)));
const show = new URL('../show.wasm', import.meta.url);
const example = name => readFileSync(new URL(`../../examples/${name}.mos`, import.meta.url), 'utf8');
const files = text => [{ path: 'main.mos', text }];

test('the module needs nothing', () => {
  assert.deepEqual(WebAssembly.Module.imports(module), []);
  const version = open(module).ask({ do: 'version' });
  assert.equal(version.interface, 1);
});

test('a program that runs gets nothing of the browser but painted emoji', { skip: !existsSync(show) && 'there is no show.wasm' }, () => {
  const names = WebAssembly.Module.imports(new WebAssembly.Module(readFileSync(show))).map(({ module, name }) => `${module}.${name}`);
  assert.deepEqual(names.sort(), ['page.paint_sign', 'page.read_sign', 'page.sign_width']);
});

test('every example is all right', () => {
  const compiler = open(module);
  for (const name of ['album', 'chat', 'checkout', 'counter', 'dashboard', 'files', 'hello', 'invite_row', 'kernels', 'pomodoro', 'settings', 'sketch', 'todo']) {
    const found = compiler.ask({ do: 'check', files: files(example(name)) });
    assert.deepEqual(found, { ok: true, errors: 0, warnings: 0, fixable: 0, diagnostics: [] }, name);
    assert.deepEqual(compiler.ask({ do: 'format' }).changed, [], name);
    assert.ok(compiler.ask({ do: 'outline' }).files[0].declarations.length, name);
  }
});

test('places fit the strings of JavaScript', () => {
  const compiler = open(module), text = '// 😀 é\nconst größe: string = "😀" + wrod\nconst word = "a"\n';
  const { diagnostics: [problem] } = compiler.ask({ do: 'check', files: files(text) });
  assert.equal(problem.code, 'name.unknown');
  assert.equal(text.slice(problem.from, problem.to), 'wrod');
  const { changed: [changed] } = compiler.ask({ do: 'apply', edits: problem.fixes[0].edits });
  assert.equal(changed.text, text.replace('wrod', 'word'));
  // Half of a character, which a string can have and a file can't.
  const half = '// \ud83d\nconst a = wrod\n', { diagnostics: [other] } = compiler.ask({ do: 'check', files: files(half) });
  assert.equal(half.slice(other.from, other.to), 'wrod');
});

test('requests of any size', () => {
  const compiler = open(module);
  assert.match(compiler.ask({}).error, /no `do`/);
  assert.match(compiler.ask({ do: 'x'.repeat(10_000_000) }).error, /there is no request/);
  assert.equal(compiler.ask({ do: 'check', files: files('') }).ok, true);
  const text = Array.from({ length: 20_000 }, (_, i) => `export const c${i} = ${i}\n`).join('');
  assert.equal(compiler.ask({ do: 'check', files: files(text) }).ok, true);
});

test('a compiler that has stopped says why, and another one works', () => {
  const compiler = open(module);
  const stops = message => error => error instanceof Stopped && message.test(error.message);
  assert.throws(() => compiler.ask({ do: 'stop' }), stops(/play\.rs:\d+:\d+:\nsomebody asked for it/));
  assert.throws(() => compiler.ask({ do: 'check' }), stops(/somebody asked for it/));
  assert.equal(open(module).ask({ do: 'check', files: files('const a = 1\n') }).errors, 0);
});

test('it can be asked for a long time', () => {
  const compiler = open(module), text = example('todo');
  let before;
  for (let i = 0; i < 300; i++) {
    compiler.ask({ do: 'check', files: files(`${text}// ${i}\nconst name_${i} = ${i}\n`) });
    if (i === 50) before = compiler.memory;
  }
  // Names stay in memory, and nothing else.
  assert.ok(compiler.memory - before < 2 ** 20, `${before}, then ${compiler.memory}`);
});

// The module has a stack of its own next to that of the browser. When it is too small, this stops, and Chromium even loses the whole page.
// The browser's own is about 1 MB in Chromium, and nobody knows it for all others, so half of that has to be enough.
test('the deepest programs fit on half of the usual stack', () => {
  const script = `
    import { existsSync, readFileSync } from 'node:fs';
    import { open } from ${JSON.stringify(new URL('../compiler/module.js', import.meta.url).href)};
    import { deepest } from ${JSON.stringify(new URL('deep.mjs', import.meta.url).href)};
    const compiler = open(new WebAssembly.Module(readFileSync(new URL(${JSON.stringify(new URL('../mosaic.wasm', import.meta.url).href)}))));
    for (const [, text] of deepest(compiler)) for (const what of ['check', 'format', 'outline', 'fix']) compiler.ask({ do: what, files: [{ path: 'main.mos', text }] });
    console.log('all of them');`;
  assert.equal(execFileSync(process.execPath, ['--stack-size=490', '--input-type=module', '-e', script], { encoding: 'utf8' }), 'all of them\n');
});

test('too deep for the stack is a clean stop', () => {
  // A stack of 120 kB, which is far less than browsers have. `browser.test.mjs` has the deepest programs with the stack that there really is.
  const script = `
    import { existsSync, readFileSync } from 'node:fs';
    import { Stopped, open } from ${JSON.stringify(new URL('../compiler/module.js', import.meta.url).href)};
    const module = new WebAssembly.Module(readFileSync(new URL(${JSON.stringify(new URL('../mosaic.wasm', import.meta.url).href)})));
    const check = text => open(module).ask({ do: 'check', files: [{ path: 'main.mos', text }] });
    try {
      check('const a = ' + 'if true { '.repeat(250) + '1' + ' } else { 2 }'.repeat(250));
      console.log('an answer');
    } catch (error) {
      console.log(error instanceof Stopped, error.message);
    }
    console.log(check('const a = b').errors);`;
  const said = execFileSync(process.execPath, ['--stack-size=120', '--input-type=module', '-e', script], { encoding: 'utf8' });
  assert.equal(said, 'true the program is nested too deeply\n1\n');
});
