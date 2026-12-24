const main_gcd = (a, b) => {
  let x = a, y = b;
  while (y !== 0) {
    const rest = rem(x, y);
    x = y, y = rest;
  }
  return x;
};

const main_squares = n => {
  let sum = 0;
  for (let i = 0, end = 1000 < n ? 1000 : n; i < end; i++) sum = add(sum, i * i);
  return sum;
};

const main_hash = text => {
  let hash = 7;
  for (const c of chars(text)) hash = Math.imul(hash, 31) + c | 0;
  return hash;
};

const main_big = (a, b) => int64(int64(a * b) + 1n);
const main_price = cents => (cents / 100 | 0) + '.' + pad_start('' + (cents % 100 | 0), 2, 48) + ' €';

const main_mean = values => {
  if (values.length === 0) return;
  let out = 0;
  for (const x of values) out += x;
  return out / values.length;
};

const pad_start = (self, width, with2) => {
  const a = sub(width, count(self));
  return filled(a < 0 ? 0 : a, String.fromCodePoint(with2)).join('') + self;
};

export { main_gcd, main_squares, main_hash, main_big, main_price, main_mean };
