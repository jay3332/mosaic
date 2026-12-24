const main_gcd = (a, b) => {
  let x = a;
  let y = b;
  while (y !== 0) {
    const rest = rem(x, y);
    x = y;
    y = rest;
  }
  return x;
};

const main_squares = n => {
  let sum = 0;
  for (let i = 0, end = min_int(n, 1000); i < end; i++) sum = add(sum, i * i);
  return sum;
};

const main_hash = text => {
  let hash = 7;
  for (const c of chars(text)) hash = Math.imul(hash, 31) + c | 0;
  return hash;
};

const main_big = (a, b) => int64(int64(a * b) + 1n);
const main_price = cents => (cents / 100 | 0) + '.' + pad_start(`${cents % 100 | 0}`, 2, 48) + ' €';

const main_mean = values => {
  if (is_empty_float(values)) return;
  return sum_float(values) / values.length;
};

const zero = () => 0;
const adding = (self, other) => self + other;
const compare = (self, other) => {
  if (self < other) return 0;
  else if (self > other) return 2;
  else return 1;
};
const repeated = (self, times) => filled(times, self).join('');
const pad_start = (self, width, with2) => repeated(String.fromCodePoint(with2), max_int(width - count(self), 0)) + self;

const min_int = (a, b) => {
  const t = compare(b, a);
  if (t === 0) return b;
  else return a;
};

const max_int = (a, b) => {
  const t = compare(a, b);
  if (t === 0) return b;
  else return a;
};

const is_empty_float = self => self.length === 0;
const sum_float = self => float(share(self), zero(), lambda_float);

const float = (self, start, combine) => {
  let out = start;
  for (const x of share(self)) out = combine(out, x);
  return out;
};

const lambda_float = (a, b) => adding(a, b);

export { main_gcd, main_squares, main_hash, main_big, main_price, main_mean };
