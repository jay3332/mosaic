// When a work asks the graphics card for the list of a kernel. The time is what the test says, so it is the same on every computer.
import { cutting } from '../src/apart.js';
import { gpu, mayCard, onCard } from '../src/card.js';
import { same, test } from './check.js';

/**
 * Goes to a kernel with `count` items that take `each` ms, in a work that has taken `before` ms, and that the card did for `price` ms an item the last time.
 * Gives `card`, or how many items were done here.
 */
const goes = (count, each, { before = 0, price, isOpen = true, kernel = { _price: price }, made = [], items = 0, after = 0 } = {}) => {
  const real = performance.now;
  let now = 1000, calls = 0;
  performance.now = () => now;
  try {
    Object.assign(cutting, { _start: now, _n: 0 });
    Object.assign(gpu, { _isOn: true, _n: 0, _made: made, _items: items, _after: after, _ask: undefined, _device: isOpen ? {} : undefined });
    now += before;
    if (!mayCard(count)) return 'not tried';
    const list = onCard(kernel, [], count, i => (calls++, now += each, i));
    same(list.length, count), same(list.every((x, i) => x === i), true);
    return calls;
  } catch (e) {
    if (e !== gpu) throw e;
    return 'card';
  } finally {
    performance.now = real;
    gpu._isOn = false;
  }
};

test('long lists and heavy kernels go to the card', () => {
  same(goes(1000000, 0.001), 'card'), same(goes(2000, 1), 'card');
  same(goes(500, 1), 'not tried'), same(goes(20000, 0.0001), 20000);
});
test('opening it has to be worth it too', () => {
  same(goes(100000, 0.001, { isOpen: false }), 100000), same(goes(100000, 0.001), 'card');
  same(goes(1000000, 0.001, { isOpen: false }), 'card');
});
test('what stands before the kernel would run again', () => same(goes(100000, 0.001, { before: 200 }), 100000));
test('what the card took the last time counts', () => {
  same(goes(100000, 0.001, { price: 0.002 }), 100000), same(goes(100000, 0.001, { price: 0.00001 }), 'card');
  same(goes(100000, 1, { price: Infinity }), 100000);
});
test('lists that the card has made come again, and are the same', () => {
  const list = Array.from({ length: 5000 }, (_, i) => i);
  same(goes(5000, 1, { made: [list] }), 0);
  gpu._made = [list], gpu._n = 0;
  same(onCard({}, [], 5000) === list, true);
});
test('there is an end to what is kept', () => same(goes(5000, 1, { items: 29999999 }), 5000));
test('what others have relied on stays as it was', () => same(goes(5000, 1, { after: 1 }), 5000));
test('a decision for the processor stays one', () => {
  const made = [], kernel = {};
  same(goes(5000, 0.0001, { made, kernel }), 5000), same(made, [0]);
  same(goes(5000, 1, { made, kernel }), 5000);
});
