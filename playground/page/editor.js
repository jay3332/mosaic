// The editor: a text field with a colored copy of its text beneath it. The text field has the caret, the selection and the letters that are being composed,
// so keyboards of phones, input methods and screen readers work as they do everywhere. Its text is transparent, and the copy shows it.
//
// The text field is as large as the text and scrolls together with the copy, so one can't lag behind the other. The copy only has the lines that can be seen and
// some around them: with all of 2000 lines a key takes four times as long.
import { colorAgain, colorLines } from './colors.js';
import { keyOf } from './dom.js';
import { History } from './history.js';
import * as edits from './text.js';

/** @typedef {import('./colors.js').Line} Line */
/** @typedef {{ from: number, to: number, kind: string }} Mark */
/** @typedef {{ from: number, to: number, text: string }} Piece */
/** How the text was changed: by typing, with an input method, by a key that does more, by the page, or because something was undone. @typedef {'type' | 'compose' | 'keys' | 'change' | 'undo'} How */

/** Lines above and below those that can be seen. */
const AROUND = 40;

/** @param {string} name */
const box = name => {
  const element = document.createElement('div');
  element.className = name;
  return element;
};

export class Editor {
  /** @type {HTMLTextAreaElement} */ area;
  /** Scrolls. @type {HTMLElement} */ #frame;
  /** @type {HTMLElement} */ #sheet = box('sheet');
  /** @type {HTMLElement} */ #copy = box('copy');
  /** @type {HTMLElement} */ #numbers = box('numbers');
  #heard;
  #text = '';
  #lines = [''];
  /** Where each line begins. */ #starts = [0];
  /** How wide each line is. */ #columns = [0];
  /** @type {Line[]} */ #colors = [[]];
  /** The lines in the copy, the first of which is `#top`. @type {HTMLElement[]} */ #rows = [];
  #top = 0;
  /** @type {Mark[]} */ #marks = [];
  /** The two brackets that belong together. @type {Mark[]} */ #brackets = [];
  /** What is shown for a while, such as a name that is a link now. @type {Mark[]} */ #hints = [];
  /** The line with the caret. */ #line = -1;
  /** Where the selection was before the text changed. */ #before = { start: 0, end: 0 };
  #history = new History;
  /** Escape was pressed, so the next Tab leaves. */ #isLeaving = false;
  /** The page changes the text itself. */ #isEditing = false;
  #isLooking = false;
  #isOnlyRead;

