// Files of the library, for reading. They cover the editor until somebody goes back.
import { make } from './dom.js';
import { Editor } from './editor.js';

/** @typedef {{ start: { line: number, character: number }, end: { line: number, character: number } }} Range */

/** `mosaic-std:/ui/buttons.mos` is called `std/ui/buttons.mos` in programs. @param {string} uri */
export const nameOf = uri => decodeURI(uri).replace(/^mosaic-std:\/*/, 'std/');

export class Library {
  #place;
  #heard;
  /** @type {Editor | undefined} */ #editor;
  /** The text of each file. They never change. @type {Map<string, string>} */ #texts = new Map;
  /** The file that is shown. */ uri = '';

  /**
   * @param {HTMLElement} place With a head and a frame for the text.
   * @param {object} heard
   * @param {(uri: string) => Promise<string | undefined>} heard.read
   * @param {() => void} heard.select
   * @param {(event: KeyboardEvent) => boolean} heard.key
   * @param {() => void} heard.scroll
   */
  constructor(place, heard) {
    this.#place = place;
    this.#heard = heard;
  }

  /** The editor of what is shown, if anything is. */
  get editor() {
    return this.isShown ? this.#editor : undefined;
  }
  get isShown() {
    return !this.#place.hidden;
  }

  /** Opens a file at a place. Gives whether there is such a file. @param {string} uri @param {Range} range */
  async open(uri, range) {
    const text = this.#texts.get(uri) ?? await this.#heard.read(uri);
    if (text === undefined) return false;
    this.#texts.set(uri, text);
    const place = this.#place, frame = /** @type {HTMLElement} */ (place.querySelector('.editor'));
    place.hidden = false;
    if (!this.#editor) {
      this.#editor = new Editor(frame, { select: this.#heard.select, key: this.#heard.key }, true);
      frame.addEventListener('scroll', this.#heard.scroll, { passive: true });
    }
    const editor = this.#editor, { area } = editor;
    if (this.uri !== uri) {
      this.uri = uri;
      editor.open(text);
      area.ariaLabel = `${nameOf(uri)}, for reading only`;
      place.querySelector('.file')?.replaceChildren(make('span', {}, nameOf(uri)));
    }
    editor.go(editor.placeOf(range.start), editor.placeOf(range.end));
    return true;
  }
  /** Where the reader is. @returns {Range} */
  get range() {
    const editor = /** @type {Editor} */ (this.#editor), { start, end } = editor.selection;
    return { start: editor.positionOf(start), end: editor.positionOf(end) };
  }

  close() {
    this.#place.hidden = true;
  }
}
