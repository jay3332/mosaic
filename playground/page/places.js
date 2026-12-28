// Places to fill in, after something was inserted that has some: Tab goes from one to the next.

/** @typedef {import('./editor.js').Editor} Editor */
/** @typedef {import('./snippet.js').Place} Place */

export class Places {
  #editor;
  /** @type {Place[]} */ #all = [];
  #at = 0;

  /** @param {Editor} editor */
  constructor(editor) {
    this.#editor = editor;
  }

  get isActive() {
    return this.#all.length > 0;
  }

  /** The first one has the selection already. The last one is where the caret goes in the end. @param {Place[]} places */
  begin(places) {
    this.#all = places.length > 1 ? places.map(place => ({ ...place })) : [];
    this.#at = 0;
    this.#mark();
  }
  end() {
    if (!this.isActive) return;
    this.#all = [];
    this.#mark();
  }

  /** The place that is filled in grows with its text, and the others move. @param {{ from: number, to: number, text: string }} change */
  move({ from, to, text }) {
    if (!this.isActive) return;
    const now = this.#all[this.#at], by = text.length - (to - from);
    // Somebody writes somewhere else now.
    if (from < now.from || to > now.to) return this.end();
    this.#all.forEach((place, i) => {
      if (i === this.#at) place.to += by;
      else if (place.from > to || place.from === to && i > this.#at) place.from += by, place.to += by;
      else if (place.from <= from && place.to >= to && place.to > place.from) place.to += by;
    });
    this.#mark();
  }

  /** @param {KeyboardEvent} event */
  key({ key, shiftKey, altKey, ctrlKey, metaKey }) {
    if (!this.isActive || altKey || ctrlKey || metaKey) return false;
    if (key === 'Escape') return this.end(), true;
    if (key !== 'Tab') return false;
    const next = this.#at + (shiftKey ? -1 : 1);
    if (next < 0) return true;
    const { from, to } = this.#all[this.#at = next];
    // After the last one there is nothing left to do.
    if (next === this.#all.length - 1) this.end();
    this.#editor.go(from, to);
    this.#mark();
    return true;
  }

  /** The caret can go to another place by itself, and leaves them all when it is in none. */
  follow() {
    if (!this.isActive) return;
    const { start, end } = this.#editor.selection, isIn = (/** @type {Place} */ { from, to }) => from <= start && end <= to;
    if (isIn(this.#all[this.#at])) return;
    const at = this.#all.findIndex(isIn);
    if (at < 0) this.end();
    else this.#at = at;
  }

  #mark() {
    this.#editor.hint(this.#all.slice(0, -1).map(({ from, to }) => ({ from, to, kind: 'place' })));
  }
}
