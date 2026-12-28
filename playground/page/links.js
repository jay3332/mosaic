// With Ctrl or Command, names are links to where they are declared.

/** @typedef {import('./editor.js').Editor} Editor */
/** @typedef {import('./hover.js').Known} Known */

export class Links {
  #isHeld = false;
  #heard;
  /** Where the pointer is. */ #x = -1;
  #y = -1;
  /** The one that is shown. @type {{ editor: Editor, known: Known } | undefined} */ #shown;
  #turn = 0;

  /**
   * @param {HTMLElement} place Has the editors.
   * @param {object} heard
   * @param {boolean} heard.isMac There it is Command, because a click with Ctrl opens the menu.
   * @param {() => Editor} heard.editor The one that can be seen.
   * @param {(editor: Editor, at: number) => Promise<Known | undefined>} heard.ask
   * @param {(editor: Editor, at: number) => void} heard.go
   */
  constructor(place, heard) {
    this.#heard = heard;
    /** @param {KeyboardEvent | MouseEvent} event */
    const isHeld = ({ ctrlKey, metaKey, altKey, shiftKey }) => (heard.isMac ? metaKey : ctrlKey) && !altKey && !shiftKey;
    /** @param {KeyboardEvent} event */
    const hear = event => {
      if (this.#isHeld === isHeld(event)) return;
      this.#isHeld = isHeld(event);
      this.#look();
    };
    addEventListener('keydown', hear);
    addEventListener('keyup', hear);
    addEventListener('blur', () => this.clear());
    place.addEventListener('pointermove', event => {
      if (event.pointerType !== 'mouse') return;
      this.#x = event.clientX;
      this.#y = event.clientY;
      this.#isHeld = isHeld(event);
      if (this.#isHeld || this.#shown) this.#look();
    });
    place.addEventListener('pointerleave', () => {
      this.#x = this.#y = -1;
      this.clear();
    });
    place.addEventListener('click', event => {
      const editor = heard.editor();
      if (event.target === editor.area && isHeld(event)) heard.go(editor, editor.placeAt(event.clientX, event.clientY) ?? editor.selection.start);
    });
  }

  async #look() {
    const editor = this.#heard.editor(), at = this.#isHeld && this.#x >= 0 ? editor.placeAt(this.#x, this.#y) : undefined, shown = this.#shown;
    if (at !== undefined && shown?.editor === editor && shown.known.from <= at && at < shown.known.to) return;
    this.clear();
    if (at === undefined || !editor.text[at]?.trim()) return;
    const turn = this.#turn, known = await this.#heard.ask(editor, at);
    if (turn !== this.#turn || !known?.target || at < known.from || at >= known.to) return;
    this.#shown = { editor, known };
    editor.hint([{ from: known.from, to: known.to, kind: 'link' }]);
    editor.area.classList.add('linked');
  }

  clear() {
    this.#turn++;
    if (!this.#shown) return;
    const { editor } = this.#shown;
    this.#shown = undefined;
    editor.hint([]);
    editor.area.classList.remove('linked');
  }
}
