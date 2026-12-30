// Calls of foreign JavaScript, and what tests need.
import * as x from '../src/extern.js';
import { stopped } from '../src/stop.js';
import { start } from '../src/task.js';
import { child, now } from '../src/tree.js';
import { provide, serve, service } from '../src/env.js';
import * as f from '../src/files.js';
import * as i from '../src/outside.js';
import * as t from '../src/test.js';
import { same, stops, test } from './check.js';

// What a turn asks the browser for, which paints nothing here.
globalThis.document = { documentElement: {} }, globalThis.ResizeObserver = class { observe() {} };

const refuses = f => { let e; try { f() } catch (thrown) { e = thrown } same(e === x.refused, true, String(f)) };
const later = async f => { const o = { _tasks: [] }; let value; const run = start(o, function* () { value = yield* f() }()); await new Promise(r => setTimeout(r, 5)); return [run, value] };
const stopsWith = (f, text) => { stops(f, text), stopped._by = undefined };

test('values from outside', () => {
  same([x.takeInt(-0, -5, 5), x.takeInt(5, -5, 5), x.takeBig(5n, 0n, 9n), x.takeNarrow(0.5), x.takeNarrow(NaN), x.takeText('a\ud800'), x.takeChar('👩')], [0, 5, 5n, 0.5, NaN, 'a\ufffd', 0x1f469]);
  same(Object.is(x.takeInt(-0, -5, 5), 0), true);
  for (const f of [() => x.takeInt(6, -5, 5), () => x.takeInt(1.5, -5, 5), () => x.takeInt('1', -5, 5), () => x.takeInt(1n, -5, 5), () => x.takeBig(1, 0n, 5n), () => x.takeNarrow(0.1), () => x.takeChar('ab'), () => x.takeChar(''),
    () => x.takeBool(1), () => x.takeObject(null), () => x.takeCase('c', ['a', 'b']), () => x.takeTuple([1], 2), () => x.takeSet([1]), () => x.takeMap({}), () => x.takeThing(null), () => x.takeBytes([256]), () => x.takeFunction({})]) refuses(f);
  const list = [1, 2], taken = x.takeList(list, v => x.takeInt(v, 0, 9));
  same(taken, list), same(taken === list, false), same([x.takeBytes(new Uint8Array([1, 255])), x.takeBytes([1, 255])], [Uint8Array.of(1, 255), Uint8Array.of(1, 255)]);
  // A list with holes has `undefined` there.
  refuses(() => x.takeList([1, , 2], v => x.takeInt(v, 0, 9)));
  same(x.takeMap(new Map([['a', 1]]), x.takeText, x.takeNumber), [['a', 1]]), same(x.takeCase('b', ['a', 'b']), 1);
});
test('calls', () => {
  const int = v => x.takeInt(v, -9, 9);
  same(x.foreign('f', 'int', () => 3, int), 3), same(x.foreign('f', 'int', () => 3, int, true), { _tag: 0, _0: 3 });
  stopsWith(() => x.foreign('f', 'int', () => 'x', int), 'extern.result: the foreign function `f` gave "x", which isn\'t a `int`');
  // What isn't of the type isn't an error that the program can handle.
  stopsWith(() => x.foreign('f', 'int', () => 'x', int, true), 'extern.result');
  const throws = () => { throw Error('no luck') };
  stopsWith(() => x.foreign('f', 'int', throws, int), 'extern.failed: the foreign function `f` failed: no luck');
  same(x.foreign('f', 'int', throws, int, true), { _tag: 1, _0: 'no luck' });
  same(x.foreign('f', 'void', () => { throw 'text' }, undefined, true), { _tag: 1, _0: 'text' });
});
test('functions of the program', () => {
  let kept;
  const seen = [];
  same(x.foreign('f', 'int', lend => (kept = lend(n => (seen.push(n), n + 1), true))(1), x.takeNumber), 2);
  stopsWith(() => kept(2), 'extern.callback');
  x.foreign('f', 'void', lend => { kept = lend(n => { seen.push(n) }) }), kept(3), same(seen, [1, 3]);
  // A stop of the program goes through the foreign function, even if it catches it.
  const stopping = lend => { try { lend(() => x.giveHandle({}), true)() } catch { throw Error('something else') } };
  stopsWith(() => x.foreign('f', 'void', stopping, undefined, true), 'extern.closed');
});
test('handles', () => {
  const log = [], close = v => log.push(v), take = v => x.takeHandle(v, close), handle = take('db');
  same(x.giveHandle(handle), 'db'), same(x.endHandle(handle), 'db'), refuses(() => take(undefined));
  stopsWith(() => x.giveHandle(handle), 'extern.closed'), stopsWith(() => x.endHandle(handle), 'extern.closed'), same(log, []);
  // What needs a handle is closed before it, the newest first, also through one that nobody closes.
  const base = take('base'), other = take('other'), page = x.needing([base], v => x.takeHandle(v))('page');
  const [one, two, three] = [[base], [other], [page, base, base]].map((given, i) => x.needing(given, take)(i + 1));
  same(x.endHandle(one), 1), same(x.endHandle(base), 'base'), same(log, [3]);
  for (const it of [page, three]) stopsWith(() => x.giveHandle(it), 'extern.closed');
  same([x.giveHandle(two), x.giveHandle(other)], [2, 'other']);
  // It came later than something that it needs was closed.
  const late = x.needing([other, base], take)('late');
  stopsWith(() => x.giveHandle(late), 'extern.closed'), same(log, [3, 'late']), same(x.endHandle(other), 'other'), same(log, [3, 'late', 2]);
});
test('async calls', async () => {
  same((await later(() => x.foreignLater('f', 'int', async () => 4, x.takeNumber)))[1], 4);
  same((await later(() => x.foreignLater('f', 'int', () => Promise.reject(Error('gone')), x.takeNumber, true)))[1], { _tag: 1, _0: 'gone' });
  same((await later(() => x.foreignLater('f', 'int', () => { throw Error('at once') }, x.takeNumber, true)))[1], { _tag: 1, _0: 'at once' });
});

