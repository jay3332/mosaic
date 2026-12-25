// Strings. Positions count Unicode scalar values; `wide` finds out whether a string has any that take two UTF-16 units.
// A `char` is the number of its scalar value.

export const wide = s => /[\ud800-\udfff]/.test(s);
export const count = s => {
  let n = s.length;
  if (wide(s)) for (let i = n; i--;) s.charCodeAt(i) >> 10 === 0x37 && n--;
  return n;
};
/** The UTF-16 unit where the character at `n` starts, for a string with wide characters. */
export const unitAt = (s, n) => {
  let i = 0;
  for (; n-- > 0 && i < s.length;) i += s.codePointAt(i) > 65535 ? 2 : 1;
  return i;
};
export const slice = (s, start, end = 2147483647) => {
  if (start < 0) start = 0;
  if (end <= start) return '';
  if (!wide(s)) return s.slice(start, end);
  const rest = s.slice(unitAt(s, start));
  return rest.slice(0, unitAt(rest, end - start));
};
export const indexOf = (s, part, from = 0) => {
  if (from < 0) from = 0;
  if (from > s.length || from > count(s)) return;
  const at = wide(s) ? unitAt(s, from) : from, found = s.indexOf(part, at);
  return found < 0 ? undefined : wide(s) ? from + count(s.slice(at, found)) : found;
};
export const chars = s => Array.from(s, c => c.codePointAt());
export const fromChars = list => list.reduce((s, c) => s + String.fromCodePoint(c), '');
export const graphemes = s => Array.from(new Intl.Segmenter('en').segment(s), part => part.segment);
/** Where characters begin and end that are wide in a terminal: each number is the distance from the one before. `count_cells` in `mosaic_text` has the rules. */
export const WIDE = '3cw 2m 3i4 1 e 1 5b 3 4 0 3 0 ei 1 m 1 r 7 h b 18 0 b 5 4 0 e 0 9 1 i 1 6 1 9 0 6 0 m 0 8 1 2 0 5 0 3 0 8 0 5 1 t 0 10 0 2 0 5 2 2 0 1q 2 p 0 f 0 nw 1 1g 0 5 0 mj p 2 2g d 5x r 26 3 2d 5 2s 6 16 2 2l 2 2d a 1b 2 13 9 mkc 4 1i wq s hw 8mb 6l9 e7 lt 9 n y 2 i 2 3 46 2n 3k 6 m4a 3 f 4 a 5p6 11 x 2o 36 e pd f 1e 5y6 3 2 6 2 1 2 88 a 0 u 2 3 0 f 4 8 az 6bp 2e a m 5n2 0 5n 0 5b 0 3 9 k 0 2a 2 e 17 5 8 8 1 f 5 4b w d 8 2 1x 2 l d 16 5 4 d g 4 0 4 1y 2 0 2 56 3 1q e 3 2 n j 0 r 1 e 0 2f 2c 1d 1x 7 0 4 2 3 4 3 3 c 1 8 8 66 0 6 b 5 0 7w 1a 2 9 2 54 35 c 4 1y 2 0 4 h 2 c 4 b zq 1ekd 3 1ekd'
  .split(' ').reduce((ends, n) => [...ends, (ends.at(-1) || 0) + parseInt(n, 36)], []);
/** How many cells of a terminal a character takes by itself. */
export const cellsOfChar = c => {
  if (/[\p{M}\p{DI}\p{Cc}]/u.test(c)) return 0;
  const code = c.codePointAt(), i = WIDE.findIndex(end => end >= code);
  return i % 2 || WIDE[i] === code ? i < 0 ? 1 : 2 : 1;
};
export const cellsOfText = s => /^[ -~]*$/.test(s) ? s.length : graphemes(s).reduce((sum, part) => {
  const all = [...part], picture = /^[\p{ExtPict}\p{EPres}\d#*]/u.test(part);
  return sum + (!all[1] || /^\p{Cc}/u.test(part) ? cellsOfChar(all[0])
    : /^\p{RI}/u.test(part) || picture && /[\u200d\ufe0f]/.test(part) ? 2
    // Vowels and final consonants go into the syllable that a first one has started.
    : Math.min(2, all.reduce((n, c, i) => n + (i && (/[\u1160-\u11ff\ud7b0-\ud7fb\u{16d63}\u{16d67}-\u{16d6a}]/u.test(c) || picture && /\p{EMod}/u.test(c)) ? 0 : cellsOfChar(c)), 0)));
}, 0);
export const split = (s, separator) => separator ? s.split(separator) : [...s];
export const replace = (s, part, by) => part ? s.replaceAll(part, () => by) : s;
/** JavaScript's own `trim` also takes U+FEFF, and leaves U+0085. An expression for the end would try again at every space, which takes long where there are many. */
export const trim = s => {
  let end = s.length;
  while (end && /\p{White_Space}/u.test(s[end - 1])) end--;
  return s.slice(0, end).replace(/^\p{White_Space}+/u, '');
};
export const toBytes = s => [...new TextEncoder().encode(s)];
/** The bytes of a file that is part of the program, in base64. */
export const bytesFrom = text => Array.from(atob(text), c => c.charCodeAt());
export const fromBytes = bytes => {
  try {
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(new Uint8Array(bytes));
  } catch {}
};
export const fromCode = code => code >= 0 && code <= 0x10ffff && code >> 11 !== 0x1b ? code : undefined;
export const isLetter = c => /\p{Alphabetic}/u.test(String.fromCodePoint(c));
export const isSpace = c => /\p{White_Space}/u.test(String.fromCodePoint(c));
/** Below 0, 0, or above 0. By scalar values; `<` compares UTF-16 units, which differs when one string has wide characters. */
export const compareText = (a, b) => {
  if (a === b) return 0;
  if (wide(a) || wide(b)) for (let i = 0; i < a.length && i < b.length; i++) {
    const x = a.charCodeAt(i), y = b.charCodeAt(i);
    // Surrogates stand for characters above all others.
    if (x !== y) return (x >> 11 === 0x1b ? x + 65536 : x) - (y >> 11 === 0x1b ? y + 65536 : y);
  }
  return a < b ? -1 : 1;
};
