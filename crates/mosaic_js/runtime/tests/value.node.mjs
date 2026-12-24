// Numbers, text and colors against what mosaic_ir gives (reference.json), and equality, JSON.
import { readFileSync } from 'node:fs';
import * as c from '../src/color.js';
import * as j from '../src/json.js';
import * as n from '../src/number.js';
import * as t from '../src/text.js';
import * as v from '../src/value.js';
import { same, stops, test } from './check.js';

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
test('text', () => wanted.text.forEach(([s, p, w, a, b, count, slice, index, upper, lower, replace, split, trim, order]) => {
  same([t.count(s), t.slice(s, a, b), t.indexOf(s, p, a) ?? null, s.toUpperCase(), s.toLowerCase(), t.replace(s, p, w), t.split(s, p), t.trim(s), Math.sign(t.compareText(s, p))],
    [count, slice, index, upper, lower, replace, split, trim, order], JSON.stringify([s, p, w, a, b]));
  same(t.fromChars(t.chars(s)), s), same(t.fromBytes(t.toBytes(s)), s);
}));
test('characters', () => {
  same([t.fromCode(65), t.fromCode(0xd800), t.fromCode(0x110000), t.fromCode(-1), t.fromCode(0x10ffff)], [65, undefined, undefined, undefined, 0x10ffff]);
  same([t.isLetter(0xe9), t.isLetter(49), t.isSpace(0x3000), t.isSpace(0xfeff)], [true, false, true, false]);
  same(t.fromBytes([0xff]), undefined), same(t.graphemes('e\u0301👩‍👩‍👧a'), ['e\u0301', '👩‍👩‍👧', 'a']);
});
const degrees = x => [Math.sin(x * Math.PI / 180), Math.cos(x * Math.PI / 180)], near = (a, b, note) => { if (Math.abs(a - b) > 1e-9 * Math.max(1, Math.abs(b))) throw Error(`${note}: ${a}, not ${b}`) };
test('colors', () => wanted.color.forEach(([a, b, l, ch, h, al, m, oklch, mix, covered, light, chroma, hue, contrast, hex]) => {
  same([c.oklch(float(l), float(ch), float(h), float(al), degrees), c.mix(a, b, float(m)), c.covered(a, b), c.hex(a)], [oklch, mix, covered, hex], `${a} ${b}`);
  same([c.lightness(a), c.chroma(a), c.contrast(a, b)], [light, chroma, contrast].map(float), a);
  near(c.hue(a, Math.atan2), float(hue), 'hue of ' + a);
  same(c.parseColor(hex), a);
}));
test('color texts', () => wanted.hex.forEach(([text, value]) => same(c.parseColor(text) ?? null, value, text)));

test('lists', () => {
  const list = [1, 2, 3];
  same([v.item(list, 0), v.item(list, 2)], [1, 3]), stops(() => v.item(list, 3), 'list.index: 3'), stops(() => v.item(list, -1));
  same(v.sliceList(list, -1, 2), [1, 2]), same(v.sliceList(list, 2, 1), []), same(v.sliceList(list, 1, 2147483647), [2, 3]);
  v.insert(list, 9, 3), v.insert(list, 0, 0), same(list, [0, 1, 2, 3, 9]), stops(() => v.insert(list, 1, 6)), same(v.removeAt(list, 1), 1), stops(() => v.removeAt(list, 4));
  same(v.filled(2, 'a'), ['a', 'a']), stops(() => v.filled(-1, 0));
});
test('equality', () => {
  same([v.sameNumber(NaN, NaN), v.sameNumber(0, -0), v.sameList([1, NaN], [1, NaN], v.sameNumber), v.sameList([1], [1, 2], Object.is)], [true, true, true, false]);
  same([v.sameMap(new Map([[1, 2], [3, 4]]), new Map([[1, 2], [3, 4]]), Object.is, Object.is), v.sameMap(new Map([[1, 2], [3, 4]]), new Map([[3, 4], [1, 2]]), Object.is, Object.is)], [true, false]);
});
test('maps with structured keys', () => {
  const map = new Map, id = k => `${k.$x},${k.$y}`;
  v.setBy(map, id, { $x: 1, $y: 2 }, 'a'), v.setBy(map, id, { $x: 3, $y: 4 }, 'b'), v.setBy(map, id, { $x: 1, $y: 2 }, 'c');
  same([v.getBy(map, id, { $x: 1, $y: 2 }), v.getBy(map, id, { $x: 9, $y: 2 }), v.keysBy(map), v.valuesBy(map)], ['c', undefined, [{ $x: 1, $y: 2 }, { $x: 3, $y: 4 }], ['c', 'b']]);
  same(v.removeBy(map, id, { $x: 3, $y: 4 }), 'b'), same(map.size, 1);
  same(v.setFrom([{ $x: 1, $y: 1 }, { $x: 1, $y: 1 }], id).size, 1);
});

test('JSON', () => {
  const value = { a: [1, 2, { x: 'he:"llo, {', e: {}, f: [] }], b: { c: null }, 2: true };
  same(j.pretty(JSON.stringify(value)), JSON.stringify(value, null, 2));
  const read = (x, p) => j.readField(x, p, 'items', (x, p) => j.readList(x, p, (x, p) => ({ $id: j.readField(x, p, 'id', (x, p) => j.readInt(x, p, 0, 9)), $name: j.readField(x, p, 'name', (x, p) => j.expect(x, p, ''), () => 'none') })));
  same(j.decode('{"items": [{"id": 3}, {"name":"b","id":4}]}', read), { _tag: 0, _0: [{ $id: 3, $name: 'none' }, { $id: 4, $name: 'b' }] });
  same(j.decode('{"items": [{"id": 3}, {"id":"4"}]}', read)._0, { $message: 'expected a number but found a text', $path: 'items.1.id' });
  same(j.decode('{"items": [{"id": 10}]}', read)._0.$path, 'items.0.id'), same(j.decode('{}', read)._0, { $message: 'there is no "items"', $path: '' }), same(j.decode('{', read)._tag, 1);
  same([...j.decode('{"b": 1, "2": 2, "": 3}', (x, p) => j.readMap(x, p, x => x))._0], [['b', 1], ['2', 2], ['', 3]]);
  const shape = (x, p) => j.readVariant(x, p, ['none', 'circle'], [() => ({ _tag: 0 }), (x, p) => ({ _tag: 1, _0: j.readField(x, p, 'radius', (x, p) => j.expect(x, p, 0)) })]);
  same([j.decode('"none"', shape), j.decode('{"circle":{"radius":2}}', shape), j.decode('"square"', shape)._0.$message], [{ _tag: 0, _0: { _tag: 0 } }, { _tag: 0, _0: { _tag: 1, _0: 2 } }, 'there is no case "square"']);
});
