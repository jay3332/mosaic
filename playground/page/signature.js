// The function or component between whose parentheses the caret is, above its line, with the argument that is being written.
import { make, say } from './dom.js';
import { putNear } from './near.js';
import { textIn, written } from './words.js';

/** @typedef {import('./editor.js').Editor} Editor */

/** With more letters than this, only the argument that is being written has its type. */
const SHORT = 84;

export class Signature {
  #editor;
  #card;
  #heard;
  #turn = 0;
  /** What is shown, so that nothing is said twice. */ #shown = '';
  /** Where the card is: it stays there while the caret is in the same line. */ #line = -1;
  #left = 0;
  #isAsking = false;

  /**
   * @param {Editor} editor
   * @param {HTMLElement} card
   * @param {object} heard
   * @param {(method: string, params: object) => Promise<any>} heard.ask
   * @param {() => boolean} heard.isBelow Whether what is above the line is taken.
   */
  constructor(editor, card, heard) {
    this.#editor = editor;
    this.#card = card;
    this.#heard = heard;
    editor.area.addEventListener('blur', () => this.close());
    card.addEventListener('mousedown', event => event.preventDefault());
  }

  get isShown() {
    return !this.#card.hidden;
  }

  /** @param {import('./editor.js').How} how */
  typed(how) {
    if (how === 'undo' || how === 'compose' && !this.isShown) return this.close();
    const letter = this.#editor.text[this.#editor.selection.start - 1];
    if (this.isShown || (how === 'type' || how === 'keys') && (letter === '(' || letter === ',')) this.open();
  }
  /** The caret is somewhere else. */
  follow() {
    if (this.isShown) this.open();
  }

  /** Shows it if there is one. @param {boolean} [isWanted] Somebody has asked for it. */
  open(isWanted) {
    if (isWanted) this.#shown = '';
    // A letter and the caret behind it are one question.
    if (this.#isAsking) return;
    this.#isAsking = true;
    queueMicrotask(async () => {
      this.#isAsking = false;
      const editor = this.#editor, turn = ++this.#turn, { start } = editor.selection, answer = await this.#heard.ask('textDocument/signatureHelp', { position: editor.positionOf(start) });
      if (turn !== this.#turn) return;
      const signature = answer?.signatures?.[answer.activeSignature ?? 0];
      if (signature && editor.isFocused) this.#show(signature, signature.activeParameter ?? answer.activeParameter ?? -1, start);
      else {
        this.close();
        if (isWanted) say('The caret is in no call');
      }
    });
  }

  /** @param {any} signature @param {number} active @param {number} at */
  #show({ label, parameters = [], documentation }, active, at) {
    const card = this.#card, editor = this.#editor, line = editor.lineAt(at), now = parameters[active], name = `${label} ${active}`;
    if (name !== this.#shown) {
      const isLong = label.length > SHORT, nodes = /** @type {(string | Node)[]} */ ([]);
      let from = 0;
      for (const { label: place } of parameters) {
        const [start, end] = typeof place === 'string' ? [label.indexOf(place, from), label.indexOf(place, from) + place.length] : place, text = label.slice(start, end);
        nodes.push(label.slice(from, start), place === now?.label ? make('strong', {}, text) : make('span', {}, isLong ? text.split(':', 1)[0] : text));
        from = end;
      }
      nodes.push(label.slice(from));
      const [first] = written(textIn(now ? now.documentation : documentation));
      card.replaceChildren(make('p.call', {}, nodes), first ?? '');
      card.hidden = false;
      // Everybody else has read the function's name in the text.
      say(`${now ? label.slice(...now.label) : label}. ${first?.textContent ?? ''}`);
      this.#shown = name;
    }
    card.hidden = false;
    const { left, top, bottom } = editor.rectOf(at);
    if (line !== this.#line) this.#line = line, this.#left = left;
    putNear(card, { left: this.#left - 12, top, bottom }, !this.#heard.isBelow());
  }

  /** @param {KeyboardEvent} event */
  key({ key, ctrlKey, metaKey, shiftKey, altKey }) {
    if (key === ' ' && shiftKey && (ctrlKey || metaKey) && !altKey) return this.open(true), true;
    if (key !== 'Escape' || !this.isShown) return false;
    this.close();
    return true;
  }

  close() {
    this.#turn++;
    this.#card.hidden = true;
    this.#shown = '';
    this.#line = -1;
  }
}
