// The colors: the same as Prism gives with the same grammar, and the same line by line as for a whole file.
// Prism is an npm package: `NODE_PATH=<folder with prismjs> node --test test/colors.test.mjs`. Without it that part is skipped.
import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { color, colorAgain, colorLines, isPlain, kinds } from '../page/colors.js';
import grammar from '../made/grammar.js';

const root = fileURLToPath(new URL('../../', import.meta.url));
const files = ['std/**/*.mos', 'examples/**/*.mos', 'editors/textmate/test/fixtures/**/*.mos', 'playground/programs/*.mos'].flatMap(pattern => globSync(pattern, { cwd: root }).sort());
const read = file => readFileSync(root + file, 'utf8');

let Prism;
try {
  Prism = createRequire(import.meta.url)('prismjs');
} catch {}

/** The kind of each character. */
const letters = (text, pieces) => {
  const all = Array(text.length).fill(' ');
  let at = 0;
  for (const { kind, from, to } of pieces) {
    assert.ok(from >= at && to > from && to <= text.length, `${at} ${from} ${to}`);
    all.fill(kind || ' ', from, to);
    at = to;
  }
  return all.join('');
};
const line = (text, at) => `line ${text.slice(0, at).split('\n').length}: ${text.slice(text.lastIndexOf('\n', at - 1) + 1).split('\n')[0]}`;
const same = (file, text, a, b) => {
  for (let i = 0; i < text.length; i++) if (a[i] !== b[i] && text[i].trim()) assert.fail(`${file}, ${line(text, i)}: "${a[i]}" and not "${b[i]}" at ${text.slice(i, i + 10)}`);
};

test('gives what Prism gives', { skip: !Prism && 'there is no Prism' }, () => {
  const kindOf = ({ type }) => kinds[type] ?? '';
  const flat = (tokens, around, all = []) => {
    for (const token of tokens) {
      if (typeof token === 'string') all.push((around || ' ').repeat(token.length));
      else if (Array.isArray(token.content)) flat(token.content, kindOf(token), all);
      else all.push((kindOf(token) || around || ' ').repeat(token.content.length));
    }
    return all;
  };
  assert.ok(files.length > 20);
  for (const file of files) {
    const text = read(file);
    same(file, text, letters(text, color(text)), flat(Prism.tokenize(text, grammar), '').join(''));
  }
});

test('gives the same line by line', () => {
  let plain = 0;
  for (const file of files) {
    const text = read(file), lines = text.split('\n'), whole = letters(text, color(text));
    same(file, text, colorLines(lines).map((pieces, i) => letters(lines[i], pieces)).join('\n'), whole);
    if (isPlain(text)) plain++;
  }
  assert.ok(plain > 10 && plain < files.length, `${plain} of ${files.length}`);
});

test('gives the same after changes as for the whole', () => {
  let seed = 11, few = 0, runs = 0;
  const plain = lines => lines.map(line => [...line]);
  const random = n => (seed = seed * 48271 % 2147483647) % n;
  const parts = ['/*', '*/', '"""', '"', '// ', '}', '${', 'state a = 1', '', '  Text("a $b ${c}")', '/* a */', 'case x', "'", '\n', 'a\n\nb', '"""\na ${\nb\n} c'];
  for (const file of ['examples/todo.mos', 'std/core/style.mos', 'editors/textmate/test/fixtures/strings.mos', 'editors/textmate/test/fixtures/unfinished/code.mos']) {
    const lines = read(file).split('\n').slice(0, 150), pieces = colorLines(lines);
    for (let i = 0; i < 400; i++) {
      if (lines.length < 20) lines.push(...lines.map(() => 'a'), '}'), pieces.splice(0, Infinity, ...colorLines(lines));
      const first = random(lines.length), gone = Math.min(random(4) + 1, lines.length - first), put = random(2) ? parts[random(parts.length)].split('\n') : [(lines[first] ?? '').slice(0, random(20)) + parts[random(parts.length)] + (lines[first] ?? '').slice(random(20))];
      const before = structuredClone(pieces), old = pieces.slice(first, first + gone), oldText = lines.splice(first, gone, ...put).join('\n');
      const { from, to } = colorAgain(lines, pieces, first, put.length, old, oldText);
      const whole = colorLines(lines);
      assert.deepEqual(pieces, whole, JSON.stringify([file, i, put]));
      assert.deepEqual(pieces.map(line => !!line.inside), whole.map(line => !!line.inside));
      // Those that it doesn't name are as they were.
      assert.deepEqual(plain(pieces.slice(0, from)), plain(before.slice(0, from)));
      assert.deepEqual(plain(pieces.slice(to)), plain(before.slice(to - put.length + gone)));
      runs++;
      if (to - from === put.length) few++;
    }
  }
  assert.ok(few > runs / 2, `${few} of ${runs}`);
});

test('what is not finished stays in its line', () => {
  for (const line of ['let a = "text', 'let a = "text ${b', "let a = '", 'let a = "${f(}"', 'f(a, [b, {']) {
    const [, second] = colorLines([line, 'func f() -> int = 1 // one']);
    assert.equal(second[0].kind, 'k', line);
    assert.equal(second.at(-1).kind, 'c', line);
  }
});

test('stays fast on the longest programs that an address can have', () => {
  for (const piece of ['a<', 'a<\n', '/* */ a<\n', '1 ', 'component ', 'state \t \n/**/', '"${', '/*\n', '(<\n/**/', '. \n/**/', '<\n/**/']) {
    const start = performance.now();
    colorLines(piece.repeat(300_000 / piece.length).split('\n'));
    const time = performance.now() - start;
    assert.ok(time < 6000, `${piece} took ${Math.round(time)} ms`);
  }
  // Very many lines at once.
  const lines = Array(140_001).fill('a'), pieces = colorLines(['a']);
  colorAgain(lines, pieces, 0, 140_000, [pieces[0]], 'a');
  assert.equal(pieces.length, 140_000);
  // Only the long line has no colors.
  assert.deepEqual(colorLines(['1 '.repeat(5000), 'func f() -> int = 1']).map(line => line.length > 3), [false, true]);
});

test('stays fast on text that never closes', () => {
  for (const piece of ['/*', '"${', '"', '"""${', '{"', '${"', '/* */', '(<', 'a<b ', '\\"', "'", '\n', '// "', '"//']) {
    const start = performance.now();
    colorLines(piece.repeat(2000).split('\n'));
    const time = performance.now() - start;
    assert.ok(time < 3000, `${piece} took ${Math.round(time)} ms`);
  }
});
