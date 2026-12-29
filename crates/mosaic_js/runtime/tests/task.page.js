// Async functions, cancelling, timers, `async computed`: runtime.md, section 3.
import * as m from 'mosaic';
import { dice, same, test } from './check.js';
import { program, realClock, testClock } from './page.js';

const { top, turn, mark, child, start, begin, join, all, call, sleep, wait, watch, load, startLoads, reload, timers } = m;
/** Removes an instance, and what it does last runs at once. Between turns, nobody else sees to that. */
const kill = o => { m.kill(o), m.endRemoved() };
let log = [];
const taken = () => { const l = log; log = []; return l };
const root = f => {
  let o;
  program(up => { log = [], o = child(up), o._n = document.createElement('div'), f?.(o); return o });
  return o;
};
const say = (word, ms) => function* () { try { log.push(word + 1), yield* sleep(ms), log.push(word + 2) } finally { log.push(word + ' defer') } };

test('calls go on without waiting when nothing waits', () => {
  const time = testClock(), o = root();
  const quick = function* () { log.push('quick'); return 1 }, slow = function* () { yield* sleep(10); return 2 };
  turn(() => { start(o, function* () { const a = yield* quick(), b = yield* slow(); log.push(a + b) }()), log.push('returned') });
  same(taken(), ['quick', 'returned']), time.advance(9), same(taken(), []), time.advance(1), same([taken(), o._tasks.length], [[3], 0]);
});

test('cancelling: the innermost call first, defers last to first, newest task first', () => {
  const time = testClock(), o = root();
  const inner = function* () { try { try { yield* sleep(10) } finally { log.push('inner b') } } finally { log.push('inner a') } };
  const outer = name => function* () { try { yield* inner(); log.push('never') } finally { log.push(name) } };
  turn(() => { start(o, outer('one')()), start(o, outer('two')()) });
  kill(o), same(taken(), ['inner b', 'inner a', 'two', 'inner b', 'inner a', 'one']), time.advance(100), same([taken(), timers._list.length], [[], 0]);
});

test('a function value runs for its own instance, whoever calls it without waiting', () => {
  const time = testClock(), o = root(), form = child(o), save = m.owned(o, function* (name) { yield* say(name, 10)() });
  same([m.owned(o, save) === save, m.owned(o, say) === m.owned(o, say), m.owned(form, say) === m.owned(o, say)], [false, true, false]);
  turn(() => { m.startValue(form, save, 'a'), m.startValue(form, function* () { yield* say('b', 10)() }) });
  // The one that belongs to nobody runs for its caller.
  kill(form), same(taken(), ['a1', 'b1', 'b defer']), time.advance(10), same(taken(), ['a2', 'a defer']);
});

test('a call that waited on nothing finished has no task left', () => {
  testClock();
  const o = root();
  turn(() => start(o, function* () {}())), same(o._tasks.length, 0);
});

test('tuples start in order, go on when all are done, and are cancelled as one', () => {
  const time = testClock(), o = root();
  const part = (name, ms) => function* () { log.push('+' + name); try { if (ms) yield* sleep(ms); return name } finally { log.push('-' + name) } };
  const both = function* () { const [a, b, c] = yield* all([begin(o, part('a', 20)()), begin(o, part('b', 0)()), begin(o, part('c', 10)())]); log.push(a + b + c) };
  turn(() => start(o, both())), same(taken(), ['+a', '+b', '-b', '+c']), time.advance(10), same(taken(), ['-c']), time.advance(10), same(taken(), ['-a', 'abc']);
  turn(() => start(o, both())), taken(), kill(o), same(taken(), ['-c', '-a']);
});
test('a tuple of calls that finish at once does not wait', () => {
  testClock();
  const o = root(), quick = function* () { return 1 };
  turn(() => { start(o, function* () { const [a, b] = yield* all([begin(o, quick()), begin(o, quick())]); log.push(a + b) }()), log.push('after') }), same(taken(), [2, 'after']);
});

