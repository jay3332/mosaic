import assert from 'node:assert/strict';
import { test } from 'node:test';
import { preview } from '../page/fixes.js';

/** `-gone-` and `+new+`. @param {string} text @param {{ from: number, to: number, text: string }[]} edits */
const show = (text, edits) => {
  const { lines, more } = preview(text, edits);
  return { lines: lines.map(parts => parts.map(({ kind, text }) => kind === 'gone' ? `-${text}-` : kind === 'new' ? `+${text}+` : text).join('')), more };
};

test('the line with what goes and what comes', () => {
  assert.deepEqual(show('a\n  Text(widht: 3)\nb', [{ from: 9, to: 14, text: 'width' }]), { lines: ['Text(-widht-+width+: 3)'], more: 0 });
});
test('long lines are cut around the change', () => {
  const [line] = show(`${'a'.repeat(100)}X${'b'.repeat(100)}`, [{ from: 100, to: 101, text: 'Y' }]).lines;
  assert.equal(line, `…${'a'.repeat(28)}-X-+Y+${'b'.repeat(28)}…`);
});
test('several changes in a line are in one line, in any order, and others are counted', () => {
  const text = 'a b\nc\nd\ne\nf', edits = [{ from: 2, to: 3, text: 'B' }, { from: 0, to: 1, text: 'A' }, ...[4, 6, 8, 10].map(from => ({ from, to: from + 1, text: '!' }))];
  assert.deepEqual(show(text, edits), { lines: ['-a-+A+ -b-+B+', '-c-+!+', '-d-+!+'], more: 2 });
});
test('several lines become one', () => {
  assert.deepEqual(show('match x {\n}', [{ from: 9, to: 9, text: '\n  case a => 1\n  case b => 2' }]), { lines: ['match x {+case a => 1 … case b => 2+'], more: 0 });
  assert.deepEqual(show('a\n\nb', [{ from: 1, to: 2, text: '' }]), { lines: ['a-↵-'], more: 0 });
});
