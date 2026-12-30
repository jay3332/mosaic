// JSON. Generated code has a function per type that writes a value as text, and one that reads what `JSON.parse` gives; these are what they are made of.
// Texts and not objects are built, because objects would move keys like "2" to the front.
import { float32Text } from './number.js';
import { stop } from './stop.js';

export const writeNumber = x => x * 0 === 0 ? '' + x : 'null';
export const writeFloat32 = x => x * 0 === 0 ? float32Text(x) : 'null';
/** `JSON.stringify` has two short forms more than the language. */
export const writeText = text => {
  const s = JSON.stringify(text);
  return s.includes('\\') ? s.replace(/\\[\\bf]/g, t => t === '\\b' ? '\\u0008' : t === '\\f' ? '\\u000c' : t) : s;
};
/** Much faster than putting the texts into an array first. */
export const joined = (items, write) => {
  let out = '';
  for (const x of items) out += (out && ',') + write(x);
  return out;
};
/** For lists and sets. */
export const writeList = (items, write) => '[' + joined(items, write) + ']';
/** `name` gives the text for a key that isn't one. */
export const writeMap = (map, write, name = k => '' + k) => '{' + joined(map, ([k, v]) => writeText(name(k)) + ':' + write(v)) + '}';
/** Fields of a struct, each like `"a":1`. Those that are left out are false. */
export const writeFields = (...fields) => '{' + fields.filter(f => f) + '}';
/** The entries of a `Rest` for `writeFields`, without those that have the name of a field. */
export const writeRest = (map, names) => joined([...map].filter(([k]) => !names.includes(k)), ([k, v]) => writeText(k) + ':' + writeAny(v));
/** Where the string that begins at `i` ends. */
export const endOfText = (text, i) => {
  for (let c; (c = text[++i]) && c !== '"';) if (c === '\\') i++;
  return i;
};
/** The same text with line breaks, as `JSON.stringify(x, null, 2)` makes them. */
export const pretty = text => {
  let out = '', from = 0, line = '\n', c;
  const put = (to, more) => { out += text.slice(from, from = to) + more };
  for (let i = 0; c = text[i]; i++) {
    if (c === '"') i = endOfText(text, i);
    else if (c === ':') put(i + 1, ' ');
    else if (c === ',') put(i + 1, line);
    else if (c === ']' || c === '}') put(i, line = line.slice(0, -2));
    else if (c === '[' || c === '{') /[\]}]/.test(text[i + 1]) ? i++ : put(i + 1, line += '  ');
  }
  return out + text.slice(from);
};

/** Gives up reading. */
export const bad = (path, message) => { throw { $message: message, $path: path.slice(1) } };
/**
 * Makes a text ready for `JSON.parse`. Keys get a `:` and their number in the object at the end. So several with the same name stay, and none looks like a
 * number, which would change its place. A number that JS could round becomes an object with its text and a key without `:`.
 */