test('a tuple with tasks that have names: they go on when the one that waits is cancelled', () => {
  const time = testClock(), o = root();
  let named, both;
  turn(() => {
    named = start(o, say('named', 10)());
    both = start(o, function* () { try { yield* all([named, begin(o, say('call', 20)())]), log.push('never') } finally { log.push('both') } }());
  }), taken();
  turn(() => m.cancel(both)), same(taken(), ['call defer', 'both']), time.advance(30), same(taken(), ['named2', 'named defer']);
  // One that was cancelled never ends, so nobody goes on after it.
  turn(() => { named = start(o, say('named', 10)()), m.cancel(named), start(o, function* () { yield* all([named]), log.push('never') }()) }), taken();
  time.advance(30), same([taken(), o._tasks.length], [[], 1]);
});

test('map_async: so many at once, results in the order of the items, cancelled as one', () => {
  const time = testClock(), o = root();
  const load = i => function* () { log.push('+' + i); try { yield* sleep(i * 10); return i * 100 } finally { log.push('-' + i) } }();
  const many = (items, n) => function* () { const all = yield* m.mapAsync(o, items, load, n); log.push(all.join()) }();
  turn(() => start(o, many([3, 1, 2, 1], 2))), same(taken(), ['+3', '+1']);
  time.advance(10), same(taken(), ['-1', '+2']), time.advance(20), same(taken().sort(), ['+1', '-2', '-3']), time.advance(10), same(taken(), ['-1', '300,100,200,100']);
  turn(() => start(o, many([], 4))), same(taken(), ['']), turn(() => start(o, many([1, 2], 0))), same(taken(), ['+1']);
  time.advance(10), taken(), kill(o), same(taken(), ['-2']), time.advance(100), same([taken(), o._tasks.length], [[], 0]);
});

test('what a removed owner starts runs up to its first wait, and calls that are awaited together are cancelled together', () => {
  const time = testClock(), o = root();
  const part = (name, ms) => function* () { log.push('+' + name); try { if (ms) yield* sleep(ms); return name } finally { log.push('-' + name) } }();
  const both = function* (name, a, b) { try { yield* all([begin(o, a), begin(o, b)]), log.push('never') } finally { log.push('-' + name) } };
  m.gone(o, () => { start(o, both('outer', part('a', 5), both('inner', part('b', 5), part('c', 5)))), start(o, part('d', 0)), start(o, part('e', 5)) });
  kill(o), same(taken(), ['+a', '+b', '+c', '-c', '-b', '-inner', '-a', '-outer', '+d', '-d', '+e', '-e']);
  // One with a name is a task of its own.
  start(o, function* () { const t = start(o, part('named', 5)); try { yield* all([begin(o, part('call', 5)), t]) } finally { log.push('-both') } }()), same(taken(), ['+named', '-named', '+call', '-call', '-both']);
  start(o, m.mapAsync(o, [1, 2, 3], i => part(i, 5), 2)), same(taken(), ['+1', '+2', '-2', '-1']);
  time.advance(100), same([taken(), o._tasks.length], [[], 0]);
});

