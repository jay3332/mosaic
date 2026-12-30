// Compares what highlight.js makes of Mosaic with the TextMate grammar.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import hljs from 'highlight.js/lib/core';
import { differences, files, isWord, read, textmateKinds } from '../textmate/test/kinds.mjs';
import mosaic from './mosaic.js';

hljs.registerLanguage('mosaic', mosaic);

const ENTITIES = { '&lt;': '<', '&gt;': '>', '&amp;': '&', '&quot;': '"', '&#x27;': "'" };

const highlight = text => hljs.highlight(text, { language: 'mosaic', ignoreIllegals: false }).value;

/** The text of the HTML and the kind of each of its characters. */
function fromHtml(html) {
  const open = [];
  const kinds = [];
  let text = '';
  for (const [part, classes] of html.matchAll(/<span class="([^"]*)">|<\/span>|&[^;]+;|[^<&]+/g)) {
    if (classes) {
      open.push(classes.split(' ')[0].replace('hljs-', ''));
    } else if (part === '</span>') {
      open.pop();
    } else {
      const plain = ENTITIES[part] ?? part;
      text += plain;
      const around = open.findLast(c => c === 'comment' || c === 'string' || c === 'subst');
      const kind = around === 'comment' ? 'c' : around === 'string' ? 's'
        : open.at(-1) === 'keyword' && isWord(plain) ? 'k' : ' ';
      for (let i = 0; i < plain.length; i++) kinds.push(kind);
    }
  }
  assert.equal(open.length, 0);
  return { text, kinds };
}

/** Names have no color of their own everywhere, and `$` belongs to the name after it. */
const same = (actual, expected) => actual === (expected === 'n' ? ' ' : expected);

test('finds the comments, strings and keywords', async t => {
  for (const file of files) {
    await t.test(file, async () => {
      const source = read(file);
      const { text, kinds } = fromHtml(highlight(source));
      assert.equal(text, source);
      assert.deepEqual(differences(file, text, kinds, await textmateKinds(text), same), []);
    });
  }
});

test('gives each part its class', () => {
  const cases = {
    'property size: px = 4px': 'keyword attr type number',
    'state.count = state': '',
    'when hovered { set radius = 2px }': 'keyword keyword number',
    'on change(v) => set(v)': 'keyword title.function title.function',
    'on submit => event is none': 'keyword title.function keyword literal',
    'Button("Go $name", kind: .primary)': 'title.class string subst attr variable.constant',
    'case .failed(_) => none': 'keyword variable.constant literal',
    'a.b.first == .first': 'variable.constant',
    'let c = #1a73e8': 'keyword number',
    '0xc2..0xdf': 'number number',
    '1..9': 'number number',
    'struct Point { x: T }': 'keyword title.class attr type',
    'func area() -> float': 'keyword title.function type',
    'func b(r: Row) -> Bytes? count: size(r) free: "f"':
      'keyword title.function attr type type keyword title.function keyword string',
    'f(out count: A, out free: B)': 'title.function keyword attr type keyword attr type',
    'func +(b: A) -> A': 'keyword title.function attr type type',
    'func !() -> A = a & b': 'keyword title.function type',
    "'\\u{41}' + self.x": 'string variable.language',
    '"text".count': 'string',
  };
  for (const [source, expected] of Object.entries(cases)) {
    const found = [...highlight(source).matchAll(/class="([^"]*)"/g)]
      .map(([, c]) => c.replace(/^hljs-/, '').replace(/ (\w+)_$/, '.$1'));
    assert.equal(found.join(' '), expected, source);
  }
});

test('code that isn\'t finished doesn\'t color the lines after it', () => {
  for (const line of ['let a = "text', 'let a = "text ${b', "let a = '", 'let a = "${f(}"', 'f(a, [b, {']) {
    const html = highlight(`${line}\nfunc f() -> int = 1 // one`);
    assert.match(html, /<span class="hljs-keyword">func<\/span>/, line);
    assert.match(html, /<span class="hljs-comment">\/\/ one<\/span>/, line);
  }
});

test('stays fast on text that never closes', () => {
  for (const piece of ['/*', '"${', '"', '"""${', '{"', '${"', '/* */', '(<', 'a<b ', '\\"', "'"]) {
    // The time of the processor, because the machine can be busy. What looks to the end of the text from each piece takes more.
    const start = process.cpuUsage();
    highlight(piece.repeat(20_000));
    const { user, system } = process.cpuUsage(start);
    const time = (user + system) / 1000;
    assert.ok(time < 3000, `${piece} took ${Math.round(time)} ms`);
  }
});
