// Numbers. `int` and smaller are JS numbers without -0, `int64` and `uint64` are BigInt, `float` and dimensions are JS numbers.
import { stop } from './stop.js';

export const overflow = () => stop('int.overflow', 'the result is too large for its type');
export const divByZero = () => stop('int.divide_by_zero', 'division by zero');

// int. The generated code leaves a check out where ranges show that the result fits.
export const add = (a, b) => (a += b) === (b = a | 0) ? b : overflow();
export const sub = (a, b) => (a -= b) === (b = a | 0) ? b : overflow();
export const mul = (a, b) => (a *= b) === (b = a | 0) ? b : overflow();
export const div = (a, b) => b ? fit(Math.trunc(a / b), -2147483648, 2147483647) : divByZero();
export const rem = (a, b) => b ? a % b | 0 : divByZero();
export const neg = a => a === -2147483648 ? overflow() : 0 - a;
export const shl = (a, b) => a << bits(b, 32);
export const shr = (a, b) => a >> bits(b, 32);
/** An amount to shift by, for a type of `n` bits. */
export const bits = (b, n) => b >= 0 && b < n ? b : stop('int.shift', 'a shift by a negative amount, or by more bits than there are');
/** The result of an operation on a small integer type. `+ 0` turns -0 into 0. */
export const fit = (a, least, greatest) => a >= least && a <= greatest ? a + 0 : overflow();
/** Keeps the low bits that fit: for `<<` and `!` of small integer types. `s` is 24 for 8 bits, 16 for 16. Unsigned types use `& 255`, `& 65535` and `>>> 0`. */
export const wrapSigned = (a, s) => a << s >> s;
/** `a`, or the end of the range that is nearest to it. For a BigInt, too. */
export const saturate = (a, least, greatest) => a < least ? least : a > greatest ? greatest : a;
export const satAdd = (a, b) => Math.max(-2147483648, Math.min(a + b, 2147483647));
export const satSub = (a, b) => Math.max(-2147483648, Math.min(a - b, 2147483647));

// int64 and uint64
export const int64 = a => BigInt.asIntN(64, a) === a ? a : overflow();
export const uint64 = a => BigInt.asUintN(64, a) === a ? a : overflow();
export const div64 = (a, b) => b ? int64(a / b) : divByZero();
/** `uint64` has nothing to check but the divisor. */
export const divUnsigned64 = (a, b) => b ? a / b : divByZero();
export const rem64 = (a, b) => b ? a % b : divByZero();
export const shl64 = (a, b) => BigInt.asIntN(64, a << BigInt(bits(b, 64)));
export const shlUnsigned64 = (a, b) => BigInt.asUintN(64, a << BigInt(bits(b, 64)));
export const shr64 = (a, b) => a >> BigInt(bits(b, 64));
export const toInt = a => a >= -2147483648n && a <= 2147483647n ? Number(a) : undefined;
/** `int64.from(float)` */
export const int64From = a => a >= -(2 ** 63) && a < 2 ** 63 && a % 1 === 0 ? BigInt(a) : undefined;
/** `uint8.from(int64)` and the like. */
export const fromInt64 = (a, least, greatest) => a >= least && a <= greatest ? Number(a) : undefined;
/** To `float32`, rounded once: a bit that is lost on the way stays visible as the last one. */
export const bigToFloat32 = a => {
  const size = a < 0n ? -a : a, cut = BigInt(Math.max(size.toString(2).length - 50, 0)), high = size >> cut;
  return Math.fround(Number(high << cut === size ? high : high | 1n)) * 2 ** Number(cut) * (a < 0n ? -1 : 1);
};
/** `ByteSize * float`, `ByteSize / float`. */
export const scaleBytes = a => (a = roundAway(a)) >= -(2 ** 63) && a < 2 ** 63 ? BigInt(a) : overflow();

/** Eight bytes in which a number is written in one way and read in another. */
export const eightBytes = new DataView(new ArrayBuffer(8));
/** `to_bits()` of a `float`. NaN has one pattern, whatever computed it. */
export const floatBits = a => a === a ? (eightBytes.setFloat64(0, a), eightBytes.getBigUint64(0)) : 0x7ff8000000000000n;
export const floatOfBits = a => (eightBytes.setBigUint64(0, a), eightBytes.getFloat64(0));
/** The same of a `float32`. */
export const float32Bits = a => a === a ? (eightBytes.setFloat32(0, a), eightBytes.getUint32(0)) : 0x7fc00000;
export const float32OfBits = a => (eightBytes.setUint32(0, a), eightBytes.getFloat32(0));

