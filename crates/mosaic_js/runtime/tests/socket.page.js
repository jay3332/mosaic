// `wire` of std/core/sockets.mos over the `WebSocket` of a browser. The server of the tests sends back what it gets; run.mjs says what else it does.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { program, until } from './page.js';

const { child, start, turn } = m;
/** Runs a task until its end. `drop` cancels it. */
const run = steps => {
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const said = { done: false };
  turn(() => start(o, function* () { said.value = yield* steps(), said.done = true }()));
  said.drop = () => turn(m.kill, o);
  return said;
};
const url = path => `ws://${location.host}/socket/${path}`;
const what = news => [news.$what, news.$code, news.$text, [...news.$data]];

test('texts and bytes in both directions, and the end of the server', async () => {
  const said = run(function* () {
    const all = [yield* m.openLine(1, url('a'), ['chat'])];
    yield* m.sendLine(1, 'grüße 🌱'), all.push(yield* m.receiveLine(1));
    yield* m.sendLine(1, new Uint8Array([1, 255])), all.push(yield* m.receiveLine(1));
    yield* m.sendLine(1, ''), all.push(yield* m.receiveLine(1));
    yield* m.sendLine(1, 'close'), all.push(yield* m.receiveLine(1));
    m.closeLine(1), m.closeLine(1);
    return all.map(what);
  });
  await until(() => said.done);
  same(said.value, [[0, 0, '', []], [5, 0, 'grüße 🌱', []], [6, 0, '', [1, 255]], [5, 0, '', []], [7, 4001, 'enough', []]]);
});

test('what can never be, and who isn\'t there', async () => {
  const said = run(function* () {
    const wrong = yield* m.openLine(2, 'ws://a:b', []), twice = yield* m.openLine(3, url('a'), ['x', 'x']), refused = yield* m.openLine(4, url('no'), []);
    m.closeLine(4);
    return [wrong.$what, twice.$what, refused.$what];
  });
  await until(() => said.done);
  same(said.value, [4, 4, 1]);
});

test('messages wait in their order, and closing says 1000', async () => {
  const said = run(function* () {
    yield* m.openLine(5, url('b'), []);
    for (let i = 0; i < 50; i++) yield* m.sendLine(5, `${i}`);
    const all = [];
    for (let i = 0; i < 50; i++) all.push((yield* m.receiveLine(5)).$text);
    m.closeLine(5);
    yield* m.openLine(6, url('c'), []);
    yield* m.sendLine(6, 'last'), all.push((yield* m.receiveLine(6)).$text);
    m.closeLine(6);
    return all.join(' ');
  });
  await until(() => said.done);
  same(said.value, [...Array(50).keys(), '1000'].join(' '));
});

test('closing while it connects, and while somebody waits', async () => {
  const one = run(function* () { try { yield* m.openLine(7, url('slow'), []) } finally { m.closeLine(7) } });
  one.drop();
  same(m.openLines.has(7), false);
  const two = run(function* () { yield* m.openLine(8, url('a'), []); try { yield* m.receiveLine(8) } finally { m.closeLine(8) } });
  await until(() => m.openLines.get(8)?._told);
  two.drop();
  same(m.openLines.has(8), false);
});

test('the network comes back', async () => {
  const said = run(function* () { yield* m.online() });
  same(said.done, false);
  dispatchEvent(new Event('online'));
  await until(() => said.done);
});