  /**
   * @param {HTMLElement} frame With the text field in it.
   * @param {object} heard
   * @param {(change: Piece, how: How) => void} [heard.change] After each change, with its place in the old text.
   * @param {() => void} [heard.select] The caret or the selection is somewhere else.
   * @param {(event: KeyboardEvent) => boolean} [heard.key] Hears of keys first, and says whether that was all.
   * @param {boolean} [isOnlyRead] The caret and the selection are there, and nothing changes the text.
   */
  constructor(frame, heard, isOnlyRead = false) {
    this.#frame = frame;
    this.#heard = heard;
    this.#isOnlyRead = isOnlyRead;
    this.area = /** @type {HTMLTextAreaElement} */ (frame.querySelector('textarea'));
    const paper = box('paper');
    for (const element of [this.#numbers, this.#copy]) element.ariaHidden = 'true';
    this.area.replaceWith(this.#sheet);
    paper.append(this.#copy, this.area);
    this.#sheet.append(this.#numbers, paper);

    const { area } = this;
    area.addEventListener('beforeinput', event => this.#beforeInput(event));
    area.addEventListener('input', event => {
      const { isComposing, inputType } = /** @type {InputEvent} */ (event);
      if (this.#isOnlyRead) area.value = this.#text;
      else if (!this.#isEditing) this.#sync(isComposing || inputType === 'insertCompositionText' ? 'compose' : 'type');
    });
    area.addEventListener('keydown', event => this.#key(event));
    area.addEventListener('focus', () => this.#look());
    area.addEventListener('blur', () => this.#leave());
    area.addEventListener('pointerdown', () => this.#isLeaving = false);
    // The caret can be further out than the text for a moment. The browser scrolls the text field then, although there is nothing to scroll.
    area.addEventListener('scroll', () => area.scrollTo(0, 0));
    // Some browsers say this to the text field, and others to the document.
    document.addEventListener('selectionchange', () => this.#look());
    area.addEventListener('selectionchange', () => this.#look());
    frame.addEventListener('scroll', () => this.#fit(), { passive: true });
    new ResizeObserver(() => {
      this.#fit();
      // When the keyboard of a phone comes up, it doesn't hide the caret.
      if (this.isFocused) this.reveal(this.area.selectionEnd);
    }).observe(frame);
    this.#size();
    this.#fit();
  }

  get text() {
    return this.#text;
  }
  get selection() {
    return { start: this.area.selectionStart, end: this.area.selectionEnd };
  }
  get isFocused() {
    return document.activeElement === this.area;
  }

  /** Another text. What was done to the old one can't be undone any more. @param {string} text */
  open(text) {
    this.area.value = text;
    this.area.setSelectionRange(0, 0);
    this.#sync('change');
    this.#history = new History;
    this.#frame.scrollTo(0, 0);
    this.#look();
  }

  /**
   * Makes changes that one undo takes back. The caret stays where it is in the text, if nothing else is said.
   * @param {Piece[]} changes In order, with places in the text as it is.
   * @param {{ start: number, end: number }} [selection] In the new text.
   */
  change(changes, selection) {
    if (!changes.length) return;
    const { from } = changes[0], { to } = changes[changes.length - 1], { start, end } = this.selection, line = this.lineAt(start), { scrollTop } = this.#frame;
    let text = '', at = from, more = 0;
    for (const change of changes) {
      text += this.#text.slice(at, change.from) + change.text;
      at = change.to;
      if (this.lineAt(at) < line || at === this.#starts[line]) more += change.text.split('\n').length - 1 - this.lineAt(at) + this.lineAt(change.from);
    }
    this.#edit({ from, to, text, ...selection ?? { start: movePlace(start, changes), end: movePlace(end, changes) } }, 'change');
    // Lines that come above, such as an import, don't push away what somebody is looking at.
    if (more) this.#frame.scrollTop = scrollTop + more * this.#room;
  }

  /** Shows these for a while, in place of those before. They move with the text too. @param {Mark[]} hints */
  hint(hints) {
    if (!hints.length && !this.#hints.length) return;
    this.#hints = hints;
    this.#decorate();
  }

  /** A place as the protocol of language servers has it: line and letter, both from 0. @param {number} at */
  positionOf(at) {
    const line = this.lineAt(at);
    return { line, character: at - this.#starts[line] };
  }
  /** @param {{ line: number, character: number }} position */
  placeOf({ line, character }) {
    if (line >= this.#starts.length) return this.#text.length;
    return this.#starts[line] + Math.min(character, this.#lines[line].length);
  }

  /** Shows these places. @param {Mark[]} marks */
  mark(marks) {
    this.#marks = marks;
    this.#decorate();
  }

  /** Puts the selection there and shows it. @param {number} from @param {number} [to] */
  go(from, to = from) {
    this.area.focus({ preventScroll: true });
    this.area.setSelectionRange(from, to);
    this.reveal(from, true);
    this.#look();
  }

  /** Shows a line as the one that is meant, without the focus. @param {number} at */
  point(at) {
    this.reveal(at, true);
    this.#line = this.lineAt(at);
    this.#decorate();
  }

  /** Scrolls so that a place can be seen: as little as possible, or to the middle with `far` if it can't be seen yet. @param {number} at @param {boolean} [far] */
  reveal(at, far) {
    const frame = this.#frame, line = this.lineAt(at), room = this.#room, height = frame.clientHeight, y = line * room - frame.scrollTop;
    if (y < 0 || y + room > height) frame.scrollTop += far ? y - (height - room) / 2 : y < 0 ? y - room / 2 : y + room * 1.5 - height;
    this.#fit();
    const { left } = this.rectOf(at), x = left - frame.getBoundingClientRect().left, margin = this.#numbers.offsetWidth;
    if (x < margin || x > frame.clientWidth - room) frame.scrollLeft += x < margin ? x - margin - 2 * room : x - frame.clientWidth + 2 * room;
  }

  /** Whether the line of a place is where somebody can see it. @param {number} at */
  isInSight(at) {
    const { scrollTop, clientHeight } = this.#frame, room = this.#room, y = this.lineAt(at) * room - scrollTop;
    return y > -room && y < clientHeight - room / 2;
  }

  /** Where a place is on the screen. It is one of those that can be seen. @param {number} at */
  rectOf(at) {
    const line = this.lineAt(at), row = this.#rows[line - this.#top] ?? this.#copy, { top, bottom, left } = row.getBoundingClientRect();
    let column = at - this.#starts[line];
    for (const node of row.childNodes) {
      const length = node.textContent?.length ?? 0, inner = node instanceof Text ? node : node.firstChild;
      if (column <= length && inner) {
        const range = document.createRange();
        range.setStart(inner, column);
        range.collapse(true);
        return { left: range.getBoundingClientRect().left, top, bottom };
      }
      column -= length;
    }
    return { left, top, bottom };
  }

  /** The place in the text at a point of the screen, if there is a letter. @param {number} x @param {number} y */
  placeAt(x, y) {
    // The first line isn't at the edge of the sheet.
    const line = this.#top + Math.floor((y - (this.#rows[0]?.getBoundingClientRect().top ?? y)) / this.#room), row = this.#rows[line - this.#top];
    if (!row) return;
    const start = this.#starts[line], letters = this.#lines[line].length;
    if (x < row.getBoundingClientRect().left) return;
    let low = 0, high = letters;
    while (low < high) {
      const middle = low + high + 1 >> 1;
      if (this.rectOf(start + middle).left <= x) low = middle;
      else high = middle - 1;
    }
    // Something can be missing right after the last letter.
    return low < letters || x < this.rectOf(start + letters).left + this.#room ? start + low : undefined;
  }

  /** @param {number} at */
  lineAt(at) {
    let low = 0, high = this.#starts.length - 1;
    while (low < high) {
      const middle = low + high + 1 >> 1;
      if (this.#starts[middle] <= at) low = middle;
      else high = middle - 1;
    }
    return low;
  }

  /** The height of a line. */
  get #room() {
    return parseFloat(getComputedStyle(this.#frame).lineHeight);
  }

  /** Makes a change. @param {edits.Change | undefined} change @param {'keys' | 'undo' | 'change'} [how] `change` if it doesn't come from the keyboard. */
  #edit(change, how = 'keys') {
    if (!change) return false;
    const { from, to, text, start, end } = change, { area } = this;
    this.#before = this.selection;
    this.#isEditing = true;
    if (from !== to || text) {
      // Small changes are much faster as if they were typed, because the browser keeps the other lines. Large ones are much faster all at once.
      const isSmall = this.isFocused && text.length < 200 && to - from < 200;
      if (isSmall) area.setSelectionRange(from, to);
      if (!isSmall || !document.execCommand(text ? 'insertText' : 'delete', false, text)) area.setRangeText(text, from, to);
    }
    area.setSelectionRange(start, end);
    this.#isEditing = false;
    this.#sync(how);
    if (this.isFocused) this.reveal(end);
    this.#look();
    return true;
  }

  /** @param {InputEvent} event */
  #beforeInput(event) {
    if (this.#isEditing) return;
    if (this.#isOnlyRead) return event.preventDefault();
    const { data, inputType, isComposing, cancelable } = event, { start, end } = this.#before = this.selection, text = this.#text;
    if (isComposing || !cancelable) return;
    if (inputType === 'historyUndo' || inputType === 'historyRedo') {
      event.preventDefault();
      this.#edit(inputType === 'historyUndo' ? this.#history.undo() : this.#history.redo(), 'undo');
      return;
    }
    const change = inputType === 'insertLineBreak' || inputType === 'insertParagraph' ? edits.newLine(text, start, end)
      : inputType === 'insertText' && data?.length === 1 ? edits.typeBracket(text, start, end, data, this.#isText(start))
      : inputType === 'deleteContentBackward' && start === end ? edits.deleteBack(text, start) : undefined;
    if (this.#edit(change)) event.preventDefault();
  }

  /** @param {KeyboardEvent} event */
  #key(event) {
    const { shiftKey, altKey, isComposing } = event, key = keyOf(event), command = (event.ctrlKey || event.metaKey) && !altKey;
    // Safari says so of the key that ends it, when it has ended already.
    if (isComposing || event.keyCode === 229) return;
    if (this.#heard.key?.(event)) {
      event.preventDefault();
      return;
    }
    if (this.#isOnlyRead) {
      // The browser would undo something in another text field of the page, which is the program.
      if (command && (key === 'z' || key === 'y')) event.preventDefault();
      return;
    }
    const isLeaving = this.#isLeaving;
    if (key !== 'Shift') this.#isLeaving = key === 'Escape';
    const { start, end } = this.selection, text = this.#text;
    if (command && (key === 'z' || key === 'y' && !event.metaKey)) this.#edit(key === 'y' || shiftKey ? this.#history.redo() : this.#history.undo(), 'undo');
    else if (key === 'Tab' && !command && !altKey && !isLeaving) this.#edit((shiftKey ? edits.outdent : edits.indent)(text, start, end));
    else if (command && key === '/') this.#edit(edits.comment(text, start, end));
    else if (altKey && !event.ctrlKey && !event.metaKey && !shiftKey && (key === 'ArrowUp' || key === 'ArrowDown')) this.#edit(edits.move(text, start, end, key === 'ArrowUp' ? -1 : 1));
    else return;
    event.preventDefault();
  }

  /** Takes over what is in the text field now. @param {How} how */
  #sync(how) {
    const old = this.#text, text = this.area.value;
    if (text === old) return;
    const { from, to, text: put } = edits.difference(old, text, this.area.selectionEnd), first = this.lineAt(from), last = this.lineAt(to), gone = last + 1 - first;
    if (how !== 'undo') this.#history.add({ from, old: old.slice(from, to), text: put, before: this.#before, after: this.selection }, how === 'keys' ? 'change' : how);

    const start = this.#starts[first], end = last + 1 < this.#starts.length ? this.#starts[last + 1] - 1 : old.length, by = text.length - old.length;
    const lines = text.slice(start, end + by).split('\n'), count = lines.length, starts = /** @type {number[]} */ ([]);
    for (let i = 0, at = start; i < count; at += lines[i++].length + 1) starts.push(at);
    // There can be more lines than a function takes arguments.
    this.#starts = [...this.#starts.slice(0, first), ...starts, ...this.#starts.slice(last + 1).map(at => at + by)];
    this.#lines = [...this.#lines.slice(0, first), ...lines, ...this.#lines.slice(last + 1)];
    this.#columns = [...this.#columns.slice(0, first), ...lines.map(columnsOf), ...this.#columns.slice(last + 1)];
    this.#text = text;
    // Until there is an answer about the new text, marks move with the text around them.
    this.#marks = moveMarks(this.#marks, { from, to, text: put });
    this.#hints = moveMarks(this.#hints, { from, to, text: put });
    this.#brackets = [];

    let changed = { from: 0, to: this.#lines.length };
    if (gone === this.#colors.length) this.#colors = colorLines(this.#lines);
    else changed = colorAgain(this.#lines, this.#colors, first, count, this.#colors.slice(first, last + 1), old.slice(start, end));

    // The lines after the change are the same ones as before, further up or down.
    const at = first - this.#top;
    if (last < this.#top) this.#top += count - gone;
    else if (at < 0 || count > AROUND) this.#drop(0, this.#rows.length);
    else if (at < this.#rows.length) {
      this.#drop(at, Math.min(gone, this.#rows.length - at));
      this.#insert(at, count);
    }
    this.#size();
    this.#fit(changed);
    this.#heard.change?.({ from, to, text: put }, how);
  }

  #size() {
    let most = 0;
    for (const columns of this.#columns) if (columns > most) most = columns;
    const { style } = this.#sheet, count = this.#lines.length;
    style.setProperty('--lines', String(count));
    style.setProperty('--columns', String(most));
    style.setProperty('--digits', String(Math.max(String(count).length, 2)));
  }

  /** Has the lines in the copy that can be seen. @param {{ from: number, to: number }} [changed] Lines that are made again. */
  #fit(changed) {
    const { scrollTop, clientHeight } = this.#frame, room = this.#room, count = this.#lines.length, rows = this.#rows;
    const first = Math.min(Math.floor(scrollTop / room), count - 1), last = Math.min(Math.ceil((scrollTop + clientHeight) / room), count);
    const bottom = this.#top + rows.length, isNear = this.#top <= Math.max(first - AROUND / 4, 0) && bottom >= Math.min(last + AROUND / 4, count) && bottom <= count;
    if (!isNear || !rows.length || rows.length > last - first + 4 * AROUND) {
      const from = Math.max(first - AROUND, 0), to = Math.min(last + AROUND, count);
      if (!rows.length || from >= bottom || to <= this.#top) {
        this.#drop(0, rows.length);
        this.#top = from;
        this.#insert(0, to - from);
      } else {
        if (bottom > to) this.#drop(to - this.#top, bottom - to);
        else this.#insert(rows.length, to - bottom);
        if (from > this.#top) this.#drop(0, from - this.#top), this.#top = from;
        else {
          const more = this.#top - from;
          this.#top = from;
          this.#insert(0, more);
        }
      }
    }
    if (changed) for (let i = Math.max(changed.from, this.#top); i < Math.min(changed.to, this.#top + this.#rows.length); i++) this.#fill(i);
    this.#decorate();
    const isMoved = this.#sheet.style.getPropertyValue('--top') !== String(this.#top);
    if (isMoved) this.#sheet.style.setProperty('--top', String(this.#top));
    let numbers = '';
    for (let i = 0; i < this.#rows.length; i++) numbers += `${this.#top + i + 1}\n`;
    if (this.#numbers.firstChild?.nodeValue !== numbers) this.#numbers.firstChild ? this.#numbers.firstChild.nodeValue = numbers : this.#numbers.prepend(numbers);
  }

  /** @param {number} at In `#rows`. @param {number} count */
  #drop(at, count) {
    for (const row of this.#rows.splice(at, count)) row.remove();
  }
  /** New lines, still without marks. @param {number} at In `#rows`. @param {number} count */
  #insert(at, count) {
    if (count <= 0) return;
    const rows = Array.from({ length: count }, () => box('row')), many = document.createDocumentFragment();
    many.append(...rows);
    this.#copy.insertBefore(many, this.#rows[at] ?? null);
    this.#rows.splice(at, 0, ...rows);
    rows.forEach((_, i) => this.#fill(this.#top + at + i));
  }

  /** Makes the content of a line. @param {number} i */
  #fill(i) {
    const row = this.#rows[i - this.#top], line = this.#lines[i], colors = this.#colors[i], start = this.#starts[i], end = start + line.length;
    // An empty mark is where something is missing.
    const marks = [...this.#marks, ...this.#hints, ...this.#brackets].filter(({ from, to }) => from === to ? from >= start && from <= end : from < end && to > start);
    /** @type {(string | Node)[]} */
    const nodes = [];
    let color = 0;
    /** @param {number} from @param {number} to */
    const add = (from, to) => {
      while (color < colors.length && colors[color].to <= from) color++;
      const kind = colors[color]?.from <= from ? colors[color].kind : '', over = marks.filter(mark => mark.from - start < to && mark.to - start > from).map(({ kind }) => kind);
      const text = line.slice(from, to), name = [kind, ...over].join(' ').trim();
      nodes.push(name ? span(text, name) : text);
    };
    const cuts = new Set([0, line.length]);
    for (const { from, to } of colors) cuts.add(from).add(to);
    for (const { from, to } of marks) cuts.add(Math.max(from - start, 0)).add(Math.min(to - start, line.length));
    let at = 0;
    for (const cut of [...cuts].sort((a, b) => a - b)) {
      if (cut > at) add(at, at = cut);
      for (const { from, to, kind } of marks) if (from === to && from - start === cut) nodes.push(span('', `empty ${kind}`));
    }
    // There can be more of them than a function takes arguments.
    const all = document.createDocumentFragment();
    for (const node of nodes) all.append(node);
    row.replaceChildren(all);
    row.classList.toggle('now', i === this.#line);
    row.dataset.marks = marks.length ? nameOf(marks, start) : '';
  }

  /** Makes the lines again whose marks are different now. */
  #decorate() {
    const marks = [...this.#marks, ...this.#hints, ...this.#brackets].sort((a, b) => a.from - b.from), signs = new Map;
    this.#rows.forEach((row, j) => {
      const i = this.#top + j, start = this.#starts[i], end = start + this.#lines[i].length;
      const here = marks.length ? marks.filter(({ from, to }) => from === to ? from >= start && from <= end : from < end && to > start) : [];
      if ((row.dataset.marks ?? '') !== nameOf(here, start)) this.#fill(i);
      if (row.classList.contains('now') !== (i === this.#line)) row.classList.toggle('now', i === this.#line);
    });
    for (const { from, kind } of this.#marks) {
      const line = this.lineAt(from);
      if (signs.get(line) !== 'error') signs.set(line, kind);
    }
    const name = JSON.stringify([...signs]);
    if (this.#numbers.dataset.signs === name) return;
    this.#numbers.dataset.signs = name;
    for (const old of this.#numbers.querySelectorAll('.sign')) old.remove();
    for (const [line, kind] of signs) {
      const sign = box(`sign ${kind}`);
      sign.style.setProperty('--at', String(line));
      this.#numbers.append(sign);
    }
  }

  /** Follows the caret, once for all that happens at the same time. */
  #look() {
    if (this.#isLooking) return;
    this.#isLooking = true;
    queueMicrotask(() => {
      this.#isLooking = false;
      if (!this.isFocused) return;
      const { start, end } = this.selection, line = start === end ? this.lineAt(start) : -1, brackets = start === end ? this.#pairAt(start) : [];
      if (line !== this.#line || brackets.length || this.#brackets.length) {
        this.#line = line;
        this.#brackets = brackets;
        this.#decorate();
      }
      this.#heard.select?.();
    });
  }

  #leave() {
    this.#isLeaving = false;
    this.#line = -1;
    this.#brackets = [];
    this.#decorate();
  }

  /** Whether a place is in a string or a comment. @param {number} at */
  #isText(at) {
    const line = this.lineAt(at), column = at - this.#starts[line], colors = this.#colors[line];
    const i = colors.findIndex(({ kind, from, to }) => /[cds]/.test(kind) && from < column && column <= to);
    if (i < 0) return false;
    const { kind, from, to } = colors[i];
    // At the end of a comment one is still in it, but after the last quote of a string one isn't.
    return column < to || kind !== 's' || to - from < 2 || !/["']$/.test(this.#lines[line].slice(from, to));
  }

  /** The bracket before or after the caret and the one that belongs to it. @param {number} at @returns {Mark[]} */
  #pairAt(at) {
    for (const place of [at - 1, at]) {
      const key = this.#text[place], way = '([{'.includes(key) ? 1 : ')]}'.includes(key) ? -1 : 0;
      if (!key || !way) continue;
      const line = this.lineAt(place), found = this.#isBracket(line, place - this.#starts[line]) ? this.#other(line, place - this.#starts[line], way) : undefined;
      if (found !== undefined) return [place, found].sort((a, b) => a - b).map(from => ({ from, to: from + 1, kind: 'pair' }));
    }
    return [];
  }
  /** @param {number} line @param {number} column */
  #isBracket(line, column) {
    return this.#colors[line].some(({ kind, from, to }) => kind === 'p' && from <= column && column < to);
  }
  /** @param {number} line @param {number} column @param {number} way */
  #other(line, column, way) {
    let depth = 0;
    // Further away nobody sees it, and it would take time.
    for (let i = line, left = 1000; i >= 0 && i < this.#lines.length && left; i += way, left--) {
      const text = this.#lines[i], pieces = this.#colors[i];
      for (let j = way > 0 ? 0 : pieces.length - 1; j >= 0 && j < pieces.length; j += way) {
        const { kind, from } = pieces[j];
        if (kind !== 'p' || i === line && (way > 0 ? from < column : from > column)) continue;
        const key = text[from];
        if ('([{'.includes(key)) depth += way;
        else if (')]}'.includes(key)) depth -= way;
        else continue;
        if (!depth) return this.#starts[i] + from;
      }
    }
  }
}

/** @param {string} text @param {string} name */
const span = (text, name) => {
  const element = document.createElement('span');
  element.className = name;
  element.append(text);
  return element;
};

/** @param {Mark[]} marks @param {number} start */
const nameOf = (marks, start) => marks.map(({ from, to, kind }) => `${from - start} ${to - start} ${kind}`).join();

/** At least how many columns a line needs: letters that are wider than others count twice. @param {string} line */
const columnsOf = line => /^[ -~]*$/.test(line) ? line.length : line.length + (line.match(/[^\0-\u1100]|\t/g)?.length ?? 0);

/** Where a place is after changes. @param {number} at @param {Piece[]} changes */
export const movePlace = (at, changes) => {
  let by = 0;
  for (const { from, to, text } of changes) {
    if (at < from || at === from && to > from) break;
    if (at < to) return from + by + Math.min(at - from, text.length);
    by += text.length - (to - from);
  }
  return at + by;
};

/**
 * Where marks are after a change. One grows and shrinks with what is typed in it, and goes with its text.
 * @template {{ from: number, to: number }} T
 * @param {T[]} marks @param {{ from: number, to: number, text: string }} change
 * @returns {T[]}
 */
export const moveMarks = (marks, { from, to, text }) => {
  const by = text.length - (to - from);
  return marks.flatMap(mark => {
    if (mark.to <= from) return mark;
    if (mark.from >= to) return { ...mark, from: mark.from + by, to: mark.to + by };
    return mark.from <= from && mark.to >= to && mark.to + by > mark.from ? { ...mark, to: mark.to + by } : [];
  });
};