// float to int. Each stops when the result is out of range or not a number.
export const toInt32 = a => a >= -2147483648 && a <= 2147483647 ? a | 0 : stop('float.to_int', a + ' is not in the range of int');
export const roundAway = a => { const t = Math.trunc(a); return Math.abs(a - t) >= .5 ? t + Math.sign(a) : t };
export const round = a => toInt32(roundAway(a));
export const floor = a => toInt32(Math.floor(a));
export const ceil = a => toInt32(Math.ceil(a));
export const truncate = a => toInt32(Math.trunc(a));
/** `int.from`: `none` when it has a fraction or doesn't fit. */
export const intFrom = a => (a | 0) === a ? a | 0 : undefined;

/** Below 0, 0 or above 0, also for infinities. NaN if there is no order, which isn't above or below 0 either. */
export const compare = (a, b) => a < b ? -1 : a > b ? 1 : a === b ? 0 : NaN;

// Text. `float` and integers print as `'' + a`, dimensions with their unit behind it; a ratio needs `percent`.
/** A `float32`: the fewest digits that read back as the same one, by the same rules as in `mosaic_ir`. */
export const float32Text = a => {
  const size = Math.abs(a);
  for (let digits = 0; size && size < Infinity && digits < 9; digits++) {
    const [text, power] = size.toExponential(digits).split('e'), exact = size.toExponential(digits + 1).split('e')[0];
    let number = +text.replace('.', '');
    // Of two that are as near, the even one.
    if (number % 2 && exact.endsWith('5') && +(exact + 'e' + power) === size) number--;
    for (let near of [number, number + 1]) if (Math.fround(near = +(near + 'e' + (power - digits))) === size) return '' + (a < 0 ? -near : near);
  }
  return '' + a;
};
export const percent = a => a * 0 === 0 && a ? movePoint(String(a)) + '%' : a + 0 + '%';
/** Multiplies the decimal number in a text by 100 without rounding. */
export const movePoint = text => {
  let [, sign, whole, part = '', power = 0] = /^(-?)(\d+)\.?(\d*)e?(.*)/.exec(text);
  return sign + placeDigits(whole + part, whole.length + +power + 2);
};
/** Digits with the point after the first `at`, by the rules of `Number.prototype.toString`. */
export const placeDigits = (digits, at) => {
  const zeros = /^0*/.exec(digits)[0].length;
  digits = digits.slice(zeros).replace(/0+$/, ''), at -= zeros;
  const n = digits.length;
  return at > 21 || at < -5 ? digits[0] + (n > 1 ? '.' + digits.slice(1) : '') + 'e' + (at > 0 ? '+' : '-') + Math.abs(at - 1)
    : at >= n ? digits.padEnd(at, '0')
    : at > 0 ? digits.slice(0, at) + '.' + digits.slice(at)
    : '0.' + '0'.repeat(-at) + digits;
};
/** `float.fixed` */
export const fixed = (a, digits) => {
  if (!(digits >= 0 && digits <= 100)) stop('float.digits', 'fixed() takes 0 to 100 digits');
  // toFixed gives up at 1e21, from where every number is whole.
  const text = Math.abs(a) < 1e21 ? a.toFixed(digits) : a * 0 === 0 ? BigInt(a) + (digits ? '.' + '0'.repeat(digits) : '') : '' + a;
  return /[1-9N]|I/.test(text) ? text : text.replace('-', '');
};
/** `int64.parse`, `uint64.parse` */
export const parseInteger = (text, least, greatest) => {
  if (!/^[+-]?\d+$/.test(text)) return;
  text = BigInt(text.replace('+', ''));
  return text >= least && text <= greatest ? text : undefined;
};
export const parseInt32 = text => /^[+-]?\d+$/.test(text) ? intFrom(+text) : undefined;
export const parseFloat64 = text => /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(text) ? +text : undefined;
