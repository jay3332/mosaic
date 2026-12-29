// When a worker gives the pieces of a loop to others. The time is what the test says, so it is the same on every computer.
import { cutting, inPieces, mayCut } from '../src/apart.js';
import { same, test } from './check.js';

let loop = 0;
/**
 * Goes to a loop with `count` items that take `each` ms, in a work that has taken `before` ms. Gives `cut`, or how many calls it took to do it here.
 * `flags` and `args` as for `inPieces`.
 */
const goes = (count, each, { before = 0, flags = 4, args = [], many = 4, f = ++loop } = {}) => {
  const real = performance.now;
  let now = 1000, calls = 0;
  performance.now = () => now;
  try {
    Object.assign(cutting, { _isOn: many > 1, _n: 0, _said: [], _told: 0, _many: many, _start: now, _parts: [], _lines: [], _cut: undefined });
    now += before;
    if (!mayCut(f, count)) return 'not tried';
    const made = inPieces(f, flags, 0, count, args, (...all) => {
      const [from, last] = all.slice(-2);
      calls++, now += each * (last - from + 1);
      return Array.from({ length: last - from + 1 }, (_, i) => from + i);
    });
    same(made.length, count), same(made.every((x, i) => x === i), true);
    return calls;
  } catch (e) {
    if (e !== cutting) throw e;
    return 'cut';
  } finally {
    performance.now = real;
  }
};

test('long loops are cut', () => {
  same(goes(10000, 0.1), 'cut'), same(goes(100, 50), 'cut'), same(goes(8, 5000), 'cut');
  // The first one is done by then, and the pieces would do it again.
  same(goes(2, 5000), 2);
});
test('short ones and cheap ones are not', () => {
  same(goes(0, 1), 'not tried'), same(goes(1, 5000), 'not tried');
  same(typeof goes(3, 0.01), 'number'), same(typeof goes(20000, 0.00005), 'number'), same(typeof goes(50, 0.1), 'number');
});
test('nobody else is free', () => same(goes(10000, 1, { many: 1 }), 'not tried'));
test('what stands before the loop would run again', () => {
  same(goes(1000, 0.1, { flags: 0 }), 'cut'), same(typeof goes(1000, 0.1, { flags: 0, before: 500 }), 'number');
});
test('lists have to be sent, but only once', () => {
  const rows = Array.from({ length: 100000 }, () => ({}));
  same(typeof goes(1000, 0.1, { args: [rows] }), 'number');
  same(goes(100000, 0.1, { args: [rows] }), 'cut');
  same(goes(1000, 0.1, { args: [rows] }), 'cut');
});
test('a worker remembers that a loop is cheap', () => {
  same(typeof goes(1000, 0.001, { f: 1000 }), 'number'), same(goes(1000, 0.001, { f: 1000 }), 'not tried');
  same(goes(1000000, 0.001, { f: 1000 }), 'cut');
});
