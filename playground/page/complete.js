// What can stand at the caret, in a list that comes while somebody writes. On a phone it is a row above the keyboard.
//
// Nothing is ever inserted that nobody chose: the first entry only has a quiet mark, and Tab takes it. Enter takes what was chosen with the arrows, and is a line
// break otherwise. The list stays where it is while a word is written, and answers of the compiler never hold up a letter: until there is a new one, the entries of
// the last one are shown that still fit.
import { icon, make, say } from './dom.js';
import { drawing, iconIn, withoutDrawing } from './drawings.js';
import { fitting } from './match.js';
import { putBeside, putNear } from './near.js';
import { readSnippet } from './snippet.js';
import { isLetter, wordAt } from './text.js';
import { textIn, written } from './words.js';

/** @typedef {import('./editor.js').Editor} Editor */
/** @typedef {import('./editor.js').Piece} Piece */
/** @typedef {import('./editor.js').How} How */
/**
 * An entry of the list. `item` is what the server has sent, `from` where its text goes, and `after` how much of what stands after the caret it replaces.
 * @typedef {{ item: any, name: string, searched: string, from: number, after: number, details: string, about?: Promise<string> }} Entry
 */
/** What the server has offered for a word that begins at `from`. @typedef {{ from: number, entries: Entry[], isPart: boolean }} Offer */

/** After one of these there may be something without a letter. The server knows whether. */
const SIGNS = '.(,:{$ ';
/** So long nobody types before it is said aloud that there is a list, and before pictures are asked for. */
const REST = 600, SOON = 80;
/** Documentation needs so many pixels beside the list. */
const LEAST = 240;
/** So many entries are in the row of a phone, and so many can be seen in the list, with some more. */
const ROW = 24, SEEN = 14;
/** How high an entry is, as in the style sheet, in the size of the letters of the page. */
const HEIGHT = 1.625;

/** Pictures for the kinds that the protocol has numbers for. */
const kinds = /** @type {Record<number, string>} */ ({
  2: 'parentheses', 3: 'parentheses', 5: 'tag', 6: 'variable', 7: 'component', 8: 'blocks', 9: 'package', 10: 'tag', 12: 'hash', 13: 'list', 14: 'key', 19: 'folder', 20: 'circle_dot', 21: 'diamond', 22: 'braces',
  23: 'zap', 25: 'braces',
});

export class Completion {
  #editor;
  #heard;
  #card;
  /** Has the height of all entries, and only those that can be seen. */ #all = make('div.all');
  #about;
  #row;
  /** @type {Offer | undefined} */ #offer;
  /** The entries that fit what is typed now, with the places of the typed letters. @type {{ entry: Entry, places: number[] }[]} */ #found = [];
  #at = 0;
  /** Somebody went to the entry, so Enter takes it. */ #isChosen = false;
  /** Where the word begins that a question is about that has no answer yet. @type {number | undefined} */ #asked;
  /** Where the word begins in which nobody wants to see the list. */ #unwanted = -1;
  /** The place of the caret, as of the last letter. */ #caret = -1;
  #turn = 0;
  /** @type {ReturnType<typeof setTimeout> | undefined} */ #resting;
  /** @type {ReturnType<typeof setTimeout> | undefined} */ #soon;
  #isAbove = false;
  /** The first entry that is in the page. */ #first = 0;
  #isScrolled = false;

