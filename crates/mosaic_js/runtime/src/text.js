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
export const split = (s, separator) => separator ? s.split(separator) : [...s];
export const replace = (s, part, by) => part ? s.replaceAll(part, () => by) : s;
/** JavaScript's own `trim` also takes U+FEFF, and leaves U+0085. */
export const trim = s => s.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
export const toBytes = s => [...new TextEncoder().encode(s)];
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
