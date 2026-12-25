// What the page uses, on a thread of Node: promises, questions that are out of date, stops and new starts.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, test } from 'node:test';
import { start } from '../compiler/index.js';
import { Worker } from './thread.mjs';

// `fetch` in Node has no files.
const module = readFileSync(new URL('../mosaic.wasm', import.meta.url));
const address = `data:application/wasm;base64,${module.toString('base64')}`;
const open = [], begin = options => {
  const threads = [];
  const compiler = start({ address, worker: () => (threads.push(new Worker(new URL('../compiler/worker.js', import.meta.url))), threads.at(-1)), ...options });
  open.push(compiler);
  return { compiler, threads };
};
after(() => open.forEach(compiler => compiler.close()));
const main = text => ({ 'main.mos': text }), kind = kind => error => error.kind === kind || assert.fail(`${error.kind}: ${error.message}`);

test('questions and answers', async () => {
  const { compiler } = begin();
  assert.equal((await compiler.ready).interface, 1);
  const text = 'const  a = wrod\nexport const word = 1\n';
  const { diagnostics: [problem] } = await compiler.check(main(text));
  assert.equal(problem.code, 'name.unknown');
  assert.equal((await compiler.apply(main(text), problem.fixes[0])).changed[0].text, text.replace('wrod', 'word'));
  assert.equal((await compiler.format(main(text))).changed[0].text, 'const a = wrod\nexport const word = 1\n');
  assert.equal((await compiler.outline(main(text))).files[0].declarations.length, 2);
  assert.equal((await compiler.explain('name.unknown')).severity, 'error');
  assert.ok((await compiler.fix(main(text), { likely: true })).fixed.length);
  assert.equal((await compiler.compile(main('export const a = 1\n'))).ok, false);
  assert.ok((await compiler.check({ 'main.mos': 'import a.b.{c}\nexport const d = c\n', 'a/b.mos': 'export const c = 1\n' })).ok);
  await assert.rejects(compiler.check({ 'main.txt': '' }), kind('question'));
  await assert.rejects(compiler.explain('no.such'), kind('question'));
  assert.ok((await compiler.check(main(''))).ok);
});

test('only the last check counts', async () => {
  const { compiler } = begin(), found = [];
  for (let i = 0; i < 20; i++) found.push(compiler.check(main(`const a = b${i}\n`)));
  const other = compiler.format(main('const  a = 1\n')), outline = compiler.outline(main('const a = 1\n'));
  const all = await Promise.all(found);
  assert.ok(all.slice(0, -1).every(answer => answer === undefined));
  assert.match(all.at(-1).diagnostics[0].message, /`b19`/);
  // The others aren't in its way.
  assert.equal((await other).changed.length, 1);
  assert.equal((await outline).files.length, 1);
});

test('what somebody waits for comes first, and only the last question of a kind counts', async t => {
  const { compiler } = begin(), said = [];
  if (!(await compiler.ready).requests.includes('ask')) return t.skip('mosaic.wasm has no `ask`');
  const text = 'func add(a: int) -> int = a\nconst b = add(1)\n', position = { line: 1, character: 11 }, about = { textDocument: { uri: 'play:///main.mos' }, position };
  /** @param {string} name @param {Promise<any>} asked */
  const note = async (name, asked) => {
    const answer = await asked;
    if (answer !== undefined) said.push(name);
    return answer;
  };
  const all = [note('outline', compiler.outline(main(text))), note('check', compiler.check(main(text))), note('old hover', compiler.ask(main(text), 'textDocument/hover', about)), note('hover', compiler.ask(main(text), 'textDocument/hover', about)),
    note('definition', compiler.ask(main(text), 'textDocument/definition', about)), note('one', compiler.ask(main(text), 'textDocument/completion', about, { isLast: false })), note('two', compiler.ask(main(text), 'textDocument/completion', about, { isLast: false }))];
  const [, , , hover, [definition]] = await Promise.all(all);
  // The first one was on its way already.
  assert.deepEqual(said, ['outline', 'hover', 'definition', 'one', 'two', 'check']);
  assert.match(hover.contents.value, /func add/);
  assert.deepEqual(definition.range.start, { line: 0, character: 5 });
  // An answer that is an error is none.
  assert.equal(await compiler.ask(main(text), 'textDocument/nothing', {}), undefined);
});

test('after a stop it goes on', async () => {
  const { compiler, threads } = begin();
  await assert.rejects(compiler.stop(), error => kind('stopped')(error) && /somebody asked for it/.test(error.message));
  const waiting = [compiler.check(main('const a = b\n')), compiler.stop(), compiler.format(main('const  a = 1\n'))];
  assert.equal((await waiting[0]).errors, 1);
  await assert.rejects(waiting[1], kind('stopped'));
  assert.equal((await waiting[2]).changed.length, 1);
  assert.equal(threads.length, 1);
});

test('what takes too long is ended', async () => {
  const { compiler, threads } = begin({ longest: 400 });
  await compiler.ready;
  const long = Array.from({ length: 60_000 }, (_, i) => `export func f${i}(a: List<int>) -> List<int> = a.map(x => x + ${i})\n`).join('');
  const waiting = [compiler.fix(main(long)), compiler.format(main('const  a = 1\n'))];
  await assert.rejects(waiting[0], kind('time'));
  assert.equal((await waiting[1]).changed.length, 1);
  assert.equal(threads.length, 2);
});

test('what takes much longer than usual is given up for a newer one', async () => {
  let threads = 0;
  // It answers at once, but never to this program.
  const worker = () => {
    const thread = { terminate() {}, postMessage: ({ id, question }) => question?.files?.[0].text === 'loop' || setTimeout(() => thread.onmessage({ data: id ? { id, answer: { ok: true, interface: 1 } } : { module: {} } })) };
    threads++;
    return thread;
  };
  const { compiler } = begin({ worker });
  assert.ok((await compiler.show(main(''))).ok);
  const old = compiler.show(main('loop')), begun = performance.now();
  assert.ok((await compiler.show(main('corrected'))).ok);
  assert.equal(await old, undefined);
  assert.ok(performance.now() - begun < 5000);
  assert.equal(threads, 2);
});

test('says how much of the module is there', async () => {
  const heard = [], { compiler } = begin({ progress: bytes => heard.push(bytes) });
  await compiler.ready;
  assert.equal(heard.at(-1), module.length);
  assert.ok(heard.every((bytes, i) => i === 0 || bytes > heard[i - 1]));
});

test('a server that does not know what the module is', async () => {
  const { compiler } = begin({ address: address.replace('application/wasm', 'text/plain') });
  assert.equal((await compiler.ready).interface, 1);
});

test('what cannot start says so', async () => {
  const { compiler } = begin({ address: 'data:application/wasm;base64,AAAA' });
  const waiting = compiler.check(main(''));
  await assert.rejects(compiler.ready, kind('start'));
  await assert.rejects(waiting, kind('start'));
  await assert.rejects(compiler.check(main('')), kind('start'));
});

test('closing ends everything', async () => {
  const { compiler } = begin(), waiting = compiler.check(main(''));
  compiler.close();
  await assert.rejects(waiting, kind('closed'));
  await assert.rejects(compiler.check(main('')), kind('closed'));
});