export const prepare = text => {
  const counts = [];
  let out = '', from = 0, depth = 0, i = 0, c, k;
  const number = /-?\d[-+\d.eE]*/y;                            //?LONG
  for (; c = text[i]; i++) if (c === '"') {
    i = endOfText(text, i);
    for (k = i + 1; text[k] <= ' ';) k++;
    if (text[k] === ':') out += text.slice(from, i) + ':' + counts[depth]++, from = i;
  } else if (c === '[' || c === '{') counts[++depth] = 0, depth > 1000 && bad('', 'it is nested too deep');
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
export const readNumber = (v, path) =>
  v?.[''] ? +v[''] :                                           //?LONG
  expect(v, path, 0);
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
/** The name of an entry, without what `prepare` has added. */
export const nameOfEntry = k => k.slice(0, k.lastIndexOf(':'));
/** `key` reads the keys. Of several that are the same, the first gives the place and the last the value. */
export const readMap = (v, path, read, key = readString) => {
  const entries = [], map = new Map;
  let wrong;
  try {
    for (const k in expect(v, path, {})) {
      const at = path + '.' + nameOfEntry(k), x = key(nameOfEntry(k), at);
      entries.push([k, at, x]);
      map.set(x, k);
    }
  } catch (e) {
    // Values before that can be wrong too, and come first.
    wrong = e;
  }
  for (const [k, at, x] of entries) if (map.get(x) === k) map.set(x, read(v[k], at));
  if (wrong) throw wrong;
  return map;
};
/** One part of a tuple. */
export const readPart = (v, path, i, read) => i in expect(v, path, []) ? read(v[i], path + '.' + i) : bad(path + '.' + i, 'too few items');
/**
 * The fields of a struct, or the parts of a case, in the order of `fields`: for each `[name, read, other]`. `other` gives the value if it isn't there, and is
 * `() => undefined` for an optional one. Of several with the same name the last one counts. They are read in the order of the text, so that the first problem is
 * found first.
 */
export const readFields = (v, path, fields) => {
  const keys = fields.map(() => ''), values = [];
  for (const k in expect(v, path, {})) {
    const name = nameOfEntry(k), i = fields.findIndex(f => f[0] === name);
    if (i >= 0) keys[i] = k;
  }
  for (const k in v) {
    const i = keys.indexOf(k);
    if (i >= 0) values[i] = fields[i][1](v[k], path + '.' + fields[i][0]);
  }
  return fields.map(([name, , other], i) => keys[i] ? values[i] : other ? other() : bad(path + '.' + name, 'there is no "' + name + '"'));
};
/** The same for a struct with a `Rest`: behind the values of `fields`, a map with everything that has another name. */
export const readFieldsAndRest = (v, path, fields) => {
  const last = new Map, values = [], rest = new Map;
  for (const k in expect(v, path, {})) last.set(nameOfEntry(k), k);
  for (const k in v) {
    const name = nameOfEntry(k), at = path + '.' + name, i = fields.findIndex(f => f[0] === name), counts = last.get(name) === k;
    // The first one says where a name is in the order.
    if (i < 0) rest.set(readString(name, at), counts && readAny(v[k], at));
    else if (counts) values[i] = fields[i][1](v[k], at);
  }
  return [...fields.map(([name, , other], i) => last.has(name) ? values[i] : other ? other() : bad(path + '.' + name, 'there is no "' + name + '"')), rest];
};
/** A `Json`: the value itself. Its cases are `null`, `bool`, `number`, `text`, `list` and `object`. */
export const writeAny = x => [() => 'null', String, writeNumber, writeText, list => writeList(list, writeAny), map => writeMap(map, writeAny)][x._tag](x._0);
export const readAny = (v, path) => {
  if (v === null) return { _tag: 0 };
  const i = ['a boolean', 'a number', 'a text', 'a list', 'an object'].indexOf(kindOf(v)) + 1;
  return { _tag: i, _0: i < 2 ? v : [readNumber, readString, readList, readMap][i - 2](v, path, readAny) };
};
export const readOptional = read => (v, path) => v === null ? undefined : read(v, path);
/** An enum without payloads: the number of the case. */
export const readCase = (v, path, names) => names.includes(readString(v, path)) ? names.indexOf(v) : bad(path, `there is no case "${v}"`);
/** An enum with payloads: `reads` has a function for each case that has one, which gives the whole value. */
export const readVariant = (v, path, names, reads) => {
  const plain = typeof v === 'string', keys = plain ? [] : Object.keys(expect(v, path, {})), name = plain ? v : nameOfEntry(keys[0] || ''), i = readCase(name, path, names);
  return !reads[i] === plain ? plain ? { _tag: i } : reads[i](v[keys.findLast(k => nameOfEntry(k) === name)], path + '.' + name) : bad(path, `"${name}" is ${plain ? 'an object' : 'a text'}`);
};
