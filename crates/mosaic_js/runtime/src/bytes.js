// `Bytes`, which is `List<uint8>`: a `Uint8Array`. README.md, "Bytes", says why other lists are arrays. A `Uint8Array` can't grow, so one that gets longer is a
// view into a longer buffer. Only what is changed in place has such a buffer: it has an owner, or it is a variable of a loop.
import { stop } from './stop.js';
import { at } from './value.js';

/** Empty ones. Nobody changes it, as it has no owner. */
export const noBytes = new Uint8Array;
export const filledBytes = (n, value) => new Uint8Array(Math.max(n, 0)).fill(value);
export const joinBytes = (a, b) => {
  const both = new Uint8Array(a.length + b.length);
  both.set(a), both.set(b, a.length);
  return both;
};
/** Whether a file begins like a PNG file. */
export const isPng = x => [137, 80, 78, 71, 13, 10, 26, 10].every((byte, i) => x[i] === byte);
/** A longer copy of the first `n`. */
export const longer = (x, n) => {
  const y = new Uint8Array(Math.max(n * 2, 16));
  n && y.set(x);
  return y;
};

// A variable that only gets more items has all of its buffer in it, and a second variable the count: `x = room(x, n), x[n++] = value`. What has been read of it
// with `cut` stays as it is, because nothing before the end is written again.
export const room = (x, n) => n < x.length ? x : longer(x, n);
/** The value of such a variable. Copying a few bytes takes less time than making a view. */
export const cut = (x, n) => n === x.length ? x : n < 65 ? x.slice(0, n) : x.subarray(0, n);
export const itemBefore = (x, n, i) => i >= 0 && i < n ? x[i] : stop('list.index', `${i} is outside of a list with ${n} items`);

// Everywhere else the changed list is another object, which takes the place of the old one. These give it.
export const pushByte = (x, owner, value) => {
  const n = x.length;
  if (x._own !== owner || x.buffer.byteLength === n) x = longer(x, n);
  x = new Uint8Array(x.buffer, 0, n + 1);
  x[n] = value;
  x._own = owner;
  return x;
};
export const insertByte = (x, owner, value, i) => {
  const n = x.length;
  i === n || at(x, i);
  x = pushByte(x, owner, value);
  x.copyWithin(i + 1, i, n);
  x[i] = value;
  return x;
};
/** Without the item at `i`, for a list that is already owned. */
export const dropByte = (x, i) => {
  const own = x._own;
  x.copyWithin(at(x, i), i + 1);
  x = new Uint8Array(x.buffer, 0, x.length - 1);
  x._own = own;
  return x;
};
