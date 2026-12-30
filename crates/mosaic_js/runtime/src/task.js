// Async functions are generators. Waiting is `yield`ing a function that gets the task, starts an operation, and gives back a function that drops it.
import { endless, turn, now } from './tree.js';

/** Tasks to go on with, as `[task, value]`. */
export const ready = [];

/** Runs an async function up to its first wait, as a task of an owner. */
export const start = (o, steps) => {
  const t = task(o, steps);
  // Before it runs: what it starts is newer.
  (o._tasks ||= []).push(t);
  const isTest = now._isTest;         //?TESTED
  now._isTest = false;                //?TESTED
  resume(t);
  now._isTest = isTest;               //?TESTED
  // What a removed owner starts runs up to its first wait.
  if (o._path < 0) cancel(t);
  return t;
};
/** An async function value of the instance `o`. Its tasks belong to that one, whoever calls it without waiting: `startValue`. */
export const owned = (o, f) => {
  const all = o._values ||= new WeakMap;
  let made = all.get(f);
  // The same function has to give the same value.
  if (!made) all.set(f, made = (...args) => f(...args)), made._of = o;
  return made;
};
/** Calls a function value without waiting for it. One that belongs to no instance runs for `o`. */
export const startValue = (o, f, ...args) => start(f._of || o, f(...args));
/** The same without adding it to the owner's tasks: for the parts of a tuple, which belong to the task that waits for them, and are only cancelled with it. */
export const begin = (o, steps) => {
  const t = task(o, steps);
  resume(t);
  return t;
};
export const task = (o, steps) => ({
  _owner: o,
  _steps: steps,
  _drop: undefined,     // stops what it waits for
  _then: [],            // tasks that wait for it
  _over: 0,             // 1 when finished, 2 when cancelled
  _value: undefined,
});
export const resume = (t, value) => {
  if (t._over) return;
  t._drop = undefined;
  const r = t._steps.next(value);
  if (r.done) {
    t._over = 1;
    t._value = r.value;
    leaveOwner(t);
    t._then.forEach(f => f());
  } else t._drop = r.value(t);
};
export const leaveOwner = t => {
  const tasks = t._owner._tasks, i = tasks ? tasks.indexOf(t) : -1;
  if (i >= 0) tasks.splice(i, 1);
};
/** From the inside out: drops the operation it waits for, then runs `defer`s, which are `finally` blocks. */
export const cancel = t => {
  if (t._over) return;
  t._over = 2;
  leaveOwner(t);
  if (now._ends) return now._ends(() => t._drop?.()), now._ends(() => t._steps.return());   //?AGAIN
  t._drop?.();
  t._steps.return();
};
/** An operation has finished, which is a turn. */
export const wake = (t, value) => { t._over || turn(resume, t, value) };
/** Waits for an operation: `begin` gets a function to call with the result, and gives one that drops the operation. Its result is ignored after that. */
export const wait = begin => t => {
  let over;
  const drop = begin(value => over || (over = true, wake(t, value)));
  return () => (over = true, drop?.());
};

/** `await task` */
export function* join(t) {
  if (t._over !== 1) yield me => {
    const f = () => ready.push([me]);
    t._then.push(f);
    return () => t._then.splice(t._then.indexOf(f), 1);
  };
  return t._value;
}
/**
 * `await (f(), g())`, which is `yield* all([begin(o, f()), begin(o, g())])`. Tasks with names can be among them: they belong to the owner, and go on when this
 * is cancelled.
 */
export function* all(tasks) {
  const left = tasks.filter(t => t._over !== 1);
  if (left.length) yield me => {
    let n = left.length;
    left.forEach(t => t._then.push(() => --n || ready.push([me])));
    return () => left.reverse().forEach(t => t._owner._tasks?.includes(t) || cancel(t));
  };
  return tasks.map(t => t._value);
}
/**
 * `first(a, b)` of `std.tasks`: what the first of the works gives that ends. The others are cancelled in the same step, the last one that was started
 * first, and those that haven't started never do.
 */
export function* firstOf(o, works) {
  const calls = [];
  const stop = () => { while (calls.length) cancel(calls.pop()) };
  for (const work of works) {
    const t = begin(o, work());
    if (t._over) return stop(), t._value;
    calls.push(t);
  }
  return yield me => {
    calls.forEach(t => t._then.push(() => { ready.push([me, t._value]), stop() }));
    return stop;
  };
}
/** `items.map_async(change, at_once)`: as many tasks as may run at once, each of which takes the next item until there are none. */
export function* mapAsync(o, items, change, atOnce) {
  const results = [];
  let next = 0;
  const work = function* () {
    while (next < items.length) {
      const i = next++;
      results[i] = yield* call(change(items[i]));
    }
  };
  yield* all(Array.from({ length: Math.min(Math.max(atOnce, 1), items.length) }, () => begin(o, work())));
  return results;
}
/** The same where the results are `Bytes`. */
export function* mapBytes(...all) {
  return new Uint8Array(yield* mapAsync(...all));
}
/**
 * `await f()` in a program that waits for stored tasks, where several may go on at once: whoever waits for a call that has waited goes to the end of
 * the queue. In other programs `yield* f()` is the same.
 */
