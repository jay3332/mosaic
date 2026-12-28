// The function or component between whose parentheses the caret is, above its line, with the argument that is being written.
import { make, say } from './dom.js';
import { putNear } from './near.js';
import { textIn, written } from './words.js';

/** @typedef {import('./editor.js').Editor} Editor */

/** With more letters than this, only the argument that is being written has its type. */
const SHORT = 84;
/** Longer names are cut, because everybody can read them in the text. */
const NAME = 28;

export class Signature {
  #editor;
  #card;
  #heard;
  #turn = 0;
  /** What is shown, and where the caret was. @type {{ name: string, label: string, parameters: any[], now: any, first?: HTMLElement, at: number } | undefined} */ #shown;
  /** Where the card is: it stays there while the caret is in the same line. */ #line = -1;
  #left = 0;
  #isAsking = false;
  /** Where the caret was in the last question. */ #caret = -1;

  /**
   * @param {Editor} editor
   * @param {HTMLElement} card
   * @param {object} heard
   * @param {(method: string, params: object) => Promise<any>} heard.ask
   * @param {() => 'above' | 'below' | undefined} heard.taken On which side of the line there is a list.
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
    if (this.isShown && this.#editor.selection.start !== this.#caret) this.open();
  }

  /** Shows it if there is one. @param {boolean} [isWanted] Somebody has asked for it. */
  open(isWanted) {
    if (isWanted) this.#shown = undefined;
    // A letter and the caret behind it are one question.
    if (this.#isAsking) return;
    this.#isAsking = true;
    queueMicrotask(async () => {
      this.#isAsking = false;
      const editor = this.#editor, turn = ++this.#turn, start = this.#caret = editor.selection.start, answer = await this.#heard.ask('textDocument/signatureHelp', { position: editor.positionOf(start) });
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
    const now = parameters[active], name = `${label} ${active}`, [first] = written(textIn(now ? now.documentation : documentation)), isNew = name !== this.#shown?.name;
    this.#shown = { name, label, parameters, now, first, at };
    // Everybody else has read the function's name in the text.
    if (isNew) say(`${now ? label.slice(...now.label) : label}. ${first?.textContent ?? ''}`);
    this.place();
  }

  /** Shows what there is room for, on the side of the line where no list is. */
  place() {
    if (!this.#shown) return;
    if (!this.#editor.isInSight(this.#shown.at)) return this.close();
    const card = this.#card, editor = this.#editor, { label, parameters, now, first, at } = this.#shown, line = editor.lineAt(at), { left, top, bottom } = editor.rectOf(at), taken = this.#heard.taken();
    if (line !== this.#line) this.#line = line, this.#left = left;
    const where = { left: this.#left - 12, top, bottom }, options = { side: /** @type {'above' | 'below'} */ (taken === 'above' ? 'below' : 'above'), isOnlyThere: !!taken, top: 4 };
    card.hidden = false;
    card.replaceChildren(make('p.call', {}, callOf(label, parameters, now)), first ?? '');
    if (!putNear(card, where, options).isWhole) {
      card.replaceChildren(make('p.call', {}, now ? [nameIn(label, parameters), now === parameters[0] ? '' : '… ', make('strong', {}, label.slice(...now.label)), now === parameters.at(-1) ? '' : ' …', ')'] : label));
      putNear(card, where, options);
    }
  }

  /** @param {KeyboardEvent} event */
  key({ key, ctrlKey, metaKey, shiftKey, altKey }) {
    if (key === ' ' && shiftKey && (ctrlKey || metaKey) && !altKey) return this.open(true), true;
    // It comes by itself, so Escape means what it always does in the editor, too: Tab leaves it next.
    if (key === 'Escape') this.close();
    return false;
  }

  close() {
    this.#turn++;
    this.#card.hidden = true;
    this.#shown = undefined;
    this.#line = -1;
  }
}

/** The call with the argument that is being written. Only that one has its type if the others would make it long. @param {string} label @param {any[]} parameters @param {any} now */
const callOf = (label, parameters, now) => {
  const nodes = /** @type {(string | Node)[]} */ ([]);
  let at = 0;
  for (const parameter of parameters) {
    const [from, to] = parameter.label, text = label.slice(from, to);
    nodes.push(at ? label.slice(at, from) : nameIn(label, parameters), parameter === now ? make('strong', {}, text) : label.length > SHORT ? text.split(':', 1)[0] : text);
    at = to;
  }
  return [...nodes, label.slice(at)];
};
/** The name with its parenthesis. @param {string} label @param {any[]} parameters */
const nameIn = (label, [{ label: [end] }]) => end > NAME ? `${label.slice(0, NAME - 4)}…(` : label.slice(0, end);
