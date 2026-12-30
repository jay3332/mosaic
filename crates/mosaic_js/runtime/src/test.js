// What the code of tests needs.
import { stop } from './stop.js';
import { emptyInside, finish, idle, inside, standIn, untilIdle } from './outside.js';
import { randomFrom } from './service.js';
import { sight } from './env.js';
import { focusing, typingNow } from './focus.js';
import { loadStage, scenes } from './scene.js';
import { letGo, resume, wait } from './task.js';
import { child, endRemoved, kill, now, top, turn } from './tree.js';

/**
 * Runs a test from the list `tests`, outside of all turns, until its end. `given` puts what the test has after `with` into the scope of the owner that it
 * gets, for this test alone. What it started is gone then. A program that has stopped can't run another one, and an error in the result of a foreign
 * function has to be caught where the test runs.
 */
export const runTest = async (test, given) => {
  emptyInside();
  now._isTest = true;
  // No picture is shown, but what is where in one counts.
  scenes._test = { _isStill: () => true, _now: () => 0 };                   //?SPACE
  await loadStage();                                                         //?SPACE
  // Only the test says what there is to see, and not the browser.
  Object.assign(sight, { _on: true, _visible: true, _active: true, _full: false, _all: [] });
  const scope = top._scope;                                                  //?SCOPE
  given?.(top);                                                              //?SCOPE
  const o = child(top), steps = test(o);
  for (let r = steps?.next ? steps.next() : { done: true }, got; !r.done; r = steps.next(got[0])) {
    got = undefined;
    r.value(standIn(value => { got = [value] }));
    for (;;) {
      untilIdle();
      if (got) break;
      if (letGo(true)) continue;                                             //?UNTIL
      if (!inside._open) stop('test.waits', 'the test waits for something that never happens');
      await new Promise(done => setTimeout(done));
    }
  }
  // What the last lines of the test have changed is followed before everything goes, and no view hears of that.
  turn(idle);
  focusing._nodes = [], focusing._around = [], focusing._past = [];
  typingNow._v = false;                                                          //?TYPING
  turn(kill, o);
  top._in.splice(top._in.indexOf(o), 1);
  // Its services end in one turn, the last first. The next test makes new ones.
  turn(() => { while (top._services) kill(top._in.splice(--top._services, 1)[0]), endRemoved() });   //?SCOPE
  top._made = {}, top._scope = scope;                                        //?SCOPE
};
/** `expect` isn't true. Of a comparison, both sides are shown. */
export const fails = (...sides) => stop('test.expect', "this isn't true" + (sides.length ? `: the left side is ${sides[0]}, the right side is ${sides[1]}` : ''));
/** Text as it is written in a program. */
export const showText = text => '"' + text.replace(/["\\\p{C}\p{Z}]/gu, c => c === ' ' ? c : c === '"' || c === '\\' ? '\\' + c
  : { '\0': '\\0', '\t': '\\t', '\n': '\\n', '\r': '\\r' }[c] ?? `\\u{${c.codePointAt().toString(16)}}`) + '"';
/** The items of a collection, until there is enough to see. */
export const showAll = (open, items, show, close) => {
  let text = open, i = 0;
  for (const item of items) {
    if (i++) text += ', ';
    if (text.length > 2000) {
      text += '…';
      break;
    }
    text += show(item);
  }
  return text + close;
};

// `TestClock`, whose time moves only by `advance` and `skip`. `at` is the moment at which it starts, and `o` its instance.
export const testTime = (o, at) => {
  if (!inside._clocks.has(o)) inside._clocks.set(o, at), o._moved = at + inside._passed;
  return o._moved;
};
/** Waits until `ms` have passed. `frame` is how long a frame is, for code that gets the time that has passed. */
export function* testSleep(o, at, ms, frame) {
  return yield t => {
    const timers = o._timers ||= [], timer = [testTime(o, at) + (ms > 0 ? ms : 0), t, frame];
    let i = timers.length;
    while (i && timers[i - 1][0] > timer[0]) i--;
    timers.splice(i, 0, timer);
    return () => {
      i = timers.indexOf(timer);
      if (i >= 0) timers.splice(i, 1);
    };
  };
}
/** `in_background`: arrives when the action is done, or as much later as the `TestClock` says, if `o` is one. */
export function* testWork(o, f) {
  const takes = o?.$work?.() ?? 0;
  yield* takes > 0 ? testSleep(o, o.$at().$ms, takes) : function* () { yield wait(done => finish(done, inside._works)) }();
  return f();
}
/** Calls `f` in a turn when a `TestClock` has gone on by `ms`. Other clocks say nothing about time. Gives a function that drops it. */
export const testLater = (o, ms, f) => o?.$work ? testSleep(o, o.$at().$ms, ms).next().value(standIn(f)) : idle;
/** Takes what is new for a frame, and is never found to have something. */
export const aside = list => list && { length: 0, push: (...all) => list.push(...all) };
/** Runs `f`, whose turns have no frame in between: what is new after them is mounted and told its size at the end. */
export const dueNow = f => {
  const mounts = now._mounts, first = now._first;
  now._mounts = aside(mounts), now._first = aside(first);
  f();
  now._mounts = mounts, now._first = first;
  if (mounts?.length || first?.length) turn(idle);
};
/**
 * Lets time pass. What waits for a moment on the way goes on in a turn of its own. While something moves in a window, that has a frame every 16 ms, and one at
 * the end. Not with `alone`, for the second clock when all of them go on.
 */
export const advance = (o, at, ms, alone) => {
  untilIdle();
  const start = testTime(o, at), end = start + (ms > 0 ? ms : 0), timers = o._timers ||= [], motion = alone ? undefined : inside._motion;
  const goTo = time => {
    motion?._pass(time - o._moved);
    o._moved = time;
  };
  for (let moments = 0; ;) {
    const now = o._moved, frame = motion?._goes() ? start + (Math.floor((now - start) / 16 + 1e-6) + 1) * 16 : Infinity,
      next = Math.max(Math.min(timers[0]?.[0] ?? Infinity, frame, now + (motion?._next() ?? Infinity)), now);
    if (next > end || next === Infinity) break;
    if (next > now) moments = 0;
    else if (++moments > 10000) stop('turn.endless', 'things that wait for no time come again and again');
    goTo(next);
    // Those that come while these go on have to wait for the next round.
    dueNow(() => {
      for (const timer of timers.filter(([due]) => due <= next)) if (timers.includes(timer)) {
        timers.splice(timers.indexOf(timer), 1);
        turn(resume, timer[1], timer[2] && timer[2] + next - timer[0]);
      }
    });
    untilIdle();
    motion?._frame();
  }
  goTo(end);
  motion?._frame();
};
/** Lets time pass in one step. What waits for a moment on the way goes on at its end. */
export const skip = (o, at, ms) => {
  untilIdle();
  const by = ms > 0 ? ms : 0;
  o._moved = testTime(o, at) + by;
  inside._motion?._pass(by);
  advance(o, at, 0);
};
/** What the functions of `TestSocket`, `TestGamepad` and `TestSpeech` end with: the program goes on until it is idle. In a turn, it does that anyway. */
export const testSettle = () => { if (!now._busy) untilIdle() };
/** `random.float` of a `TestRandom`. */
export const testFloat = (o, seed) => (o._random ||= randomFrom(seed))();
