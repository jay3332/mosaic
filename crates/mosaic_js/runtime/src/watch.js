// `watch` and `async computed`.
import { now, flag, mark, ASYNCS, WATCHES } from './tree.js';
import { cancel, start } from './task.js';
import { stopped } from './stop.js';

/**
 * `read` gives the value, `run` starts the block and gives its task, if it is async. `same` compares two values, and is left out where `===` does.
 * To be called when the instance is complete, because the value it has then doesn't start anything.
 */
export const watch = (o, read, run, same = Object.is) => {
  const w = { _read: read, _run: run, _same: same, _last: read(), _task: undefined };
  w._force = read;                                //?OFF
  w._read = tried(read);                          //?OFF
  (o._watches ||= []).push(w);
  return w;
};
/** What `read` of a `watch` and `inputs` of an `async computed` give when they need the size of the instance, and it is unknown. */
export const unknown = {};
/** To be called for a watch that needs the size, when that has been set. */
export const remember = w => {
  if (w._last !== unknown) return;
  w._force();                                     //?OFF
  w._last = w._read();
};
/** What stands for a value whose code would stop the program now. It differs from every value. */
export const noValue = {};
/** A function that gives the value of `f`, or `noValue`, and then `now._isNone` is true. What `f` runs has no effects. */
export const tried = f => () => {
  try { return f() } catch {
    stopped._by = undefined;
    now._isNone = true;
    return noValue;
  }
};
/** Compares inputs as `same` does, one of which may be `noValue`. */
export const orNone = same => (a, b) => a === b || a !== noValue && b !== noValue && same(a, b);
/** For an `async computed` with arguments that could stop the program: `args` evaluates them, and nothing else. */
export const withArgs = (a, args) => (a._args = tried(args), a);
/**
 * Something is left out in this round, because its value would stop the program now. The views may be about to remove it, or a `watch` may change what is wrong,
 * so the next round looks at it again. `force` starts it all the same.
 */
export const putOff = (o, what, force) => { now._off.push([o, what, force]) };
/** Asked when nothing else is left to do: whether something is put off that is still there. */
export const isLate = () => now._isLate = now._off.some(([o]) => o._path >= 0);
/** At the beginning of a round. If nothing else is left, it starts the first one. */
export const startLate = () => {
  const off = now._off.splice(0).filter(([o]) => o._path >= 0), { _isLate: late } = now;
  now._isLate = false;
  off.forEach(([o, what]) => flag(o, what));
  if (late) off[0][2]();
};
export const runWatches = o => o._watches?.forEach(w => {
  const value = w._read();
  if (value === noValue) return putOff(o, WATCHES, w._force);   //?OFF
  if (!w._same(w._last, value)) {
    w._last = value;
    now._starts++;
    if (w._task) cancel(w._task);
    w._task = w._run();
  }
});

/**
 * An `async computed`. `inputs` gives the cells that `call` depends on, as a list or as one value, for `same`. `_v` is the `Load`, `_last` the last ready value.
 * `bit` is the cell's own, `fallible` tells that the function gives a `Result`. `startLoads(o)`, when all of the instance are there, says that they have
 * to start, which they do in the next step of the turn. One that only computes has `late`, which calls a function when a run has been outdated for as long as it may, and gives one that drops
 * that: such a run may arrive until then. `wraps` tells that the last value can be `none`, so that it needs something around it.
 */
export const load = (o, bit, fallible, inputs, call, same = Object.is, late, wraps) => {
  const a = { _v: loading, _last: undefined, _inputs: inputs, _call: call, _same: same, _seen: undefined, _task: undefined, _bit: bit, _fallible: fallible, _again: true };
  if (wraps) a._wraps = wraps;
  a._late = late;                                 //?LATE
  a._drop = undefined;                            //?LATE
  a._isLate = false;                              //?LATE
  (o._asyncs ||= []).push(a);
  return a;
};
export const startLoads = o => mark(o, 0);
export const loading = { _tag: 0 };
export const runLoad = (o, a) => {
  a._seen = a._inputs();
  a._task = start(o, function* () {
    const value = yield* a._call(), failed = a._fallible && value._tag, got = a._fallible ? value._0 : value;
    if (!failed) a._last = a._wraps ? { _v: got } : got;
    isCurrent(a);                                 //?LATE
    // One that is outdated is still loading, for what its inputs are now.
    if (!a._late || !a._again && a._same(a._seen, a._inputs()))   //?LATE
    a._v = { _tag: failed ? 1 : 2, _0: got };
    mark(o, a._bit);
  }());
};
/** Its run isn't outdated, or there is none any more. */
export const isCurrent = a => {
  a._drop?.();
  a._drop = undefined;
  a._isLate = false;
};
/** Whether a run that is outdated goes on. The time counts from when it has become so. */
export const mayGoOn = (o, a) => {
  if (!a._late || a._again || !a._task || a._task._over || a._isLate) return false;
  a._drop ||= a._late(() => {
    a._drop = undefined;
    a._isLate = true;
    mark(o, 0);
  });
  return true;
};
export const runAsyncs = o => o._asyncs?.forEach(a => {
  const { _force: force } = now;                  //?OFF
  if (force && force !== a) return;               //?OFF
  now._isNone = false;                            //?OFF
  const inputs = a._inputs();
  if (inputs === unknown) return;                 //?SIZE
  if (a._again || !a._same(a._seen, inputs)) {
    if (mayGoOn(o, a)) return;                    //?LATE
    a._args?.();                                  //?OFF
    if (now._isNone && !force) return putOff(o, ASYNCS, () => { now._force = a, runAsyncs(o), now._force = undefined });   //?OFF
    isCurrent(a);                                 //?LATE
    a._again = false;
    now._starts++;
    a._task && cancel(a._task);
    if (a._v !== loading) a._v = loading, mark(o, a._bit);
    runLoad(o, a);
  }
  else isCurrent(a);                              //?LATE
});
/** `x.reload()`. It takes effect when the turn gets to starting async computeds. */
export const reload = (o, a) => {
  a._again = true;
  mark(o, 0);
};