test('the first of several cancels the others, newest first, in the step in which it ends', () => {
  const time = testClock(), o = root();
  const part = (name, ms) => () => function* () { log.push('+' + name); try { if (ms) yield* sleep(ms); return name } finally { log.push('-' + name) } }();
  // Not in one expression: `taken` makes a new list meanwhile.
  const said = (...works) => function* () { const found = yield* m.firstOf(o, works); log.push('is ' + found) }();
  turn(() => start(o, said(part('a', 5), part('b', 3), part('c', 3)))), same(taken(), ['+a', '+b', '+c']);
  time.advance(3), same(taken(), ['-b', '-c', '-a', 'is b']);
  turn(() => start(o, said(part('a', 5), part('b', 0), part('c', 3)))), same(taken(), ['+a', '+b', '-b', '-a', 'is b']);
  turn(() => start(o, said(part('a', 5), () => m.firstOf(o, [part('b', 9), part('c', 2)])))), taken();
  time.advance(2), same(taken(), ['-c', '-b', '-a', 'is c']);
  start(o, said(part('a', 5), part('b', 3))), taken(), kill(o), same(taken(), ['-b', '-a']);
  time.advance(100), same([taken(), o._tasks.length], [[], 0]);
});
test('only one goes on at a time when what it waits for holds, the one that has waited longest', () => {
  const time = testClock(), o = root();
  let busy = 0;
  const part = (name, ms) => function* () {
    try {
      if (busy) yield* m.untilHolds(() => !busy);
      log.push(name + busy), busy = 1;
      yield* sleep(ms);
      busy = 0;
    } finally { log.push('-' + name) }
  }();
  turn(() => { for (const name of ['a', 'b', 'c', 'd']) start(o, part(name, 5)) }), same(taken(), ['a0']);
  time.advance(5), same(taken(), ['-a', 'b0']);
  time.advance(5), same(taken(), ['-b', 'c0']);
  kill(o), same(taken(), ['-d', '-c']);
  busy = 0, turn(() => {}), time.advance(100), same([taken(), o._tasks.length], [[], 0]);
});
test('several wait for one task: they go on in the order in which they began to wait', () => {
  const time = testClock(), o = root();
  turn(() => {
    const t = start(o, function* () { yield* sleep(5); return 7 }());
    for (const n of [1, 2, 3]) start(o, function* () { const v = yield* join(t); log.push(n + ':' + v) }());
  });
  time.advance(5), same(taken(), ['1:7', '2:7', '3:7']);
});
test('waiting for a finished task does not wait', () => {
  testClock();
  const o = root();
  turn(() => { const t = start(o, function* () { return 3 }()); start(o, function* () { log.push(yield* join(t)) }()), log.push('after') }), same(taken(), [3, 'after']);
});
test('who waits for a call goes to the end of the queue', () => {
  const time = testClock(), o = root();
  turn(() => {
    const t = start(o, function* () { yield* sleep(5) }());
    const f = function* () { yield* join(t); log.push('f') };
    start(o, function* () { yield* call(f()); log.push('after f') }());
    start(o, function* () { yield* join(t); log.push('other') }());
  });
  time.advance(5), same(taken(), ['f', 'other', 'after f']);
});

test('timers fire when they are due, then in the order they were made, each in a turn of its own', () => {
  const time = testClock(), o = root();
  let turns = 0;
  o._u = () => { turns++ };
  const { below } = dice(5), wanted = [];
  turn(() => { for (let i = 0; i < 200; i++) { const ms = below(20); wanted.push([ms, i]), start(o, function* () { yield* sleep(ms); log.push(i), mark(o, 1) }()) } });
  time.advance(30), same(taken(), wanted.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(w => w[1])), same(turns, 200);
});
test('loops of sleeps', () => {
  const time = testClock(), o = root();
  turn(() => start(o, function* () { for (let i = 0; ; i++) yield* sleep(10), log.push(i) }())), time.advance(35), same(taken(), [0, 1, 2]);
  kill(o), time.advance(100), same([taken(), time.waits()], [[], false]);
});
test('a negative time is no time, and still waits', () => {
  const time = testClock(), o = root();
  turn(() => { start(o, function* () { yield* sleep(-5); log.push('slept') }()), log.push('returned') }), same(taken(), ['returned']), time.advance(0), same(taken(), ['slept']);
});

test('timers count from the time of the turn, not from when they are made', () => {
  const time = testClock(), o = root(), { _now: real } = m.clock;
  let late = 0;
  // Every look at the clock takes a while.
  m.clock._now = () => real() + (late += 3);
  const wait = (word, ms) => start(o, function* () { yield* sleep(ms); log.push(word) }());
  turn(() => { wait('twenty', 20), wait('nineteen', 19), wait('twenty again', 20) }), m.clock._now = real;
  time.advance(100), same(taken(), ['nineteen', 'twenty', 'twenty again']);
});
test('a time that is no number is due at once, and an infinite one never', () => {
  const time = testClock(), o = root();
  const wait = (word, ms) => start(o, function* () { yield* sleep(ms); log.push(word) }());
  turn(() => { wait('ten', 10), wait('never', Infinity), wait('nan', NaN), wait('five', 5) });
  time.advance(0), same(taken(), ['nan']), time.advance(1e12), same([taken(), o._tasks.length], [['five', 'ten'], 1]);
});

