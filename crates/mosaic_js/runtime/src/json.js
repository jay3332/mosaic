// JSON. Generated code has a function per type that writes a value as text, and one that reads what `JSON.parse` gives; these are what they are made of.
// Texts and not objects are built, because objects would move keys like "2" to the front.
import { stop } from './stop.js';

export const writeNumber = x => x * 0 === 0 ? '' + x : 'null';
/** `JSON.stringify` has two short forms more than the language. */
export const writeText = text => {
  const s = JSON.stringify(text);
  return s.includes('\\') ? s.replace(/\\[\\bf]/g, t => t === '\\b' ? '\\u0008' : t === '\\f' ? '\\u000c' : t) : s;
};
/** For lists and sets. */
export const writeList = (items, write) => '[' + Array.from(items, x => write(x)) + ']';
/** `name` gives the text for a key that isn't one. */
export const writeMap = (map, write, name = k => '' + k) => '{' + Array.from(map, ([k, v]) => writeText(name(k)) + ':' + write(v)) + '}';
/** Fields of a struct, each like `"a":1`. Those that are left out are false. */
export const writeFields = (...fields) => '{' + fields.filter(f => f) + '}';
/** The same text with line breaks, as `JSON.stringify(x, null, 2)` makes them. */
export const pretty = text => {
  let line = '\n';
  return text.replace(/"[^"\\]*(?:\\.[^"\\]*)*"|\[\]|\{\}|[[\]{},:]/g, t =>
    /^[[{]$/.test(t) ? t + (line += '  ')
    : /^[\]}]$/.test(t) ? (line = line.slice(0, -2)) + t
    : t === ',' ? t + line
    : t === ':' ? ': '
    : t);
};

/** Gives up reading. */
export const bad = (path, message) => { throw { $message: message, $path: path.slice(1) } };
/**
 * Makes a text ready for `JSON.parse`. Keys get a `:` at the end, so that no key looks like a number, which would change its place. A number that JS could round
 * becomes an object with its text and a key without `:`.
 */
export const prepare = text => {
  let out = '', from = 0, depth = 0, i = 0, c, k;
  const number = /-?\d[-+\d.eE]*/y;                            //?LONG
  for (; c = text[i]; i++) if (c === '"') {
    while ((c = text[++i]) && c !== '"') if (c === '\\') i++;
    for (k = i + 1; text[k] <= ' ';) k++;
    if (text[k] === ':') out += text.slice(from, i) + ':', from = i;
  } else if (c === '[' || c === '{') ++depth > 1000 && bad('', 'it is nested too deep');
  else if (c === ']' || c === '}') depth--;
  else if (c >= '-' && c <= '9') {                             //?LONG
    number.lastIndex = i;                                      //?LONG
    [k] = number.exec(text) || c;                              //?LONG
    if (k.length > 15 || /e/i.test(k)) JSON.parse(k), out += text.slice(from, i) + `{"":"${k}"}`, from = i + k.length;   //?LONG
    i += k.length - 1;                                         //?LONG
  }                                                            //?LONG
  return out + text.slice(from);
};
/** For `json.encode` of a type that can contain itself. */
export const limited = text => {
  try { prepare(text) } catch { stop('program.too_deep', 'a value that is nested more than 1000 deep has no JSON') }
  return text;
};
/** `json.decode`: a `Result`. */
export const decode = (text, read) => {
  try {
    return { _tag: 0, _0: read(JSON.parse(prepare(text)), '') };
  } catch (e) {
    if (e instanceof SyntaxError) e = { $message: e.message, $path: '' };
    if (e.$path === undefined) throw e;
    return { _tag: 1, _0: e };
  }
};
export const kindOf = v => v === null ? 'null'
  : Array.isArray(v) ? 'a list'
  : v[''] ? 'a number'                                         //?LONG
  : typeof v === 'object' ? 'an object'
  : typeof v === 'string' ? 'a text' : 'a ' + typeof v;
/** `v` when it has the type of `like`. */
export const expect = (v, path, like) => kindOf(v) === kindOf(like) ? v : bad(path, `expected ${kindOf(like)} but found ${kindOf(v)}`);
export const readNumber = (v, path) => v === null ? NaN
  : v[''] ? +v['']                                             //?LONG
  : expect(v, path, 0);
/** The whole number that a number of JSON stands for, however it is written. */
export const wholeOf = v => {
  const [, minus, before, after, power] = /^(-?)(\d+)\.?(\d*)e?\+?(.*)$/i.exec(v[''] || v), digits = (before + after).replace(/0+$/, ''), length = before.length + +power;
  return !+digits ? 0n : length < digits.length || length > digits.length + 30 ? undefined : BigInt(minus + digits.padEnd(length, 0));
};
export const readInt64 = (v, path, least, greatest) => {
  const x = wholeOf(expect(v, path, 0));
  return x >= least && x <= greatest ? x : bad(path, 'not a whole number that fits');
};
export const readInt = (v, path, least, greatest) => {
  if (expect(v, path, 0)['']) v = Number(wholeOf(v));          //?LONG
  return v >= least && v <= greatest && v % 1 === 0 ? v + 0 : bad(path, 'not a whole number that fits');
};
export const readString = (v, path) => expect(v, path, '').isWellFormed() ? v : bad(path, 'the text has half of a character in it');
export const readChar = (v, path) => [...readString(v, path)].length === 1 ? v.codePointAt() : bad(path, 'expected one character');
export const readList = (v, path, read) => expect(v, path, []).map((x, i) => read(x, path + '.' + i));
/** `key` reads the keys. */
export const readMap = (v, path, read, key = readString) => new Map(Object.entries(expect(v, path, {})).map(([k, x]) => {
  const at = path + '.' + (k = k.slice(0, -1));
  return [key(k, at), read(x, at)];
}));
/** One part of a tuple. */
export const readPart = (v, path, i, read) => i in expect(v, path, []) ? read(v[i], path + '.' + i) : bad(path + '.' + i, 'too few items');
/**
 * The fields of a struct, or the parts of a case, in the order of `fields`: for each `[name, read, other]`. `other` gives the value if it isn't there, and is
 * `() => undefined` for an optional one. They are read in the order of the text, so that the first problem is found first.
 */
export const readFields = (v, path, fields) => {
  for (const k in expect(v, path, {})) for (const [name, read] of fields) if (name + ':' === k) v[k] = read(v[k], path + '.' + name);
  return fields.map(([name, , other]) => name + ':' in v ? v[name + ':'] : other ? other() : bad(path + '.' + name, 'it is missing'));
};
export const readOptional = read => (v, path) => v === null ? undefined : read(v, path);
/** An enum without payloads: the number of the case. */
export const readCase = (v, path, names) => names.includes(readString(v, path)) ? names.indexOf(v) : bad(path, `there is no case "${v}"`);
/** An enum with payloads: `reads` has a function for each case that has one, which gives the whole value. */
export const readVariant = (v, path, names, reads) => {
  const plain = typeof v === 'string', name = plain ? v : Object.keys(expect(v, path, {}))[0]?.slice(0, -1), i = readCase(name ?? '', path, names);
  return !reads[i] === plain ? plain ? { _tag: i } : reads[i](v[name + ':'], path + '.' + name) : bad(path, `"${name}" is ${plain ? 'an object' : 'a text'}`);
};
