// The card that says what something is: what is wrong there, its type and its documentation. It comes when the pointer rests on a name, or with the keys.
import { make, say, withCode } from './dom.js';
import { iconIn, placeOfDrawing, withoutDrawing } from './drawings.js';
import { putNear } from './near.js';
import { textIn, written } from './words.js';

/** @typedef {import('./editor.js').Editor} Editor */
/** @typedef {{ message: string, severity: string, from: number, to: number }} Problem */
/** Where something is declared. `where` says it for people. @typedef {{ uri: string, range: { start: { line: number, character: number }, end: { line: number, character: number } }, where: string }} Target */
/** What is known about a place. @typedef {{ from: number, to: number, text: string, icon?: string, target?: Target }} Known */

/** So long the pointer rests before the card comes, and before it goes or becomes another one. */
const REST = 300, LEAVE = 150;
/** Problems are known at once, and don't wait longer than this for the rest. */
const SOON = 120;

export class Hover {
  #card;
  #heard;
  /** What the card is about, and where the caret was when it came. @type {{ editor: Editor, from: number, to: number, caret: number } | undefined} */ #shown;
  /** @type {ReturnType<typeof setTimeout> | undefined} */ #resting;
  /** Answers to older questions are for nobody. */ #turn = 0;

  /**
   * @param {HTMLElement} card Its parent has the editors, and hears where the pointer is.
   * @param {object} heard
   * @param {() => Editor} heard.editor The one that can be seen.
   * @param {(editor: Editor, at: number) => Problem[]} heard.problems
   * @param {(editor: Editor, at: number) => Promise<Known | undefined>} heard.ask
   * @param {(target: Target) => void} heard.go
   */
  constructor(card, heard) {
    this.#card = card;
    this.#heard = heard;
    const place = /** @type {HTMLElement} */ (card.parentElement);
    place.addEventListener('pointermove', event => this.#move(event));
    place.addEventListener('pointerdown', ({ target }) => {
      if (!card.contains(/** @type {Node} */ (target))) this.hide();
    });
    place.addEventListener('pointerleave', () => {
      clearTimeout(this.#resting);
      this.#turn++;
      if (this.isShown && !this.#hasFocus) this.#resting = setTimeout(() => this.hide(), LEAVE);
    });
    card.addEventListener('keydown', event => {
      if (event.key !== 'Escape') return;
      event.stopPropagation();
      const editor = this.#shown?.editor;
      this.hide();
      editor?.area.focus({ preventScroll: true });
    });
    card.addEventListener('focusout', ({ relatedTarget }) => {
      if (relatedTarget && !card.contains(/** @type {Node} */ (relatedTarget))) this.hide();
    });
  }

  get isShown() {
    return !this.#card.hidden;
  }
  get #hasFocus() {
    return this.#card.contains(document.activeElement);
  }

  /** @param {PointerEvent} event */
  #move({ pointerType, clientX, clientY, target, buttons }) {
    if (pointerType !== 'mouse') return;
    clearTimeout(this.#resting);
    // The pointer may go into it, to select its words. And whoever is in it with the keys isn't disturbed.
    if (this.#card.contains(/** @type {Node} */ (target)) || this.#hasFocus) return;
    this.#resting = setTimeout(() => {
      const editor = this.#heard.editor(), at = buttons ? undefined : editor.placeAt(clientX, clientY), shown = this.#shown;
      // Another card is in between, or a button.
      if (at === undefined || target !== editor.area) this.hide();
      else if (shown?.editor !== editor || at < shown.from || at >= Math.max(shown.to, shown.from + 1)) this.#look(editor, at, false);
    }, this.isShown ? LEAVE : REST);
  }

  /** Shows what is at a place, or hides the card if that is nothing. @param {Editor} editor @param {number} at @param {boolean} isAsked With the keys, so there is an answer in any case. */
  async #look(editor, at, isAsked) {
    const turn = ++this.#turn, letter = editor.text[at] ?? '', asked = isAsked || letter.trim() ? this.#heard.ask(editor, at) : undefined;
    /** With the pointer it is about the letter under it, and the server is generous. @param {Known | undefined} known */
    const fits = known => known && (isAsked || known.from <= at && at < known.to) ? known : undefined;
    let problems = this.#heard.problems(editor, at), known = problems.length ? await Promise.race([asked, new Promise(done => setTimeout(done, SOON))]) : await asked;
    if (turn !== this.#turn) return;
    known = fits(known);
    // The program may have been checked in between.
    problems = this.#heard.problems(editor, at);
    if (!known && !problems.length) {
      if (!isAsked) return this.hide();
      this.note('Nothing is known about this place.', editor, at);
      return;
    }
    this.#show(editor, at, problems, known);
    if (isAsked) say([...problems.map(({ message }) => message), known ? spoken(known.text) : ''].filter(Boolean).join(' ').replaceAll('`', ''));
    if (known || !asked) return;
    known = fits(await asked);
    if (known && turn === this.#turn) this.#show(editor, at, problems, known);
  }

  /** @param {Editor} editor @param {number} at @param {{ message: string, severity?: string, from?: number, to?: number }[]} problems @param {Known} [known] */
  #show(editor, at, problems, known) {
    const { from = at, to = at } = known ?? problems[0] ?? {}, card = this.#card, target = known?.target, blocks = known ? written(known.text) : [], [code] = blocks;
    if (code?.localName === 'pre') code.className = 'declaration';
    if (known?.icon) blocks.splice(1, 0, placeOfDrawing(known.icon));
    card.replaceChildren(...[
      problems.length ? make('div.wrong', {}, problems.map(({ message, severity }) => make('p', {}, severity ? make(`span.severity.${severity}`) : '', make('span', {}, withCode(message))))) : '',
      blocks.length ? make('div.words', {}, blocks) : '',
      target ? make('button.quiet.small.to', { onclick: () => {
        this.hide();
        this.#heard.go(target);
      } }, 'Go to definition', make('small', {}, target.where), make('kbd', {}, 'F12')) : '',
    ].filter(Boolean));
    card.ariaLabel = known ? `About ${editor.text.slice(from, to)}` : 'What is wrong here';
    card.hidden = false;
    card.scrollTo(0, 0);
    this.#shown = { editor, from, to, caret: editor.selection.start };
    const { left, top, bottom } = editor.rectOf(from);
    // The lines below are those that somebody reads next.
    putNear(card, { left: left - 12, top, bottom }, { side: 'above' });
  }

  /** Shows these problems, and nothing else. @param {Problem[]} problems @param {Editor} editor @param {number} at */
  tell(problems, editor, at) {
    this.hide();
    this.#show(editor, at, problems);
  }
  /** Shows a sentence. @param {string} text @param {Editor} editor @param {number} at */
  note(text, editor, at) {
    this.hide();
    this.#show(editor, at, [{ message: text }]);
    say(text);
  }

  /** Shows what is at the caret, and goes into the card if that is there already. @param {Editor} editor */
  open(editor) {
    const { start } = editor.selection, shown = this.#shown;
    if (this.isShown && shown?.editor === editor && shown.from <= start && start <= shown.to) return this.#card.focus({ preventScroll: true });
    this.hide();
    this.#look(editor, start, true);
  }

  /** The caret may be somewhere else. @param {Editor} editor */
  follow(editor) {
    const { start } = editor.selection, shown = this.#shown;
    if (shown?.editor === editor && editor.isFocused && start !== shown.caret && !(shown.from <= start && start <= shown.to)) this.hide();
  }

  /** The program has been checked again. What a name is stays right, but not what was wrong. */
  recheck() {
    if (this.isShown && this.#card.querySelector('.wrong')) this.hide();
  }

  hide() {
    clearTimeout(this.#resting);
    this.#turn++;
    if (!this.isShown) return;
    this.#card.hidden = true;
    this.#shown = undefined;
  }
}

/** What is read aloud: the first line of the code, and the first sentences. @param {string} text */
const spoken = text => {
  const [, code = ''] = /^```\w*\n(.*)/.exec(text) ?? [], [words = ''] = text.replace(/```[^]*?```/g, '').split('\n\n').map(part => part.replace(/!\[.*?\]\(.*?\)|\*+/g, '').trim()).filter(Boolean);
  return `${code.replace(/ \{$/, '')}. ${words.replaceAll('\n', ' ')}`;
};

/** What the server says about a place. @param {Editor} editor @param {any} hover @param {any} definition @param {string} own The address of the file in the editor. @param {(uri: string, line: number) => string} where @returns {Known | undefined} */
export const knownFrom = (editor, hover, definition, own, where) => {
  const text = textIn(hover?.contents), range = hover?.range;
  if (!text || !range) return;
  const from = editor.placeOf(range.start), to = editor.placeOf(range.end), target = targetFrom(definition, where);
  // Whoever is at the declaration doesn't have to go there.
  const isHere = target?.uri === own && editor.placeOf(target.range.start) === from;
  return { from, to, text: withoutDrawing(text), icon: iconIn(text), target: isHere ? undefined : target };
};
/** @param {any} definition @param {(uri: string, line: number) => string} where @returns {Target | undefined} */
export const targetFrom = (definition, where) => {
  const [first] = [definition ?? []].flat();
  if (!first) return;
  const uri = first.uri ?? first.targetUri, range = first.range ?? first.targetSelectionRange;
  return { uri, range, where: where(uri, range.start.line + 1) };
};