test('results that come after cancelling are ignored', () => {
  testClock();
  const o = root();
  let finish, dropped = 0;
  const operation = function* () { return yield wait(done => { finish = done; return () => dropped++ }) };
  turn(() => start(o, function* () { log.push(yield* operation()) }())), finish(4), finish(5), same([taken(), dropped], [[4], 0]);
  turn(() => start(o, function* () { log.push(yield* operation()) }())), kill(o), finish(6), same([taken(), dropped], [[], 1]);
});
test('a wait that ends at once', () => {
  testClock();
  const o = root();
  turn(() => { start(o, function* () { log.push(yield wait(done => { done(1) })) }()), log.push('x') }), same(taken(), ['x', 1]);
});

test('what `disappear` starts ends at its first wait', () => {
  testClock();
  let c;
  const o = root(o => { c = child(o), m.gone(c, () => { start(c, function* () { try { log.push('bye'), yield* sleep(1), log.push('never') } finally { log.push('defer') } }()) }) });
  kill(o), same([taken(), timers._list.length, c._tasks.length], [['bye', 'defer'], 0, 0]);
});

test('async computed: loading, ready, inputs that change, the last value', () => {
  const time = testClock();
  let id = 1, a;
  const o = root(o => { a = load(o, 2, false, () => id, function* () { log.push('start ' + id); const n = id; try { yield* sleep(10); return n * 10 } finally { log.push('end ' + n) } }), startLoads(o), o._u = d => log.push(['views', a._v._tag, a._v._0, a._last]) });
  same([taken(), a._v], [['start 1'], { _tag: 0 }]);
  time.advance(10), same(taken(), ['end 1', ['views', 2, 10, 10]]);
  turn(() => { id = 2, mark(o, 1) }), same(taken(), ['start 2', ['views', 0, undefined, 10]]);
  turn(() => { id = 3, mark(o, 1) }), same(taken(), ['end 2', 'start 3', ['views', 0, undefined, 10]]);
  turn(() => { mark(o, 1) }), same(taken(), [['views', 0, undefined, 10]]);
  time.advance(10), same(taken(), ['end 3', ['views', 2, 30, 30]]);
  turn(() => reload(o, a)), same(taken(), ['start 3', ['views', 0, undefined, 30]]), kill(o), same(taken(), ['end 3']);
});
test('async computed: failing, and calls that finish at once', () => {
  testClock();
  let fail = true, a;
  const o = root(o => { a = load(o, 2, true, () => fail, function* () { return fail ? { _tag: 1, _0: 'why' } : { _tag: 0, _0: 5 } }), startLoads(o), o._u = () => log.push(a._v) });
  same([a._v, taken().length], [{ _tag: 1, _0: 'why' }, 1]), turn(() => { fail = false, mark(o, 1) }), same([a._v, a._last, taken()], [{ _tag: 2, _0: 5 }, 5, [{ _tag: 2, _0: 5 }]]);
  turn(() => { fail = true, mark(o, 1) }), same([a._v._tag, a._last], [1, 5]), taken();
});
test('an async computed can read one that is declared later', () => {
  const time = testClock();
  let a, b;
  const o = root(o => {
    a = load(o, 1, false, () => b._v, function* () { log.push('a sees ' + b._v._tag); return b._v._0 });
    b = load(o, 2, false, () => 0, function* () { log.push('b'); yield* sleep(1); return 7 });
    startLoads(o);
  });
  same(taken(), ['a sees 0', 'b']), time.advance(1), same([taken(), a._last], [['a sees 2'], 7]);
});
test('a watch sees an async computed get ready, and async computeds start after watches', () => {
  const time = testClock();
  let id = 1, a;
  const o = root(o => {
    a = load(o, 2, false, () => id, function* () { log.push('load ' + id); yield* sleep(1); return id }), startLoads(o);
    watch(o, () => a._v, () => { log.push('is ' + a._v._tag) });
    watch(o, () => id, () => { log.push('id') });
  });
  taken(), time.advance(1), same(taken(), ['is 2']), turn(() => { id = 2, mark(o, 1) }), same(taken(), ['id', 'load 2', 'is 0']), time.advance(1), same(taken(), ['is 2']);
});

