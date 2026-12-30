// Numbers, text and colors against what mosaic_ir gives (reference.json), and equality, JSON.
import { readFileSync } from 'node:fs';
import * as b from '../src/bytes.js';
import * as c from '../src/color.js';
import * as j from '../src/json.js';
import * as n from '../src/number.js';
import * as r from '../src/router.js';
import * as t from '../src/text.js';
import * as v from '../src/value.js';
import { dice, same, stops, test } from './check.js';

const wanted = JSON.parse(readFileSync(new URL('reference.json', import.meta.url), 'utf8'));
const float = hex => { const view = new DataView(new ArrayBuffer(8)); view.setBigUint64(0, BigInt('0x' + hex)); return view.getFloat64(0) };
const orNull = f => { try { const x = f(); return x === undefined ? null : x } catch { return null } };

test('int', () => wanted.int.forEach(([op, a, b, value]) => same(orNull(() => n[op](a, b)), value, `${a} ${op} ${b}`)));
test('int64', () => wanted.int64.forEach(([op, a, b, value]) => {
  a = BigInt(a), b = BigInt(b);
  const shift = Math.max(Math.min(Number(b), 100), -100);
  const f = { add: () => n.int64(a + b), sub: () => n.int64(a - b), mul: () => n.int64(a * b), div: () => n.div64(a, b), rem: () => n.rem64(a, b), shl: () => n.shl64(a, shift), shr: () => n.shr64(a, shift) }[op];
  same(orNull(() => String(f())), value, `${a} ${op} ${b}`);
}));
test('negating and small types', () => {
  same(n.neg(5), -5), same(n.neg(0), 0), stops(() => n.neg(-2147483648), 'too large');
  same(n.fit(-0, 0, 255), 0), stops(() => n.fit(256, 0, 255)), same(n.wrapSigned(200, 24), -56);
  same(n.saturate(256, 0, 255), 255), same(n.saturate(-1n, 0n, 9n), 0n), same(n.saturate(5n, 0n, 9n), 5n);
  same(n.satAdd(2147483647, 1), 2147483647), same(n.satSub(-2147483648, 1), -2147483648);
  same(n.uint64(5n), 5n), stops(() => n.uint64(-1n)), same(n.toInt(2147483648n), undefined), same(n.toInt(-7n), -7);
  same(n.scaleBytes(2.5), 3n), stops(() => n.scaleBytes(1e19)), stops(() => n.scaleBytes(NaN));
  same(n.parseInteger('+9223372036854775807', -(2n ** 63n), 2n ** 63n - 1n), 9223372036854775807n), same(n.parseInteger('9223372036854775808', -(2n ** 63n), 2n ** 63n - 1n), undefined);
});
test('float', () => wanted.float.forEach(([hex, digits, fixed, text, percent, ...rest]) => {
  const x = float(hex);
  same([n.fixed(x, digits), String(x), n.percent(x)], [fixed, text, percent], `${x}, ${digits} digits`);
  same([n.round, n.floor, n.ceil, n.truncate, n.intFrom].map(f => orNull(() => f(x))), rest, x);
}));
test('reading numbers', () => wanted.parse.forEach(([text, int, x]) => same([orNull(() => n.parseInt32(text)), orNull(() => n.parseFloat64(text))], [int, x && float(x)], JSON.stringify(text))));
test('many spaces in the middle of a text', () => {
  const text = 'a' + ' '.repeat(3e5) + 'b', start = performance.now();
  same(t.trim(` ${text}\u3000\u0085`), text), same(performance.now() - start < 2000, true);
});
test('text', () => wanted.text.forEach(([s, p, w, a, b, count, slice, index, upper, lower, replace, split, trim, order]) => {
  same([t.count(s), t.slice(s, a, b), t.indexOf(s, p, a) ?? null, s.toUpperCase(), s.toLowerCase(), t.replace(s, p, w), t.split(s, p), t.trim(s), Math.sign(t.compareText(s, p))],
    [count, slice, index, upper, lower, replace, split, trim, order], JSON.stringify([s, p, w, a, b]));
  same(t.fromChars(t.chars(s)), s), same(t.fromBytes(t.toBytes(s)), s);
}));
test('bytes that change, against arrays', () => {
  for (let seed = 0; seed < 300; seed++) {
    const { below, chance } = dice(seed), kept = [];
    // A slot that owns what is in it, as an array, and a variable that grows.
    let x = b.noBytes, model = [], out = b.noBytes, n = 0, all = [];
    for (let i = 0; i < 150; i++) {
      const value = below(256), at = below(model.length + 1);
      if (chance(.6)) x = b.pushByte(x, 1, value), model.push(value);
      else if (chance(.3)) x = b.insertByte(x, 1, value, at), model.splice(at, 0, value);
      else if (at < model.length) {
        x = v.ownList(x, 1);
        if (chance(.5)) x[at] = value, model[at] = value;
        else x = b.dropByte(x, at), model.splice(at, 1);
      }
      if (chance(.1)) kept.push([v.share(x), [...model]]);
      out = b.room(out, n), out[n++] = value, all.push(value);
      if (chance(.1)) kept.push([b.cut(out, n), [...all]]);
      if (chance(.02)) out = kept[below(kept.length)]?.[0] ?? out.slice(0, n), n = out.length, all = [...out];
      if (chance(.02)) x = v.share(kept[below(kept.length)]?.[0] ?? x), model = [...x];
    }
    kept.push([x, model], [b.cut(out, n), all]);
    for (const [bytes, wanted] of kept) same([...bytes], wanted, `seed ${seed}`);
  }
  stops(() => b.insertByte(Uint8Array.of(1), 1, 2, 2), 'list.index'), stops(() => b.dropByte(Uint8Array.of(1), 1), 'list.index'), stops(() => b.itemBefore(Uint8Array.of(1, 2), 1, 1), 'list.index');
  same([b.filledBytes(-1, 7), b.filledBytes(2, 7), b.joinBytes(Uint8Array.of(1), Uint8Array.of(2, 3))], [new Uint8Array, Uint8Array.of(7, 7), Uint8Array.of(1, 2, 3)]);
});
test('characters', () => {
  same([t.fromCode(65), t.fromCode(0xd800), t.fromCode(0x110000), t.fromCode(-1), t.fromCode(0x10ffff)], [65, undefined, undefined, undefined, 0x10ffff]);
  same([t.isLetter(0xe9), t.isLetter(49), t.isSpace(0x3000), t.isSpace(0xfeff)], [true, false, true, false]);
  same(t.bytesFrom('AP+Aew=='), Uint8Array.of(0, 255, 128, 123)), same(t.fromBytes(Uint8Array.of(0xff)), undefined), same(t.graphemes('e\u0301👩‍👩‍👧a'), ['e\u0301', '👩‍👩‍👧', 'a']);
});
test('colors', () => wanted.color.forEach(([a, b, l, ch, h, al, m, oklch, mix, covered, light, chroma, hue, contrast, hex]) => {
  same([c.oklch(float(l), float(ch), float(h), float(al)), c.mix(a, b, float(m)), c.covered(a, b), c.hex(a)], [oklch, mix, covered, hex], `${a} ${b}`);
  same([c.lightness(a), c.chroma(a), c.hue(a), c.contrast(a, b)], [light, chroma, hue, contrast].map(float), a);
  same(c.parseColor(hex), a);
}));
test('color texts', () => wanted.hex.forEach(([text, value]) => same(c.parseColor(text) ?? null, value, text)));

