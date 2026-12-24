// JSON. Generated code has a function per type that writes a value as text, and one that reads what `JSON.parse` gives; these are what they are made of.
// Texts and not objects are built, because objects would move keys like "2" to the front.

export const writeNumber = x => x * 0 === 0 ? '' + x : 'null';
export const writeList = (items, write) => '[' + items.map(x => write(x)) + ']';
/** A map with text keys. Others are written as a list of pairs. */
export const writeMap = (map, write) => '{' + Array.from(map, ([k, v]) => JSON.stringify(k) + ':' + write(v)) + '}';
export const writePairs = (entries, writeKey, write) => '[' + Array.from(entries, ([k, v]) => '[' + writeKey(k) + ',' + write(v) + ']') + ']';
/** The same text with line breaks, as `JSON.stringify(x, null, 2)` makes them. */
export const pretty = text => {
  let line = '\n';
  return text.replace(/"(\\.|[^"\\])*"|\[\]|\{\}|[[\]{},:]/g, t =>
    /^[[{]$/.test(t) ? t + (line += '  ')
    : /^[\]}]$/.test(t) ? (line = line.slice(0, -2)) + t
    : t === ',' ? t + line
    : t === ':' ? ': '
    : t);
};

/** Gives up reading. */
export const bad = (path, message) => { throw { $message: message, $path: path.slice(1) } };
/** `json.decode`: a `Result`. Keys get a `:` in front, so that no key looks like a number, which would change its place. */
export const decode = (text, read) => {
  try {
    text = JSON.parse(text.replace(/("(?:\\.|[^"\\])*")(\s*:)?/g, (all, string, colon) => colon ? '":' + string.slice(1) + colon : all));
  } catch (e) {
    return { _tag: 1, _0: { $message: e.message, $path: '' } };
  }
  try {
    return { _tag: 0, _0: read(text, '') };
  } catch (e) {
    if (e.$path === undefined) throw e;
    return { _tag: 1, _0: e };
  }
};
export const kindOf = v => v === null ? 'null' : Array.isArray(v) ? 'a list' : typeof v === 'object' ? 'an object' : typeof v === 'string' ? 'a text' : 'a ' + typeof v;
/** `v` when it has the type of `like`. */
export const expect = (v, path, like) => kindOf(v) === kindOf(like) ? v : bad(path, `expected ${kindOf(like)} but found ${kindOf(v)}`);
export const readInt = (v, path, least, greatest) => expect(v, path, 0) >= least && v <= greatest && v % 1 === 0 ? v + 0 : bad(path, `${v} is not a whole number that fits`);
/** A character: a text with one. */
export const readChar = (v, path) => [...expect(v, path, '')].length === 1 ? v.codePointAt() : bad(path, 'expected one character');
export const readList = (v, path, read) => expect(v, path, []).map((x, i) => read(x, path + '.' + i));
export const readMap = (v, path, read) => new Map(Object.entries(expect(v, path, {})).map(([k, x]) => [k.slice(1), read(x, path + '.' + k.slice(1))]));
/** One part of a tuple, or of a pair of a map. */
export const readPart = (v, path, i, read) => i in expect(v, path, []) ? read(v[i], path + '.' + i) : bad(path, 'too few items');
/** A field of a struct. Without `other`, which gives the default, it must be there. An optional one reads `null` with `read`, and has `() => undefined`. */
export const readField = (v, path, name, read, other) => ':' + name in v ? read(v[':' + name], path + '.' + name) : other ? other() : bad(path, `there is no "${name}"`);
export const readOptional = read => (v, path) => v === null ? undefined : read(v, path);
/** An enum without payloads: the number of the case. */
export const readCase = (v, path, names) => names.includes(expect(v, path, '')) ? names.indexOf(v) : bad(path, `there is no case "${v}"`);
/** An enum with payloads: `reads` has a function per case, which gives the whole value from what is in the object's one field, or from nothing for a text. */
export const readVariant = (v, path, names, reads) => {
  const plain = typeof v === 'string', name = plain ? v : Object.keys(expect(v, path, {}))[0]?.slice(1) ?? bad(path, 'the object is empty');
  return reads[readCase(name, path, names)](plain ? undefined : v[':' + name], path + '.' + name);
};