test('clock.now is the time of the turn, and never goes back', () => {
  testClock();
  let time = 1000;
  m.clock._date = () => time;
  const now = () => { log.push(m.turnTime()) };
  m.now._time = -Infinity, turn(() => { now(), time = 1500, now() }), turn(now), time = 1200, turn(now), same(taken(), [1000, 1000, 1500, 1500]), m.now._time = -Infinity;
});
test('a watch is cancelled when it starts again, with what it waits for', () => {
  const time = testClock();
  let text = '';
  const o = root(o => watch(o, () => text, () => start(o, function* () { yield* sleep(300); log.push('search ' + text) }())));
  const type = t => turn(() => { text = t, mark(o, 1) });
  type('a'), time.advance(200), type('ab'), time.advance(200), type('abc'), time.advance(299), same(taken(), []), time.advance(1), same(taken(), ['search abc']);
});

test('the real clock', async () => {
  realClock();
  const o = root();
  let done;
  const finished = new Promise(f => done = f), from = performance.now();
  turn(() => start(o, function* () { yield* sleep(30); const ms = performance.now() - from; const f = yield* m.frame(); done([ms >= 29, typeof f, f >= 0]) }()));
  same(await finished, [true, 'number', true]);
});
test('frames in a loop: each time is that between two frames, and the turn has the time of its frame', async () => {
  realClock();
  const o = root(), { now } = m, loops = [[], []], real = [];
  // The browser is busy at the start of each frame, so what comes later in it could take the time for a later one.
  const busy = time => { real.push(time); for (const end = performance.now() + 12; performance.now() < end;); going = requestAnimationFrame(busy) };
  let going = requestAnimationFrame(busy), left = 2, finish;
  const finished = new Promise(f => finish = f);
  const loop = seen => function* () {
    let from = now._clock ??= m.clock._now();
    for (let i = 0; i < 12; i++) {
      const ms = yield* m.frame(), at = now._clock, date = Date.now() - performance.now() + at;
      seen.push([at, ms === Math.max(at - from, 0), Math.abs(m.turnTime() - date)]), from = at;
      // The second one also does something else in between, as programs do.
      if (seen === loops[1] && i % 3 === 0) yield* sleep(1), from = now._clock ??= m.clock._now();
    }
    --left || finish();
  };
  loops.forEach(seen => turn(() => start(o, loop(seen)())));
  await finished, cancelAnimationFrame(going), same([o._tasks.length, timers._list.length], [0, 0]);
  for (const seen of loops) {
    same(seen.map(s => s[1]), seen.map(() => true));
    same(seen.every(([at], i) => real.includes(at) && (!i || at > seen[i - 1][0])), true, 'each is another frame of the browser');
    // The browser counts whole milliseconds since 1970, and may pause between two looks at its clocks.
    same(seen.map(s => s[2]).sort((a, b) => a - b)[6] < 3, true, `${seen.map(s => s[2])}`);
  }
});
test('a frame that began before the call comes after no time', async () => {
  realClock();
  const o = root(), ask = globalThis.requestAnimationFrame;
  globalThis.requestAnimationFrame = f => setTimeout(() => f(performance.now() - 1000));
  const ms = await new Promise(done => turn(() => start(o, function* () { const before = m.turnTime(), ms = yield* m.frame(); done([ms, m.turnTime() >= before]) }())));
  globalThis.requestAnimationFrame = ask, same(ms, [0, true]);
});