  /**
   * @param {Editor} editor
   * @param {{ card: HTMLElement, about: HTMLElement, row: HTMLElement }} places The list, the documentation of an entry, and the row of a phone.
   * @param {object} heard
   * @param {(method: string, params: object, options?: { isLast?: boolean }) => Promise<any>} heard.ask
   * @param {() => boolean} heard.isTouched Whether the keyboard is one on the screen.
   * @param {(places: import('./snippet.js').Place[]) => void} heard.done Something was inserted, with these places to fill in.
   * @param {() => void} heard.show The list is there now.
   */
  constructor(editor, { card, about, row }, heard) {
    this.#editor = editor;
    this.#card = card;
    this.#about = about;
    this.#row = row;
    this.#heard = heard;
    card.append(this.#all);
    card.addEventListener('scroll', () => {
      const { scrollTop } = card, first = Math.max(Math.floor(scrollTop / this.#height) - 1, 0);
      this.#isScrolled = scrollTop > 0;
      if (first !== this.#first) this.#first = first, this.#fill();
    }, { passive: true });
    for (const place of [card, about, row]) place.addEventListener('mousedown', event => {
      // The caret stays in the text. In the documentation there are words to select, and links.
      if (place !== about) event.preventDefault();
    });
    for (const place of [card, row]) place.addEventListener('click', ({ target }) => {
      const option = /** @type {Element} */ (target).closest('[role=option]');
      if (option) this.#take(Number(option.id.split('-')[1]));
    });
    editor.area.addEventListener('blur', () => setTimeout(() => {
      if (!about.contains(document.activeElement) && !editor.isFocused) this.close();
    }));
    editor.area.addEventListener('compositionstart', () => {
      if (!heard.isTouched()) this.close();
    });
    editor.area.setAttribute('aria-autocomplete', 'list');
  }

  get #height() {
    return HEIGHT * parseFloat(getComputedStyle(document.documentElement).fontSize);
  }
  get isShown() {
    return !this.#card.hidden || !this.#row.hidden;
  }
  /** On which side of the line the list is. */
  get side() {
    return this.#card.hidden ? undefined : this.#isAbove ? 'above' : 'below';
  }

  /** Something was typed, or changed in another way. @param {Piece} change @param {How} how */
  typed({ from, text: put }, how) {
    const { start, end } = this.#editor.selection, text = this.#editor.text, isTouched = this.#heard.isTouched();
    this.#caret = start;
    clearTimeout(this.#resting);
    // What isn't typed asks for nothing. And with an input method, a word is finished before anybody can say something about it, but keyboards on a screen write every
    // word in this way.
    if (start !== end || how === 'change' || how === 'undo' || how === 'compose' && !isTouched) return this.close();
    const typed = text.slice(from, start), letter = text[start - 1] ?? '', first = this.#offer?.from ?? this.#asked;
    if (first !== undefined && first <= from && start >= first && !typed.includes('\n') && this.#goesOn(first, start, letter)) return this.#update(start);
    this.close();
    const word = wordAt(text, start).from;
    // A key can also move lines or make comments of them. And keyboards on a screen write several letters at once.
    if (!put || !typed || typed.includes('\n') || typed.length > 1 && !isTouched) return;
    if (start - word === typed.length) this.#unwanted = -1;
    if (isLetter(letter)) {
      if (!/\p{N}/u.test(text[word]) && word !== this.#unwanted) this.#ask(word);
    } else if (SIGNS.includes(letter) && !(letter === ' ' && /^\s?$/.test(text[start - 2] ?? ''))) this.#ask(start, letter);
  }

  /** Whether what is typed still is about the same word. @param {number} first @param {number} start @param {string} letter */
  #goesOn(first, start, letter) {
    const word = this.#editor.text.slice(first, start), small = word.toLowerCase();
    // Names of modules have other signs in them too, but after one that asks something else begins.
    return [...word].every(isLetter) || !SIGNS.includes(letter) && !!this.#offer?.entries.some(({ searched }) => searched.toLowerCase().startsWith(small));
  }

  /** Somebody wants to see what there is. */
  open() {
    const { start, end } = this.#editor.selection;
    if (start !== end) return;
    this.close();
    this.#caret = start;
    this.#ask(wordAt(this.#editor.text, start).from, '', true);
  }

  /** @param {number} from Where the word begins. @param {string} [sign] The one that was typed just now. @param {boolean} [isWanted] */
  async #ask(from, sign, isWanted) {
    const editor = this.#editor, turn = ++this.#turn, at = this.#caret;
    if (!this.#offer) this.#asked = from;
    const answer = await this.#heard.ask('textDocument/completion', { position: editor.positionOf(at), context: sign ? { triggerKind: 2, triggerCharacter: sign } : { triggerKind: 1 } });
    if (turn !== this.#turn) return;
    this.#asked = undefined;
    const items = /** @type {any[]} */ (Array.isArray(answer) ? answer : answer?.items ?? []);
    // Since the question, only letters were typed or deleted in the same word, so the places are still right.
    const entries = items.map(item => entryOf(editor, item, at)), chosen = this.#isChosen && this.#found[this.#at]?.entry.name;
    // After a point, the server may mean another word than the one that the question began with.
    this.#offer = { from: entries[0]?.from ?? from, entries, isPart: !!answer?.isIncomplete };
    this.#update(this.#caret, at);
    if (!this.isShown) {
      if (isWanted) say('There are no suggestions');
      return;
    }
    const again = chosen ? this.#found.findIndex(({ entry }) => entry.name === chosen) : -1;
    if (again >= 0 || isWanted) this.#go(Math.max(again, 0));
  }

  /** Shows what fits the text before the caret. @param {number} start @param {number} [askedAt] Where the caret was in the question that has an answer now. */
  #update(start, askedAt) {
    const offer = this.#offer;
    if (!offer) return;
    const typed = this.#editor.text.slice(offer.from, start);
    this.#found = fitting(offer.entries, typed);
    this.#at = 0;
    this.#isChosen = false;
    // There can be more that fits now than the server has sent.
    if (offer.isPart && start !== askedAt && typed) this.#ask(offer.from);
    // What is there already doesn't have to be offered.
    if (this.#found.every(({ entry }) => entry.item.textEdit?.newText === typed)) return this.#hide();
    this.#show();
  }

  #show() {
    const isNew = !this.isShown, { area } = this.#editor;
    if (this.#heard.isTouched()) {
      this.#row.hidden = false;
      this.#row.replaceChildren(...this.#found.slice(0, ROW).map(({ entry, places }, i) => this.#option(entry, places, i)));
      if (isNew) this.#row.scrollTo(0, 0);
      return;
    }
    this.#card.hidden = false;
    if (isNew) {
      area.setAttribute('aria-controls', this.#card.id);
      this.#tellThatItIsThere();
    }
    this.#all.style.setProperty('--count', String(this.#found.length));
    if (isNew) this.place(), this.#heard.show();
    // Nothing here asks how large something is, because then the browser would have to measure the whole text with every letter.
    if (this.#isScrolled) this.#card.scrollTo(0, 0);
    this.#first = 0;
    this.#fill();
    this.#about.hidden = true;
    clearTimeout(this.#soon);
    this.#soon = setTimeout(() => this.#draw(), SOON);
  }
  /** Not with every letter, and not if it is gone again. */
  #tellThatItIsThere() {
    setTimeout(() => {
      if (this.isShown && !this.#isChosen) say(this.#found.length === 1 ? 'One suggestion' : `${this.#found.length} suggestions`);
    }, REST);
  }

  /** Puts the list below the word, or above it. It doesn't move while the word is written. */
  place() {
    if (this.#card.hidden || !this.#offer) return;
    if (!this.#editor.isInSight(this.#offer.from)) return this.close();
    const { left, top, bottom } = this.#editor.rectOf(this.#offer.from), padding = 2.125 * parseFloat(getComputedStyle(document.documentElement).fontSize);
    // Names are right below what is typed.
    this.#isAbove = putNear(this.#card, { left: left - padding, top, bottom }).isAbove;
    if (!this.#about.hidden) this.#about.hidden = !putBeside(this.#about, this.#card, LEAST);
  }

  /** Has the entries in the page that can be seen. */
  #fill() {
    const first = this.#first;
    this.#all.replaceChildren(...this.#found.slice(first, first + SEEN).map(({ entry, places }, i) => {
      const option = this.#option(entry, places, first + i);
      option.style.setProperty('--at', String(first + i));
      return option;
    }));
    this.#point();
  }

  /** @param {Entry} entry @param {number[]} places @param {number} i @returns {HTMLElement} */
  #option(entry, places, i) {
    const { name, searched, item, details } = entry, isNow = i === this.#at, by = name.indexOf(searched), letters = new Set(by < 0 ? [] : places.map(place => place + by));
    /** The typed letters are marked, those in a row together. @type {(string | Node)[]} */
    const parts = [];
    for (let at = 0; at < name.length;) {
      const isMarked = letters.has(at);
      let end = at;
      while (end < name.length && letters.has(end) === isMarked) end++;
      const part = name.slice(at, at = end);
      parts.push(isMarked ? make('b', {}, part) : part);
    }
    return make('div.entry', { role: 'option', id: `suggestion-${i}`, 'aria-selected': String(isNow && this.#isChosen), 'aria-setsize': this.#found.length, 'aria-posinset': i + 1, 'aria-label': [name, details].filter(Boolean).join(', '), 'data-now': isNow ? '' : undefined },
      markOf(entry), make('span.name', {}, parts), details && make('small', {}, details));
  }

  /** Tells where one is in the list. */
  #point() {
    if (this.#isChosen) this.#editor.area.setAttribute('aria-activedescendant', `suggestion-${this.#at}`);
    else this.#editor.area.removeAttribute('aria-activedescendant');
  }

  /** Chooses an entry. @param {number} at */
  #go(at) {
    this.#at = at;
    this.#isChosen = true;
    if (!this.#row.hidden) {
      for (const [i, option] of [...this.#row.children].entries()) option.toggleAttribute('data-now', i === at), option.ariaSelected = String(i === at);
      this.#row.children[at]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      return this.#point();
    }
    const card = this.#card, height = this.#height, top = at * height, { clientHeight, scrollTop } = card;
    if (top < scrollTop) card.scrollTop = top;
    else if (top + height > scrollTop + clientHeight) card.scrollTop = top + height - clientHeight + 2 * parseFloat(getComputedStyle(card).paddingTop);
    this.#first = Math.max(Math.floor(card.scrollTop / height) - 1, 0);
    this.#fill();
    this.#draw();
    clearTimeout(this.#resting);
    // While somebody runs through the list, nothing flickers beside it.
    this.#resting = setTimeout(() => this.#explain(), this.#about.hidden ? 0 : SOON);
  }

  /** @param {Entry} entry What the server knows about it, once somebody wants to. */
  #aboutOf(entry) {
    const { item } = entry;
    return entry.about ??= item.documentation || !item.data ? Promise.resolve(textIn(item.documentation)) : this.#heard.ask('completionItem/resolve', item, { isLast: false }).then(more => textIn(more?.documentation));
  }

  /** Shows the documentation of the entry, if there is some, and room for it. */
  async #explain() {
    const entry = this.#found[this.#at]?.entry;
    if (this.#card.hidden || !entry) return;
    const all = await this.#aboutOf(entry), text = withoutDrawing(all), name = iconIn(all), picture = name && await drawing(name), about = this.#about;
    if (entry !== this.#found[this.#at]?.entry || this.#card.hidden) return;
    const color = colorIn(text), blocks = color ? [make('p', {}, swatch(color), make('code', {}, color))] : written(text), [code] = blocks;
    if (code?.localName === 'pre') code.className = 'declaration';
    if (picture) blocks.splice(1, 0, make('p', {}, picture));
    about.replaceChildren(...blocks);
    about.scrollTo(0, 0);
    about.hidden = !blocks.length;
    if (blocks.length) about.hidden = !putBeside(about, this.#card, LEAST);
  }

  /** Icons are best shown as what they are, once those that can be seen don't change with every letter any more. */
  async #draw() {
    const entries = [...this.#all.children].map(option => this.#found[Number(option.id.split('-')[1])]?.entry).filter(entry => entry?.item.kind === 21 && (entry.name.startsWith('.') || entry.details === 'IconData') && !pictures.has(entry));
    if (!entries.length) return;
    await Promise.all(entries.map(async entry => {
      const drawn = await drawing(entry.name.replace(/^\./, ''));
      if (drawn) pictures.set(entry, drawn);
    }));
    if (!this.#card.hidden) this.#fill();
  }

  /** Whether a key was for the list. @param {KeyboardEvent} event */
  key({ key, code, ctrlKey, metaKey, altKey, shiftKey }) {
    if (ctrlKey && !metaKey && !altKey && !shiftKey && (key === ' ' || code === 'Space')) return this.open(), true;
    if (!this.isShown || ctrlKey || metaKey || altKey) return false;
    const last = (this.#row.hidden ? this.#found.length : this.#row.children.length) - 1, now = this.#isChosen ? this.#at : -1;
    if (key === 'Escape') {
      this.#unwanted = this.#offer?.from ?? -1;
      this.close();
    } else if (key === 'Tab' && !shiftKey) this.#take(this.#at);
    else if (key === 'Enter' && !shiftKey && this.#isChosen) this.#take(this.#at);
    else if (shiftKey) return false;
    else if (key === 'ArrowDown') this.#go(now < last ? now + 1 : 0);
    else if (key === 'ArrowUp') this.#go(now > 0 ? now - 1 : last);
    else if (key === 'PageDown' || key === 'PageUp') this.#go(Math.max(Math.min(now + (key === 'PageDown' ? 1 : -1) * 8, last), 0));
    else {
      if (key === 'Enter') this.close();
      return false;
    }
    return true;
  }
  /** Whether Tab would take something that somebody chose. */
  get isChosen() {
    return this.isShown && this.#isChosen;
  }

  /** The caret may be somewhere else without a letter. */
  follow() {
    const { start, end } = this.#editor.selection;
    if (start === this.#caret && start === end) return;
    const first = this.#offer?.from ?? this.#asked, { from, to } = wordAt(this.#editor.text, start);
    if (start !== end || first === undefined || !this.isShown || from !== first || start > to || start === first) return this.close();
    this.#caret = start;
    this.#update(start);
  }

  close() {
    this.#turn++;
    this.#asked = this.#offer = undefined;
    this.#hide();
  }
  #hide() {
    clearTimeout(this.#resting);
    clearTimeout(this.#soon);
    this.#isChosen = false;
    if (!this.isShown) return;
    this.#card.hidden = this.#about.hidden = this.#row.hidden = true;
    this.#editor.area.removeAttribute('aria-activedescendant');
    this.#editor.area.removeAttribute('aria-controls');
  }

  /** Inserts an entry. @param {number} i */
  #take(i) {
    const { entry } = this.#found[i] ?? {}, editor = this.#editor, { start } = editor.selection;
    if (!entry) return;
    const { item, from, after } = entry, { text } = editor, snippet = item.textEdit?.newText ?? item.insertText ?? item.label, [margin] = /^[ \t]*/.exec(text.slice(text.lastIndexOf('\n', from - 1) + 1, from)) ?? [''];
    const read = item.insertTextFormat === 2 ? readSnippet(snippet, margin) : { text: snippet, places: [{ from: snippet.length, to: snippet.length }] };
    /** @type {Piece[]} */
    const others = (item.additionalTextEdits ?? []).map((/** @type {any} */ { range, newText }) => ({ from: editor.placeOf(range.start), to: editor.placeOf(range.end), text: newText }));
    const changes = [...others, { from, to: start + after, text: read.text }].sort((a, b) => a.from - b.from);
    // An import further up moves everything.
    const by = from + others.reduce((sum, other) => sum + (other.from <= from ? other.text.length - (other.to - other.from) : 0), 0);
    const places = read.places.map(place => ({ from: place.from + by, to: place.to + by }));
    this.close();
    editor.area.focus({ preventScroll: true });
    editor.change(changes, { start: places[0].from, end: places[0].to });
    this.#caret = places[0].from;
    this.#heard.done(places);
    say(`${entry.name} inserted${others.length ? ` with an ${entry.details}` : ''}`);
    // A name of an argument is followed by its value, and a call by its arguments. The server says whether there is something to offer.
    const sign = editor.text[this.#caret - 1];
    if (places[0].from === places[0].to && sign !== '\n' && SIGNS.includes(sign)) this.#ask(this.#caret, sign);
  }
}

/** Pictures of icons, once they are known. @type {WeakMap<Entry, Element | undefined>} */
const pictures = new WeakMap;

/** @param {Editor} editor @param {any} item @param {number} at Where the caret was. @returns {Entry} */
const entryOf = (editor, item, at) => {
  const { label, filterText, labelDetails, detail, textEdit } = item, insert = textEdit?.insert ?? textEdit?.range, from = insert ? editor.placeOf(insert.start) : wordAt(editor.text, at).from;
  // With the caret in the middle of a word, the whole word becomes another one. In front of one, it stays.
  const after = textEdit?.replace && from < at ? textEdit.replace.end.character - textEdit.insert.end.character : 0;
  return { item, name: label, searched: filterText ?? label, from, after, details: detail ?? labelDetails?.description ?? '' };
};

/** @param {string} text */
const colorIn = text => /^#[\da-f]{6}([\da-f]{2})?$/i.test(text) ? text : undefined;
/** @param {string} color */
const swatch = color => {
  const element = make('span.swatch');
  element.style.setProperty('--is', color);
  return element;
};
/** @param {Entry} entry @returns {Element} */
const markOf = entry => {
  const color = colorIn(textIn(entry.item.documentation)), drawn = pictures.get(entry);
  if (color) return swatch(color);
  return /** @type {Element | undefined} */ (drawn?.cloneNode(true)) ?? icon(kinds[entry.item.kind] ?? 'diamond');
};
