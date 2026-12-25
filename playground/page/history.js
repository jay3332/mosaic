// What can be undone. The browser has this too, but its own forgets everything when a page changes a text itself, as a fix does, and the only change that it
// doesn't forget takes seconds in a text of 2000 lines.

/** @typedef {{ start: number, end: number }} Selection */
/** `old` was at `from`, and `text` is there now. @typedef {{ from: number, old: string, text: string, before: Selection, after: Selection }} Step */

/** Typing goes together until there is a pause of so many milliseconds. */
const PAUSE = 800;
const MOST = 1000;

export class History {
  /** @type {(Step & { kind: string, time: number })[]} */ #past = [];
  /** @type {(Step & { kind: string, time: number })[]} */ #future = [];

  /** @param {Step} step @param {'type' | 'compose' | 'change'} how @param {number} [time] */
  add(step, how, time = performance.now()) {
    this.#future = [];
    const kind = how !== 'type' ? how : !step.old ? 'put' : !step.text ? 'drop' : 'both', last = this.#past.at(-1);
    if (last && how !== 'change' && last.kind === kind && time - last.time < PAUSE && join(last, step)) {
      last.after = step.after;
      last.time = time;
      return;
    }
    this.#past.push({ ...step, kind, time });
    if (this.#past.length > MOST) this.#past.shift();
  }

  /** Gives what has to be put back, if there is anything. */
  undo() {
    const step = this.#past.pop();
    if (!step) return;
    this.#future.push(step);
    const { from, old, text, before } = step;
    return { from, to: from + text.length, text: old, ...before };
  }
  redo() {
    const step = this.#future.pop();
    if (!step) return;
    this.#past.push(step);
    const { from, old, text, after } = step;
    return { from, to: from + old.length, text, ...after };
  }
}

/** Makes one step of two, if the second one goes on where the first one was. @param {Step} last @param {Step} step */
const join = (last, { from, old, text }) => {
  const at = from - last.from;
  if (at >= 0 && at + old.length <= last.text.length) {
    // Each line is a step of its own.
    if (text.includes('\n') || last.text.endsWith('\n')) return false;
    last.text = last.text.slice(0, at) + text + last.text.slice(at + old.length);
    return true;
  }
  if (last.text || text) return false;
  if (from + old.length === last.from) last.old = old + last.old, last.from = from;
  else if (from === last.from) last.old += old;
  else return false;
  return true;
};
