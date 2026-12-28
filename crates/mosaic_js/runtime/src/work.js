// Work in the background, in place: it runs in a turn of its own, as a part of the task that waits for it.
import { clock, wait } from './task.js';

/**
 * `in_background`: steps that give what `f` gives, which has everything that it reads. What it prints and its stop belong to the turn in which it arrives, and
 * of one that is cancelled before, nothing has happened.
 */
export function* work(f) {
  yield wait(done => {
    const id = clock._set(done, 0);
    return () => clock._clear(id);
  });
  return f();
}
/** A function that works out what `f` gives when it is called first. */
export const once = f => {
  let value;
  return () => {
    if (f) value = f(), f = undefined;
    return value;
  };
};