/** Names in a folder. */
const listed = function* (path) {
  const result = yield* f.testEntries(path);
  return result._tag ? result : result._0.map(file => file.$name);
};
test('texts of expect', () => {
  same(t.showText('a "b"\\ \n\u2028é\ud83d\udc69 '), '"a \\"b\\"\\\\ \\n\\u{2028}é👩 "');
  same([t.showAll('[', [], String, ']'), t.showAll('[', [1, 2], String, ']')], ['[]', '[1, 2]']);
  stopsWith(() => t.fails('1', '2'), "test.expect: this isn't true: the left side is 1, the right side is 2");
});
test('tests', async () => {
  const log = [];
  await t.runTest(() => { log.push('plain') });
  let going;
  await t.runTest(function* (o) {
    going = start(o, t.testSleep({}, 0, 5));
    start(o, function* () { log.push(yield* i.testRefuse(), 'other') }());
    // Everything that is ready goes on before the test does, which is outside of turns.
    log.push(yield* listed('')), log.push(now._busy);
    log.push(yield* i.countSteps(x.foreignLater('f', 'int', async () => 5, x.takeNumber)));
  });
  same([log, going._over], [['plain', false, 'other', [], 0, 5], 2]);
  let failed;
  await t.runTest(function* () { yield* t.testSleep({}, 0, 5) }).catch(e => { failed = e.message }), stopped._by = undefined;
  same(failed, 'test.waits: the test waits for something that never happens');
});
test('files in tests', async () => {
  const seen = [], text = result => result._tag ? result._0._tag : result._0 && String.fromCharCode(...result._0), put = value => { seen.push(value) };
  await t.runTest(function* (o) {
    yield* i.testAppend('a/log', Uint8Array.of(97, 10, 98)), yield* i.testAppend('a/log', Uint8Array.of(98, 10, 99));
    for (const part of [[0n, 3n], [0n, 3n, true], [2n, 3n, true], [5n, 6n, true], [9n, 12n], [-4n, 1n], [3n, 1n]]) put(text(yield* f.testReadPart('a/log', part[0], part[1], !!part[2])));
    const file = (yield* f.testEntry('./a/log'))._0;
    put([file.$path, file.$name, file.$size, file.$is_folder]), put((yield* f.testEntry('a/..'))._0.$name);
    start(o, function* () { yield* f.testDiffers('a/log', true, file.$size, file.$changed.$ms), put('changed') }());
    for (const [change, from, to] of [[0, 'b/c', ''], [0, 'a/log', ''], [1, 'a', 'b/c'], [1, 'a', 'a/b'], [2, 'x', 'y'], [2, 'a', 'b/a'], [1, 'b', 'd'], [2, 'd', 'a/log/d']]) put((yield* f.testAlter(change, from, to))._0?._tag);
    put(yield* listed('d')), put(yield* listed('d/a')), yield* f.testAlter(1, 'a/log', 'log'), yield* listed('');
    put(yield* listed('a'));
    for (const path of ['./x/../d/n/x.db', 'd/a/log/x']) put((yield* f.testWholePath(path))._0?._tag ?? 'whole'), put(yield* listed('d'));
  });
  same(seen, ['a\nb', 'a\n', 'bb\n', 'c', '', 'a', '', ['./a/log', 'log', 6n, false], '', undefined, 3, 3, 2, 0, undefined, undefined, 2, ['a', 'c'], ['log'], 'changed', [], 'whole', ['a', 'c', 'n'], 2, ['a', 'c', 'n']]);
});
test('what a test gives to itself', async () => {
  const seen = [], make = name => up => {
    const o = child(up);
    seen.push(`${name} begins`), (o._gone ||= []).push(() => seen.push(`${name} ends`));
    return o.$says = () => name, o;
  };
  const speaker = up => { const o = child(up); return o.$speaks = () => service(o, 'greeter', make('usual')).$says(), o };
  const speak = o => { seen.push(service(o, 'greeter', make('usual')).$says(), service(o, 'speaker', speaker).$speaks()) };
  await t.runTest(speak, up => { serve(up, { greeter: make('other') }), provide(up, 'level', 3) });
  await t.runTest(o => { speak(o), seen.push(o._scope.level) });
  same(seen, ['other begins', 'other', 'other', 'other ends', 'usual begins', 'usual', 'usual', undefined, 'usual ends']);
});
test('a clock that only moves by hand', () => {
  const clock = {}, o = {}, log = [], sleep = (ms, name) => start(o, function* () { yield* t.testSleep(clock, 1000, ms), log.push(name, t.testTime(clock, 1000)) }());
  sleep(50, 'b'), sleep(20, 'a'), sleep(50, 'c'), sleep(-5, 'now');
  same(log, []), t.advance(clock, 1000, 20), same(log, ['now', 1000, 'a', 1020]);
  const gone = sleep(1, 'never');
  gone._drop(), t.advance(clock, 1000, 100), same(log.slice(4), ['b', 1050, 'c', 1050]), same(t.testTime(clock, 1000), 1120);
  start(o, function* () { for (;;) yield* t.testSleep(clock, 1000, 0) }()), stopsWith(() => t.advance(clock, 1000, 1), 'turn.endless');
});
test('a clock that has slept', () => {
  const clock = {}, o = {}, log = [];
  const every = (ms, name) => start(o, function* () { for (;;) yield* t.testSleep(clock, 0, ms), log.push(name, t.testTime(clock, 0)) }());
  every(50, 'b'), every(20, 'a');
  start(o, function* () { for (;;) log.push('frame', yield* t.testSleep(clock, 0, 16, 16)) }());
  t.skip(clock, 0, 1000), same(log, ['frame', 1000, 'a', 1000, 'b', 1000]);
  t.advance(clock, 0, 20), same(log.slice(6), ['frame', 16, 'a', 1020]), t.skip(clock, 0, -1), same(t.testTime(clock, 0), 1020);
});
test('services in tests', async () => {
  const seen = [], folder = path => ({ _tag: 1, _0: { _tag: 2, _0: `"${path}" is a folder` } }), none = { _tag: 1, _0: { _tag: 0 } };
  await t.runTest(function* () {
    seen.push(yield* i.testRead('a'), yield* i.testWrite('/a/./b/../c.txt', 'é', true), yield* i.testWrite('a/c.txt', '', false), yield* i.testWrite('a/d', Uint8Array.of(255), true), yield* i.testWrite('a', new Uint8Array, true), yield* i.testWrite('a/d/e', new Uint8Array, true));
    seen.push(yield* i.testRead('a/c.txt'), yield* i.testReadBytes('a/c.txt'), yield* i.testRead('a/d'), yield* i.testRead('a'), yield* listed('a'), yield* listed(''), yield* listed('a/d'), yield* listed('b'));
    seen.push(yield* i.testRemoveFile('a'), yield* i.testRemoveFile('a/d'), yield* i.testRemoveFile('a/d'), yield* i.testPaste());
    seen.push(yield* i.testCopy('text')), i.testSet('k', 'v'), i.testSet('l', 'v'), i.testRemove('l');
    seen.push(yield* i.testPaste(), i.testGet('k'), i.testGet('l'), yield* i.testChoose(), yield* i.testRefuse());
  });
  const done = { _tag: 0, _0: undefined }, failed = text => ({ _tag: 1, _0: { _tag: 2, _0: text } });
  same(seen, [none, done, { _tag: 1, _0: { _tag: 3 } }, done, folder('a'), failed('"a/d" is a file, not a folder'), { _tag: 0, _0: 'é' }, { _tag: 0, _0: Uint8Array.of(195, 169) }, failed('The file isn\'t text in UTF-8'), folder('a'),
    ['c.txt', 'd'], ['a'], failed('"a/d" is a file'), none, folder('a'), done, none, undefined, true, 'text', 'v', undefined, [], false]);
  // The next test finds nothing of that.
  await t.runTest(() => same([i.testGet('k'), i.isFolder('a')], [undefined, false]));
  stopsWith(() => i.testSend({ $method: 1, $url: 'https://a.example' }), 'test.outside: POST https://a.example needs the network');
});
