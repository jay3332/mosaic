// What the code of tests needs.
import { stop } from './stop.js';
import { emptyInside, inside, standIn, untilIdle } from './outside.js';
import { randomFrom } from './service.js';
import { resume } from './task.js';
import { child, kill, top, turn } from './tree.js';

/**
 * Runs a test from the list `tests`, outside of all turns, until its end. `given` puts what the test has after `with` into the scope of the owner that it
 * gets, for this test alone. What it started is gone then. A program that has stopped can't run another one, and an error in the result of a foreign
 * function has to be caught where the test runs.
 */
export const runTest = async (test, given) => {
  emptyInside();
  const scope = top._scope;                                                  //?SCOPE
  given?.(top);                                                              //?SCOPE
  const o = child(top), steps = test(o);
  for (let r = steps?.next ? steps.next() : { done: true }, got; !r.done; r = steps.next(got[0])) {
    got = undefined;
    r.value(standIn(value => { got = [value] }));
    for (;;) {
      untilIdle();
      if (got) break;
      if (!inside._open) stop('test.waits', 'the test waits for something that never happens');
      await new Promise(done => setTimeout(done));
    }
  }
  turn(kill, o);
  top._in.splice(top._in.indexOf(o), 1);
  // Its services end in turns of their own, the last first. The next test makes new ones.
  while (top._services) turn(kill, top._in.splice(--top._services, 1)[0]);   //?SCOPE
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
export const testTime = (o, at) => o._moved ?? at;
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
/** Lets time pass. What waits for a moment on the way goes on in a turn of its own. */
export const advance = (o, at, ms) => {
  untilIdle();
  const end = testTime(o, at) + (ms > 0 ? ms : 0), timers = o._timers ||= [];
  for (let moments = 0; timers.length && timers[0][0] <= end;) {
    const now = testTime(o, at), next = Math.max(timers[0][0], now);
    if (next > now) moments = 0;
    else if (++moments > 10000) stop('turn.endless', 'things that wait for no time come again and again');
    o._moved = next;
    // Those that come while these go on have to wait for the next round.
    for (const timer of timers.filter(([due]) => due <= next)) if (timers.includes(timer)) {
      timers.splice(timers.indexOf(timer), 1);
      turn(resume, timer[1], timer[2] && timer[2] + next - timer[0]);
    }
    untilIdle();
  }
  o._moved = end;
};
/** Lets time pass in one step. What waits for a moment on the way goes on at its end. */
export const skip = (o, at, ms) => {
  untilIdle();
  o._moved = testTime(o, at) + (ms > 0 ? ms : 0);
  advance(o, at, 0);
};
/** `random.float` of a `TestRandom`. */
export const testFloat = (o, seed) => (o._random ||= randomFrom(seed))();
