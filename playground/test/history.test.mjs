import assert from 'node:assert/strict';
import { test } from 'node:test';
import { History } from '../page/history.js';

/** A text that is changed as in the editor. */
class Text {
  history = new History;
  text = '';
  time = 0;
  /** @param {number} from @param {number} to @param {string} put @param {'type' | 'compose' | 'change'} [how] */
  change(from, to, put, how = 'type') {
    const old = this.text.slice(from, to), at = from + put.length;
    this.history.add({ from, old, text: put, before: { start: to, end: to }, after: { start: at, end: at } }, how, this.time += 100);
    this.text = this.text.slice(0, from) + put + this.text.slice(to);
  }
  /** @param {string} words */
  type(words) {
    for (const letter of words) this.change(this.text.length, this.text.length, letter);
  }
  /** @param {'undo' | 'redo'} way */
  go(way) {
    const step = this.history[way]();
    if (step) this.text = this.text.slice(0, step.from) + step.text + this.text.slice(step.to);
    return this.text;
  }
}

test('words are undone at once, and after a pause for themselves', () => {
  const text = new Text;
  text.type('abc');
  text.time += 1000;
  text.type('def');
  assert.equal(text.go('undo'), 'abc');
  assert.equal(text.go('undo'), '');
  assert.equal(text.go('undo'), '');
  assert.equal(text.go('redo'), 'abc');
  assert.equal(text.go('redo'), 'abcdef');
  assert.equal(text.go('redo'), 'abcdef');
});

test('each line is a step of its own', () => {
  const text = new Text;
  text.type('a\nb');
  assert.equal(text.go('undo'), 'a\n');
  assert.equal(text.go('undo'), 'a');
  assert.equal(text.go('undo'), '');
});

test('letters that are taken away come back at once, backwards and forwards', () => {
  const text = new Text;
  text.type('abcdef');
  for (let i = 0; i < 3; i++) text.change(text.text.length - 1, text.text.length, '');
  for (let i = 0; i < 2; i++) text.change(0, 1, '');
  assert.equal(text.text, 'c');
  while (text.text !== 'abcdef') {
    const { text: before } = text;
    assert.notEqual(text.go('undo'), before);
  }
  assert.equal(text.go('undo'), '');
});

test('a fix is one step, and new words forget what was undone', () => {
  const text = new Text;
  text.type('abc');
  text.change(0, 3, 'xyz', 'change');
  text.type('!');
  assert.equal(text.go('undo'), 'xyz');
  assert.equal(text.go('undo'), 'abc');
  text.type('d');
  assert.equal(text.go('redo'), 'abcd');
});

test('any changes can be undone to the beginning and made again', () => {
  // The same numbers each time, so that a mistake can be found again.
  let seed = 7;
  const random = (/** @type {number} */ below) => (seed = seed * 48271 % 2147483647) % below;
  const text = new Text;
  for (let i = 0; i < 500; i++) {
    const from = random(text.text.length + 1), to = Math.min(from + (random(3) ? 0 : random(6)), text.text.length), put = ['', 'a', 'b\n', 'long words', '\n'][random(5)];
    if (random(4) === 0) text.time += 2000;
    if (put || from !== to) text.change(from, to, put, random(5) ? 'type' : 'change');
  }
  const end = text.text;
  for (let i = 0; i < 600; i++) text.go('undo');
  assert.equal(text.text, '');
  for (let i = 0; i < 600; i++) text.go('redo');
  assert.equal(text.text, end);
});