test('addresses', () => {
  const lines = readFileSync(new URL('../../../mosaic_abi/addresses.txt', import.meta.url), 'utf8').split('\n').filter(line => line && line[0] !== '#');
  for (const line of lines) {
    const [, wanted, address] = /^(\w+) (.*)$/.exec(line), href = JSON.parse(address);
    same([r.isInternal(href), r.isExternal(href)], [wanted === 'inside', wanted === 'outside'], address);
  }
  same(lines.length > 40, true);
});
test('lists', () => {
  const list = [1, 2, 3];
  same([v.item(list, 0), v.item(list, 2)], [1, 3]), stops(() => v.item(list, 3), 'list.index: 3'), stops(() => v.item(list, -1));
  same(v.sliceList(list, -1, 2), [1, 2]), same(v.sliceList(list, 2, 1), []), same(v.sliceList(list, 1, 2147483647), [2, 3]);
  v.insert(list, 9, 3), v.insert(list, 0, 0), same(list, [0, 1, 2, 3, 9]), stops(() => v.insert(list, 1, 6)), same(v.removeAt(list, 1), 1), stops(() => v.removeAt(list, 4));
  same(v.filled(2, 'a'), ['a', 'a']), same(v.filled(-1, 0), []);
});
test('equality', () => {
  same([v.sameNumber(NaN, NaN), v.sameNumber(0, -0), v.sameList([1, NaN], [1, NaN], v.sameNumber), v.sameList([1], [1, 2], Object.is)], [true, true, true, false]);
  same([v.sameMap(new Map([[1, 2], [3, 4]]), new Map([[1, 2], [3, 4]]), Object.is, Object.is), v.sameMap(new Map([[1, 2], [3, 4]]), new Map([[3, 4], [1, 2]]), Object.is, Object.is)], [true, false]);
});
test('order and equality of collections', () => {
  same([v.equalMap(new Map([[1, 2], [3, 4]]), new Map([[3, 4], [1, 2]]), v.isSame), v.equalMap(new Map([[1, NaN]]), new Map([[1, NaN]]), v.isSame), v.equalMap(new Map([[1, 2]]), new Map([[2, 2]]), v.isSame)], [true, false, false]);
  same([v.equalSet(new Set([1, 2]), new Set([2, 1])), v.sameSet(new Set([1, 2]), new Set([2, 1])), v.sameSet(new Set(['ab']), new Set(['ac']))], [true, false, false]);
  same([n.compare(Infinity, Infinity), n.compare(1n, 2n), n.compare(2, 1), n.compare(NaN, 1)], [0, -1, 1, NaN]);
  same(v.keyOfEntries(new Map([['b', 1], ['a', 2]]), (x, k) => k + x), v.keyOfEntries(new Map([['a', 2], ['b', 1]]), (x, k) => k + x));
  stops(() => v.sameCounts([1], [1], []), 'kernel.counts'), v.sameCounts([1], [2]);
});
test('64 bits and float32', () => {
  same([n.divUnsigned64(2n ** 64n - 1n, 1n), n.shlUnsigned64(3n, 63), n.int64From(2 ** 62), n.int64From(.5), n.int64From(2 ** 63), n.int64From(NaN)], [2n ** 64n - 1n, 2n ** 63n, 2n ** 62n, undefined, undefined, undefined]);
  // Rounding to a float first gives the number in the middle of two float32s, and then the wrong one.
  same([n.bigToFloat32(2n ** 60n + 2n ** 36n + 1n), n.bigToFloat32(-(2n ** 60n) - 2n ** 36n - 1n), n.bigToFloat32(2n ** 60n + 2n ** 36n), n.bigToFloat32(7n), n.bigToFloat32(0n)], [2 ** 60 + 2 ** 37, -(2 ** 60) - 2 ** 37, 2 ** 60, 7, 0]);
});
test('owners across calls, constants', () => {
  const list = v.ownList([], 1), outer = v.ownList([list], 1);
  same([v.lend(list, outer)._own, v.ownList(list, outer)._own === outer], [0, true]);
  list._own = outer, same(v.lend(list, outer)._own, 1), same(v.keep(list, outer)._own === outer, true), same(v.keep(list, 1)._own, 0);
  let runs = 0;
  const constant = v.lazy(() => { runs++ });
  same([constant(), constant(), runs], [undefined, undefined, 1]);
});
test('maps with structured keys', () => {
  const map = new Map, id = k => `${k.$x},${k.$y}`;
  v.setBy(map, id, { $x: 1, $y: 2 }, 'a'), v.setBy(map, id, { $x: 3, $y: 4 }, 'b'), v.setBy(map, id, { $x: 1, $y: 2 }, 'c');
  same([v.getBy(map, id, { $x: 1, $y: 2 }), v.getBy(map, id, { $x: 9, $y: 2 }), v.keysBy(map), v.valuesBy(map)], ['c', undefined, [{ $x: 1, $y: 2 }, { $x: 3, $y: 4 }], ['c', 'b']]);
  same(v.removeBy(map, id, { $x: 3, $y: 4 }), 'b'), same(map.size, 1);
  same(v.setFrom([{ $x: 1, $y: 1 }, { $x: 1, $y: 1 }], id).size, 1);
});