export function* call(steps) {
  let waited = false, r = steps.next(), value;
  try {
    while (!r.done) {
      waited = true;
      value = yield r.value;
      r = steps.next(value);
    }
  } finally {
    r.done || steps.return();
  }
  if (waited && ready.length) yield me => { ready.push([me]) };
  return r.value;
}
/** What a `mount` ends with when it has `defer`s: they run when the instance is removed, after its tasks are cancelled. */
export const parked = t => {
  leaveOwner(t);
  (t._owner._parked ||= []).push(t);
};

/** The time as timers see it. Tests put other functions in. */
export const clock = {
  _now: () => performance.now(),
  _date: () => Date.now(),   //?TIME
  _set: (f, ms) => setTimeout(f, ms),
  _clear: id => clearTimeout(id),
};
/** `clock.now()`, in ms since 1970: stays the same for a whole turn, and is never earlier than in the turn before. */
export const turnTime = () => {
  if (!now._timed) now._timed = true, now._time = Math.max(now._time, clock._date());
  return now._time;
};
/** Timers in the order in which they fire: when they are due, then when they were made. */
export const timers = { _list: [], _id: undefined };
/** Runs `f` as a turn after a time. Gives a function that stops it. */
export const after = (ms, f, from = clock._now()) => {
  const list = timers._list, timer = [from + (ms > 0 ? ms : 0), f];
  let i = list.length;
  while (i && list[i - 1][0] > timer[0]) i--;
  list.splice(i, 0, timer);
  if (!i) arm();
  return () => {
    i = list.indexOf(timer);
    if (i >= 0) list.splice(i, 1);
  };
};
/** The same for what views wait for, such as a long press: short, and with a timer of its own. A test puts another one in, which goes by the time that it lets pass. */
export const waits = {
  _after: (ms, f) => {
    const id = clock._set(() => turn(f), ms);
    return () => clock._clear(id);
  },
};
export const arm = () => {
  const list = timers._list;
  clock._clear(timers._id);
  // A longer wait than setTimeout can do ends early, and goes on.
  if (list.length) timers._id = clock._set(fire, Math.min(Math.max(list[0][0] - clock._now(), 0), 2147483647));
};
export const fire = () => {
  const time = clock._now(), list = timers._list;
  try {
    // One that a turn adds waits for the next time, so that a loop of short sleeps leaves room for the page.
    for (let n = list.length; n-- && list.length && list[0][0] <= time;) turn(list.shift()[1]);
  } finally {
    arm();
  }
};
/**
 * Tasks that wait with `until`, those that have waited longest first, as `[task, holds, isTest]`. The code of a test runs outside of turns, and isn't asked in
 * one: what it waits for can be about views. What it spawns is as in the program, and sees the views as they were updated last.
 */
export const waitingFor = [];
/** `until(holds)` of `std.tasks`, when it doesn't hold yet. */
export function* untilHolds(holds) {
  yield t => {
    const own = [t, holds];
    own.push(now._isTest && !now._busy);   //?TESTED
    waitingFor.push(own);
    return () => { waitingFor.splice(waitingFor.indexOf(own), 1) };
  };
}
/** Lets the first task go on whose `until` holds, of the program or of a test. Only one, because it may change that for the others. */
export const letGo = (
  isTest = false   //?TESTED
) => {
  const i = waitingFor.findIndex(own =>
    own[2] === isTest &&   //?TESTED
    own[1]());
  if (i < 0) return;
  if (now._freed++ === 1e4) endless();
  resume(waitingFor.splice(i, 1)[0][0]);
  return 1;
};
/** `clock.sleep`: the time stands still during a turn. */
export function* sleep(ms) {
  yield t => after(ms, () => resume(t), now._clock ??= clock._now());
}
/** `clock.frame`: the time from now to the next frame. The turn after it is at the time of that frame. */
export function* frame() {
  const from = now._clock ??= clock._now();
  return yield t => {
    const id = requestAnimationFrame(time => turn(() => {
      now._clock = time;
      now._timed = true;                                                              //?TIME
      now._time = Math.max(now._time, clock._date() - Math.max(clock._now() - time, 0));   //?TIME
      resume(t, Math.max(time - from, 0));
    }));
    return () => cancelAnimationFrame(id);
  };
}
