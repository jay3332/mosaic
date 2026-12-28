// What the keys of the editor do to a text. `|` is the caret, `[` and `]` in the wide form ⟦ ⟧ are the ends of a selection.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { comment, deleteBack, difference, indent, move, newLine, outdent, typeBracket } from '../page/text.js';

const read = shown => {
  const start = shown.search(/[|⟦]/), text = shown.replace(/[|⟦⟧]/g, '');
  return { text, start, end: shown.includes('⟧') ? shown.indexOf('⟧') - 1 : start };
};
const show = (text, start, end) => start === end ? `${text.slice(0, start)}|${text.slice(start)}` : `${text.slice(0, start)}⟦${text.slice(start, end)}⟧${text.slice(end)}`;
/** What comes out of a change, or the same if there is none. */
const after = (shown, change) => {
  const { text, start, end } = read(shown), made = change(text, start, end);
  return made ? show(text.slice(0, made.from) + made.text + text.slice(made.to), made.start, made.end) : shown;
};
const all = (change, cases) => {
  for (const [from, to] of Object.entries(cases)) assert.equal(after(from, change), to, JSON.stringify(from));
};

test('the piece that is different', () => {
  assert.deepEqual(difference('abc', 'abc'), { from: 3, to: 3, text: '' });
  assert.deepEqual(difference('aa', 'aaa'), { from: 2, to: 2, text: 'a' });
  assert.deepEqual(difference('a b c', 'a x c'), { from: 2, to: 3, text: 'x' });
  assert.deepEqual(difference('', 'x'), { from: 0, to: 0, text: 'x' });
  assert.deepEqual(difference('abab', 'ab'), { from: 2, to: 4, text: '' });
  // The caret says which of equal letters is the new one.
  assert.deepEqual(difference('all', 'alll', 2), { from: 1, to: 1, text: 'l' });
  assert.deepEqual(difference('all', 'alll', 3), { from: 2, to: 2, text: 'l' });
  assert.deepEqual(difference('abab', 'ab', 0), { from: 0, to: 2, text: '' });
  assert.deepEqual(difference('a b c', 'a x c', 0), { from: 2, to: 3, text: 'x' });
  assert.deepEqual(difference('a b c d', 'a x c d', 5), { from: 2, to: 3, text: 'x' });
});

test('Tab', () => all(indent, {
  '|a': '  |a',
  'a|b': 'a |b',
  'ab⟦c⟧d': 'ab  |d',
  'a\n⟦b\n\nc⟧\nd': 'a\n⟦  b\n\n  c⟧\nd',
  'a⟦b\nc\n⟧d': '  a⟦b\n  c\n⟧d',
}));

test('Shift and Tab', () => all(outdent, {
  '    a|': '  a|',
  ' |  a': '| a',
  '|a': '|a',
  '  a⟦b\n c\nd⟧': 'a⟦b\nc\nd⟧',
  '\ta|': 'a|',
}));

test('comments', () => {
  all(comment, {
    '  a|b': '  // a|b',
    '  // a|b': '  a|b',
    '|a': '// |a',
    '//a|': 'a|',
    '⟦a\n  b\n\nc⟧': '⟦// a\n//   b\n\n// c⟧',
    '⟦// a\n//   b\n\n// c⟧': '⟦a\n  b\n\nc⟧',
    '⟦// a\nb⟧': '⟦// // a\n// b⟧',
    // Documentation is no code that somebody has put away.
    '/// a|': '// /// a|',
    '|': '|',
  });
});

test('moving lines', () => {
  all((text, start, end) => move(text, start, end, -1), { 'a\nb|c\nd': 'b|c\na\nd', 'a|\nb': 'a|\nb', 'a\n⟦b\nc⟧': '⟦b\nc⟧\na' });
  all((text, start, end) => move(text, start, end, 1), { 'a|\nb\nc': 'b\na|\nc', 'a\nb|': 'a\nb|', '⟦a\n⟧b\nc': 'b\n⟦a\n⟧c' });
});

test('Enter', () => all(newLine, {
  'a|': 'a\n|',
  '  a|b': '  a\n  |b',
  '  a|  b': '  a\n  |b',
  'a {|': 'a {\n  |',
  'a {|}': 'a {\n  |\n}',
  '  f(|)': '  f(\n    |\n  )',
  'x =>  |': 'x =>\n  |',
  '  |': '\n  |',
  '|a': '\n|a',
  '  a|\n  b': '  a\n  |\n  b',
}));

test('brackets and quotes', () => {
  const type = (key, isText = false) => (text, start, end) => typeBracket(text, start, end, key, isText);
  all(type('('), { 'f|': 'f(|)', 'f|a': 'f|a', 'f|)': 'f(|))', '⟦a⟧': '(⟦a⟧)' });
  all(type(')'), { 'f(|)': 'f()|', 'f(g(|)': 'f(g(|)', 'f|': 'f|', '  |': ')|' });
  all(type('}'), { '    |': '  }|', ' a |': ' a |', '|': '|' });
  all(type('"'), { 'f(|)': 'f("|")', 'a|': 'a|', '⟦a⟧': '"⟦a⟧"' });
  all(type('"', true), { '"a|"': '"a"|', '"a|': '"a|' });
  all(type('(', true), { '"a|"': '"a|"' });
  all(type('x'), { '⟦a⟧': '⟦a⟧', 'a|': 'a|' });
});

test('Backspace', () => all(deleteBack, {
  'f(|)': 'f|',
  '    |a': '  |a',
  '   |a': '  |a',
  ' |a': ' |a',
  'a|': 'a|',
  '|': '|',
}));

test('random lines keep what is selected', () => {
  let seed = 7;
  const random = n => (seed = seed * 48271 % 2147483647) % n;
  for (let i = 0; i < 4000; i++) {
    const text = Array.from({ length: random(6) + 1 }, () => ' '.repeat(random(5)) + ['', '// ', '//'][random(3)] + 'abcdef'.slice(0, random(6))).join('\n');
    const [start, end] = [random(text.length + 1), random(text.length + 1)].sort((a, b) => a - b);
    for (const change of [indent, outdent, comment, (...all) => move(...all, 1), (...all) => move(...all, -1)]) {
      const made = change(text, start, end);
      if (!made) continue;
      const now = text.slice(0, made.from) + made.text + text.slice(made.to);
      assert.ok(made.start >= 0 && made.end >= made.start && made.end <= now.length, JSON.stringify([text, start, end, made]));
      if (change !== indent || text.slice(start, end).includes('\n')) assert.equal(now.replace(/[\s/]/g, '').split('').sort().join(''), text.replace(/[\s/]/g, '').split('').sort().join(''));
      // The letters that were selected still are, if whole lines didn't change their beginning.
      const letters = part => part.replace(/[\s/]/g, '');
      if (change === outdent || change === comment) assert.equal(letters(now.slice(made.start, made.end)), letters(text.slice(start, end)), JSON.stringify([text, start, end, now, made]));
    }
  }
});