// JSON, with the functions that generated code has for each type. The cases are those of the interpreter's tests (mosaic_interp, intrinsics/tests/json.rs).
const readInt = (v, path) => j.readInt(v, path, -2147483648, 2147483647), readList = read => (v, path) => j.readList(v, path, read), I64 = 2n ** 63n;
const suits = ['hearts', 'spades'], none = () => undefined;
const track = [['title', j.readString], ['price', j.readNumber], ['rating', j.readOptional(readInt), none]], album = [['name', j.readString], ['items', readList((v, p) => types.Track[0](v, p))]];
const rect = [['0', j.readNumber], ['1', j.readOptional(readInt), none]], named = [['size', j.readNumber], ['name', j.readString]], tagged = [['tag', j.readString]], settings = [['title', j.readString], ['volume', j.readOptional(readInt), none]], tree = [['kids', readList((v, p) => types.Tree[0](v, p))]];
/** For each type how it is read and written. */
const types = {
  bool: [(v, p) => j.expect(v, p, false), String],
  int: [readInt, String],
  int64: [(v, p) => j.readInt64(v, p, -I64, I64 - 1n), String],
  uint8: [(v, p) => j.readInt(v, p, 0, 255), String],
  uint64: [(v, p) => j.readInt64(v, p, 0n, 2n * I64 - 1n), String],
  float: [j.readNumber, j.writeNumber],
  float32: [(v, p) => Math.fround(j.readNumber(v, p)), j.writeFloat32],
  char: [j.readChar, x => j.writeText(String.fromCodePoint(x))],
  string: [j.readString, j.writeText],
  Color: [(v, p) => c.parseColor(j.readString(v, p)) ?? j.bad(p, 'not a color'), x => j.writeText(c.hex(x))],
  'int?': [j.readOptional(readInt), x => x === undefined ? 'null' : '' + x],
  '(int, string)': [(v, p) => [j.readPart(v, p, 0, readInt), j.readPart(v, p, 1, j.readString)], x => `[${x[0]},${j.writeText(x[1])}]`],
  'List<int>': [readList(readInt), x => j.writeList(x, String)],
  Bytes: [readList((v, p) => j.readInt(v, p, 0, 255)), x => j.writeList(x, String)],
  'Set<int>': [(v, p) => new Set(j.readList(v, p, readInt)), x => j.writeList(x, String)],
  'Map<string, int>': [(v, p) => j.readMap(v, p, readInt), x => j.writeMap(x, String)],
  'Map<int, string>': [(v, p) => j.readMap(v, p, j.readString, (k, p) => n.parseInt32(k) ?? j.bad(p, 'not a number')), x => j.writeMap(x, j.writeText)],
  'Map<Suit, int>': [(v, p) => j.readMap(v, p, readInt, (k, p) => j.readCase(k, p, suits)), x => j.writeMap(x, String, k => suits[k])],
  Track: [(v, p) => { const [a, b, c] = j.readFields(v, p, track); return { $title: a, $price: b, $rating: c } }, t => j.writeFields('"title":' + j.writeText(t.$title), '"price":' + j.writeNumber(t.$price), t.$rating !== undefined && '"rating":' + t.$rating)],
  Album: [(v, p) => { const [a, b] = j.readFields(v, p, album); return { $name: a, $items: b } }, t => j.writeFields('"name":' + j.writeText(t.$name), '"items":' + j.writeList(t.$items, types.Track[1]))],
  Settings: [(v, p) => { const [a, b, c] = j.readFieldsAndRest(v, p, settings); return { $title: a, $volume: b, $rest: { $values: c } } },
    x => j.writeFields('"title":' + j.writeText(x.$title), x.$volume !== undefined && '"volume":' + x.$volume, j.writeRest(x.$rest.$values, ['title', 'volume']))],
  Suit: [(v, p) => j.readCase(v, p, suits), x => j.writeText(suits[x])],
  Shape: [(v, p) => j.readVariant(v, p, ['none', 'circle', 'rect', 'named', 'tagged'], [
    ,
    (v, p) => ({ _tag: 1, _0: j.readNumber(v, p) }),
    (v, p) => { const [a, b] = j.readFields(v, p, rect); return { _tag: 2, _0: a, _1: b } },
    (v, p) => { const [a, b] = j.readFields(v, p, named); return { _tag: 3, _0: a, _1: b } },
    (v, p) => { const [a] = j.readFields(v, p, tagged); return { _tag: 4, _0: a } },
  ]), x => ['"none"', `{"circle":${x._0}}`, `{"rect":{"0":${x._0},"1":${x._1 ?? null}}}`, `{"named":{"size":${x._0},"name":${j.writeText(x._1 + '')}}}`, `{"tagged":{"tag":${j.writeText(x._0 + '')}}}`][x._tag]],
  Tree: [(v, p) => { const [a] = j.readFields(v, p, tree); return { $kids: a } }, t => j.writeFields('"kids":' + j.writeList(t.$kids, types.Tree[1]))],
};
const read = (type, text) => j.decode(text, types[type][0]), song = (title, price, rating) => ({ $title: title, $price: price, $rating: rating });
test('JSON: both ways', () => {
  for (const [type, value, text] of [
    ['bool', true, 'true'], ['int', -7, '-7'], ['int64', -I64, '-9223372036854775808'], ['uint64', 2n * I64 - 1n, '18446744073709551615'], ['float', .1, '0.1'], ['float', 2, '2'],
    ['char', 0xe9, '"é"'], ['string', 'a"b\\c\n\r\t\x01\x08\x1f/\x7fé😀', '"a\\"b\\\\c\\n\\r\\t\\u0001\\u0008\\u001f/\x7fé😀"'], ['string', '\f\\f\\b\u2028', '"\\u000c\\\\f\\\\b\u2028"'], ['Color', 0xff8000ff, '"#ff8000"'], ['Color', 0xff800080, '"#ff800080"'],
    ['int?', undefined, 'null'], ['int?', 3, '3'], ['(int, string)', [1, 'x'], '[1,"x"]'], ['List<int>', [], '[]'], ['List<int>', [1, 2], '[1,2]'], ['Bytes', [0, 255], '[0,255]'], ['Set<int>', new Set([3, 1]), '[3,1]'],
    ['Map<string, int>', new Map, '{}'], ['Map<string, int>', new Map([['2', 1], ['a b', 2], ['1', 3], ['__proto__', 4], ['\b', 5]]), '{"2":1,"a b":2,"1":3,"__proto__":4,"\\u0008":5}'], ['Map<int, string>', new Map([[-5, 'x'], [4, 'y']]), '{"-5":"x","4":"y"}'],
    ['Map<Suit, int>', new Map([[1, 1]]), '{"spades":1}'], ['Track', song('A', 1.5), '{"title":"A","price":1.5}'], ['Track', song('A', 1.5, 4), '{"title":"A","price":1.5,"rating":4}'], ['Suit', 0, '"hearts"'],
    ['Shape', { _tag: 0 }, '"none"'], ['Shape', { _tag: 1, _0: 2.5 }, '{"circle":2.5}'], ['Shape', { _tag: 2, _0: 2.5, _1: 1 }, '{"rect":{"0":2.5,"1":1}}'], ['Shape', { _tag: 2, _0: 2.5, _1: undefined }, '{"rect":{"0":2.5,"1":null}}'],
    ['Shape', { _tag: 3, _0: 2.5, _1: 'n' }, '{"named":{"size":2.5,"name":"n"}}'], ['Shape', { _tag: 4, _0: 't' }, '{"tagged":{"tag":"t"}}'],
  ]) {
    const written = types[type][1](value);
    same(written, text, type);
    for (const t of [text, j.pretty(text)]) same(read(type, t), { _tag: 0, _0: value }, t);
  }
  same(j.writeNumber(-Infinity), 'null'), same(j.writeFloat32(Math.fround(.1)), '0.1'), same(j.writeFloat32(NaN), 'null'), same(read('float32', '0.1')._0, Math.fround(.1));
});
test('JSON: with line breaks', () => {
  const value = { a: [1, 2, { x: 'he:"llo, {\\', e: {}, f: [] }, []], b: { c: null }, 2: true };
  same(j.pretty(JSON.stringify(value)), JSON.stringify(value, null, 2));
});
test('JSON: other ways to write the same', () => {
  for (const [type, text, value] of [
    ['int', ' \t\r\n 1e3 ', 1000], ['int', '5.0', 5], ['int', '-0', 0], ['int', '1200e-2', 12], ['int', '0.00000000000000000005e20', 5], ['int', '0e99999999999999999999', 0], ['uint64', '1.8446744073709551615e19', 2n * I64 - 1n], ['int64', '9007199254740993.0', 9007199254740993n],
    ['uint64', '1.234567891e19', 12345678910000000000n], ['int64', '-12.00', -12n], ['int64', '1E+3', 1000n], ['int64', '-0.0e5', 0n], ['float', '1E+2', 100], ['float', '-0', -0], ['float', '12345678901234567890123', 12345678901234567890123], ['float', '1e400', Infinity],
    ['string', '"\\u0041\\/\\b\\f\\ud83d\\ude00"', 'A/\b\f😀'], ['Color', '"#F80"', 0xff8800ff], ['List<int>', '[ 1 , 2 ]', [1, 2]],
    ['Track', '{"x":[{}],"price":"wrong","title":"A","pri\\u0063e":1,"rating":null}', song('A', 1)], ['Map<string, int>', '{"a":"wrong","b":2,"a":1}', new Map([['a', 1], ['b', 2]])], ['Map<int, string>', '{"1":"a","01":"b"}', new Map([[1, 'b']])],
    ['Map<int, string>', '{"1":2,"2":"x","01":[],"1":"c","-0":3,"0":"d"}', new Map([[1, 'c'], [2, 'x'], [0, 'd']])], ['Shape', '{"circle":"x","none":2,"circle":1}', { _tag: 1, _0: 1 }], ['Shape', '{"rect":{"0":"x","0":1}}', { _tag: 2, _0: 1, _1: undefined }],
    ['Map<string, int>', '{":":1,"a:0":2,"":3,":":4}', new Map([[':', 4], ['a:0', 2], ['', 3]])],
    ['Shape', '{"rect":{"0":1}}', { _tag: 2, _0: 1, _1: undefined }], ['Set<int>', '[1,2,1]', new Set([1, 2])], ['(int, string)', '[1,"a",{}]', [1, 'a']], ['Shape', '{"circle":1,"none":2}', { _tag: 1, _0: 1 }], ['Track', '{"title":"","price":123456789012345678}', song('', 123456789012345680)],
  ]) same(read(type, text), { _tag: 0, _0: value }, text);
  const done = v => j.decode(v, (v, p) => j.readFields(v, p, [['done', types.bool[0], () => false]]));
  same([done('{}'), done('{"done":true}')], [{ _tag: 0, _0: [false] }, { _tag: 0, _0: [true] }]);
});
test('JSON: a rest', () => {
  const settings = (title, volume, ...rest) => ({ $title: title, $volume: volume, $rest: { $values: new Map(rest) } }), any = (_tag, _0) => _0 === undefined ? { _tag } : { _tag, _0 };
  for (const [text, value, again] of [
    ['{"title":"a"}', settings('a')], ['{"title":"a","volume":2}', settings('a', 2)],
    ['{"title":"a","b":null,"2":[true,1.5],"1":{"title":"x"},"rest":"r","__proto__":{"a":1}}', settings('a', undefined, ['b', any(0)], ['2', any(4, [any(1, true), any(2, 1.5)])], ['1', any(5, new Map([['title', any(3, 'x')]]))], ['rest', any(3, 'r')], ['__proto__', any(5, new Map([['a', any(2, 1)]]))])],
    // The first says where a name is, and the last counts.
    ['{"b":"\\ud83d","title":1,"c":2,"b":3,"":4,"title":"a"}', settings('a', undefined, ['b', any(2, 3)], ['c', any(2, 2)], ['', any(2, 4)]), '{"title":"a","b":3,"c":2,"":4}'],
  ]) {
    same(read('Settings', text), { _tag: 0, _0: value }, text), same([...read('Settings', text)._0.$rest.$values.keys()], [...value.$rest.$values.keys()], text);
    same(types.Settings[1](value), again ?? text);
  }
  // A field counts, also when it is left out.
  same(types.Settings[1](settings('a', undefined, ['volume', any(2, 1)], ['b', any(0)], ['title', any(0)])), '{"title":"a","b":null}');
  for (const [text, path] of [
    ['{}', 'title'], ['[]', ''], ['{"b":["\\ud83d"],"title":1}', 'b.0'], ['{"title":1,"b":"\\ud83d"}', 'title'], ['{"b":1,"volume":"x"}', 'volume'],
  ]) { const r = read('Settings', text); same([r._tag, r._0.$path], [1, path], text) }
  same(read('Settings', '{"title":"a","\\ud83d":1}')._tag, 1);
});
test('JSON: errors say where', () => {
  for (const [type, text, path] of [
    ['int', '', ''], ['int', '5.5', ''], ['int', '5.00000000000000000001', ''], ['int', '2147483648', ''], ['int', '12345678901234567890', ''], ['int', '1e400', ''], ['int', '1e-1', ''], ['int64', '1e99999999999999999999', ''], ['int64', '9223372036854775808', ''], ['int64', '0.05e1', ''], ['int64', '"5"', ''], ['int64', 'null', ''], ['int', 'null', ''], ['float', 'null', ''],
    ['int', '"5"', ''], ['uint8', '-1', ''], ['uint8', '256', ''], ['bool', 'null', ''], ['char', '"ab"', ''], ['char', '""', ''], ['Color', '"red"', ''], ['string', '"\\ud83d"', ''], ['string', '"\\ude00\\ud83d"', ''], ['string', '"\\ud83dA"', ''], ['char', '"\\ud83d"', ''], ['string', '12345678901234567890', ''],
    ['List<int>', '[1,2,"x"]', '2'], ['Bytes', '[1,256]', '1'], ['(int, string)', '[1]', '1'], ['(int, string)', '[1,2]', '1'], ['(int, string)', '{"0":1,"1":"a"}', ''],
    ['Album', '{"name":"","items":[{"title":"","price":1},{"title":"","price":"x"}]}', 'items.1.price'], ['Album', '{"items":[{"title":""}]}', 'items.0.price'], ['Album', '{"items":[]}', 'name'], ['Album', '[]', ''], ['Album', '{"items":12345678901234567890}', 'items'], ['Album', '{"name":"","items":[12345678901234567890]}', 'items.0'],
    ['Track', '{"rating":true,"price":true,"title":true}', 'rating'], ['Track', '{"price":true}', 'price'], ['Suit', '"clubs"', ''], ['Suit', '{}', ''], ['Shape', '{}', ''], ['Shape', '"circle"', ''], ['Shape', '{"none":1}', ''], ['Shape', '{"square":1}', ''], ['Shape', '1', ''], ['Shape', '12345678901234567890', ''], ['Shape', '{"circle":"x"}', 'circle'],
    ['Shape', '{"rect":{"1":2}}', 'rect.0'], ['Shape', '{"named":{"size":1,"name":2}}', 'named.name'], ['Map<string, int>', '{"a.b":1,"c":"x"}', 'c'], ['Map<string, int>', '12345678901234567890', ''], ['Map<int, string>', '{"1":"a","x":"b"}', 'x'], ['Map<int, string>', '{"1":2,"x":"b"}', '1'], ['Map<Suit, int>', '{"clubs":1}', 'clubs'],
    ['Map<string, int>', '{"a":"x","b":"y","a":"z"}', 'b'], ['Map<int, string>', '{"1":1,"2":2,"01":3}', '2'], ['Map<int, string>', '{"1":1,"x":2,"01":"a"}', '1'], ['Track', '{"title":1,"price":true,"title":2}', 'price'],
  ]) { const r = read(type, text); same([r._tag, r._0.$path, !!r._0.$message], [1, path, true], text) }
  for (const text of ['[1,]', '[,1]', '[1 2]', '[1', ']', '[1]]', '[1] 2', '{', 'nul', 'nulll', 'True', "'a'", '+1', '01', '1.', '.5', '1e', '-', '--1', '0x1', 'NaN', 'Infinity', '"a', '"\n"', '"\\x"', '"\\u12g4"', '"\\u12"', '{1:2}', '{"a"}', '{"a":}', '{"a":1,}', '{,}', '/**/1',
    '\ufeff1', '\u{a0}1', '[1}', '{"a":1]', '[1234567890123456-7]', '[012345678901234567]', '[1234567890123456.]', '[1e5e5]', '["a":1]', '["a"\u{a0}:1]']) { const r = read('List<int>', text); same([r._tag, r._0.$path, !!r._0.$message], [1, '', true], text) }
});
test('JSON: deep and long', () => {
  // Each has an object and a list.
  const text = depth => '{"kids":['.repeat(depth) + '{"kids":[]}' + ']}'.repeat(depth), deep = read('Tree', text(499));
  same([deep._tag, j.limited(types.Tree[1](deep._0)) === text(499)], [0, true]);
  same([read('Tree', text(500))._0.$path, read('List<int>', '['.repeat(1001) + ']'.repeat(1001))._tag, read('List<int>', '['.repeat(1e6))._tag], ['', 1, 1]);
  stops(() => j.limited(types.Tree[1]({ $kids: [deep._0] })), 'program.too_deep'), same(j.limited('"' + '['.repeat(2000) + '"').length, 2002);
  const long = 'a'.repeat(2e7);
  const escaped = '"' + '\\n'.repeat(5e6) + '"';
  same(j.pretty(`[${escaped}]`) === `[\n  ${escaped}\n]`, true);
  same([read('string', '"' + long + '"')._0 === long, j.pretty('"' + long + '"').length], [true, 2e7 + 2]), same(read('string', '"' + '\\n'.repeat(5e6) + '"')._0.length, 5e6);
});
