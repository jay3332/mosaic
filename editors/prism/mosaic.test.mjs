// Compares what Prism makes of Mosaic with the TextMate grammar.

import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { differences, files, isWord, read, textmateKinds } from '../textmate/test/kinds.mjs';

const require = createRequire(import.meta.url);
const Prism = require('prismjs');
// As a script of a page, where Prism is a global. The folder is made of ES modules, so it can't be required here.
vm.runInNewContext(readFileSync(new URL('mosaic.js', import.meta.url), 'utf8'), { Prism });

const tokens = text => Prism.tokenize(text, Prism.languages.mosaic);

/** The kind of each character. */
function kindsOf(list, around = '') {
  return list.flatMap(token => {
    if (typeof token === 'string') return Array(token.length).fill(around || ' ');
    const names = [token.type, token.alias].flat();
    const kind = names.includes('comment') ? 'c'
      : names.includes('string') ? 's'
      : token.type === 'interpolation' ? '' : around;
    if (Array.isArray(token.content)) return kindsOf(token.content, kind);
    return Array(token.content.length).fill(kind || (token.type === 'keyword' && isWord(token.content) ? 'k' : ' '));
  });
}

/** Names have no color of their own everywhere, and `$` belongs to the name after it. */
const same = (actual, expected) => actual === (expected === 'n' ? ' ' : expected);

test('finds the comments, strings and keywords', async t => {
  for (const file of files) {
    await t.test(file, async () => {
      const text = read(file);
      assert.deepEqual(differences(file, text, kindsOf(tokens(text)), await textmateKinds(text), same), []);
    });
  }
});

test('gives each part its token', () => {
  const cases = {
    'property size: px = 4px': 'keyword argument class-name number',
    'state.count = state': '',
    'when hovered { set radius = 2px }': 'keyword keyword number',
    'on change(v) => set(v)': 'keyword function-declaration function',
    'on submit => event is none': 'keyword function-declaration keyword constant',
    'Button("Go $name", kind: .primary)': 'class-name string argument enum-case',
    'case .failed(_) => none': 'keyword enum-case constant',
    'a.b.first == .first': 'enum-case',
    'let c = #1a73e8': 'keyword color',
    '0xc2..0xdf': 'number number',
    '1..9': 'number number',
    'struct Point { x: T }': 'keyword declaration argument class-name',
    'func area() -> float': 'keyword function-declaration class-name',
    'func b(r: Row) -> Bytes? count: size(r) free: "f"':
      'keyword function-declaration argument class-name class-name keyword function keyword string',
    'f(out count: A, out free: B)': 'function keyword argument class-name keyword argument class-name',
    'func +(b: A) -> A': 'keyword function-declaration argument class-name class-name',
    'func !() -> A = a & b': 'keyword function-declaration class-name',
    "'\\u{41}' + self.x": 'char self',
    'impl web "map.js"': 'keyword string',
    '"text".count': 'string',
  };
  for (const [source, expected] of Object.entries(cases)) {
    const found = tokens(source).map(t => t.type).filter(t => t && t !== 'operator' && t !== 'punctuation');
    assert.equal(found.join(' '), expected, source);
  }
});

test('code that isn\'t finished doesn\'t color the lines after it', () => {
  for (const line of ['let a = "text', 'let a = "text ${b', "let a = '", 'let a = "${f(}"', 'f(a, [b, {']) {
    const found = tokens(`${line}\nfunc f() -> int = 1 // one`);
    assert.ok(found.some(t => t.type === 'keyword' && t.content === 'func'), line);
    assert.ok(found.some(t => t.type === 'comment' && t.content === '// one'), line);
  }
});

test('stays fast on text that never closes', () => {
  for (const piece of ['/*', '"${', '"', '"""${', '{"', '${"', '/* */', '(<', 'a<b ', '\\"', "'"]) {
    // The time of the processor, because the machine can be busy. What looks to the end of the text from each piece takes more.
    const start = process.cpuUsage();
    tokens(piece.repeat(20_000));
    const { user, system } = process.cpuUsage(start);
    const time = (user + system) / 1000;
    assert.ok(time < 3000, `${piece} took ${Math.round(time)} ms`);
  }
});
