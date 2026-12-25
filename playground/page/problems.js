// The list of problems with their fixes.
import { count, get, icon, make, withCode } from './dom.js';
import { preview } from './fixes.js';

/** @typedef {import('../compiler/index.js').Problem} Problem */
/** @typedef {import('../compiler/index.js').Fix} Fix */
/** @typedef {import('../compiler/index.js').Problems} Found */

/** What it is called for those who can't see the sign. */
const severities = { error: 'Error', warning: 'Warning', info: 'Note' };

export class ProblemList {
  /** In the order of their places. @type {Problem[]} */ problems = [];
  #list = get('problems-list').firstElementChild;
  #more = get('problems-list').lastElementChild;
  /** @type {Map<string, { item: HTMLElement, problem: Problem, isOpen: boolean }>} */ #items = new Map;
  /** @type {Problem | undefined} */ #now;

  /**
   * @param {object} asks
   * @param {(place: { from: number, to: number }) => void} asks.go
   * @param {(problem: Problem, fix: Fix) => void} asks.fix
   * @param {(code: string) => Promise<import('../compiler/index.js').Explanation>} asks.explain
   */
  constructor(asks) {
    this.asks = asks;
  }

  /** @param {Found} found @param {string} text The text that it is about. */
  show({ diagnostics, omitted = 0 }, text) {
    this.problems = [...diagnostics].sort((a, b) => a.from - b.from || a.to - b.to);
    // Those that were there already keep their elements, so that nothing flickers and the focus stays.
    const items = new Map, seen = new Map;
    for (const problem of this.problems) {
      const name = `${problem.severity} ${problem.code} ${problem.message}`, n = seen.get(name) ?? 0, key = `${name} ${n}`;
      seen.set(name, n + 1);
      const old = this.#items.get(key), entry = old ?? { item: make('li.problem'), problem, isOpen: false };
      entry.problem = problem;
      items.set(key, entry);
      this.#fill(entry, text);
    }
    const focused = document.activeElement, at = [...this.#list.children].findIndex(item => item.contains(focused));
    for (const [key, { item }] of this.#items) if (!items.has(key)) item.remove();
    [...items.values()].forEach(({ item }, i) => {
      if (this.#list.children[i] !== item) this.#list.insertBefore(item, this.#list.children[i] ?? null);
    });
    this.#items = items;
    this.#more.hidden = !omitted;
    this.#more.textContent = `And ${count(omitted, 'more')}`.replace('mores', 'more');
    this.#now = undefined;
    if (at >= 0 && !this.#list.contains(document.activeElement)) this.#focus(Math.min(at, this.problems.length - 1));
  }

  /** Highlights the one that the caret is in. @param {Problem | undefined} problem */
  highlight(problem) {
    if (problem === this.#now) return;
    this.#now = problem;
    for (const { item, problem: its } of this.#items.values()) {
      const isNow = its === problem;
      item.classList.toggle('now', isNow);
      if (isNow) {
        // Only the list scrolls, never the page.
        const list = get('problems-list'), top = item.offsetTop - list.offsetTop;
        if (top < list.scrollTop) list.scrollTop = top;
        else if (top + item.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = Math.min(top, top + item.offsetHeight - list.clientHeight);
      }
    }
  }

  /** Puts the focus on the first thing that can be done about a problem. @param {Problem} problem */
  focusOn(problem) {
    this.#focus(this.problems.indexOf(problem));
  }
  /** @param {number} i */
  #focus(i) {
    const item = this.#list.children[i];
    (item?.querySelector('.fix button') ?? item?.querySelector('button') ?? get('problems-toggle')).focus();
  }

  /** @param {{ item: HTMLElement, problem: Problem, isOpen: boolean }} entry @param {string} text */
  #fill(entry, text) {
    const { item, problem } = entry, { severity, message, line, column, code, notes = [], related = [], fixes = [] } = problem;
    const content = JSON.stringify([message, code, notes, related, fixes.map(({ title, certain }) => [title, certain]), fixes.map(({ edits }) => preview(text, edits))]);
    const place = `${line}:${column}`;
    if (item.dataset.content === content) {
      // Only the place is different.
      const element = item.querySelector('.place');
      if (element) element.textContent = place;
      return;
    }
    item.dataset.content = content;
    const go = () => this.asks.go(entry.problem);
    const code_ = make('button', { 'aria-expanded': 'false', title: 'What does this mean?', onclick: () => this.#explain(entry, code_) }, code, icon('chevron_down'));
    item.replaceChildren(
      make('div.what', {},
        make(`span.severity.${severity}`, { role: 'img', 'aria-label': severities[severity] }),
        make('button.message', { onclick: go }, withCode(message)),
        make('span.place', { title: `Line ${line}, column ${column}` }, place)),
      make('div.more-about', {},
        notes.map(note => make('p', {}, withCode(note))),
        related.map(({ file, message, line, column, from, to }) => make('p', {}, withCode(message), ' ',
          file === 'main.mos' ? make('button.related', { onclick: () => this.asks.go({ from, to }) }, `line ${line}`) : `${file}:${line}:${column}`)),
        code_),
      ...fixes.map((fix, i) => {
        const id = `fix-${item.dataset.id ??= String(++made)}-${i}`, { lines, more } = preview(text, fix.edits);
        return make('div.fix', {},
          make('button.small', { 'aria-describedby': id, onclick: () => this.asks.fix(entry.problem, entry.problem.fixes?.[i] ?? fix) }, withCode(fix.title[0].toUpperCase() + fix.title.slice(1))),
          fix.certain ? undefined : make('span.guess', { title: "This may not be what you mean, so it isn't among those that are made all at once" }, 'a guess'),
          make('span.change', { id }, lines.map((parts, j) => [j ? '\n' : undefined, parts.map(({ kind, text }) => kind === 'same' ? text : make(kind === 'gone' ? 'del' : 'ins', {}, text))]),
            more ? `\nand ${count(more, 'more line')}` : undefined));
      }));
    entry.isOpen = false;
  }

  /** @param {{ item: HTMLElement, problem: Problem, isOpen: boolean }} entry @param {HTMLElement} button */
  async #explain(entry, button) {
    const { item, problem: { code } } = entry;
    entry.isOpen = !entry.isOpen;
    button.ariaExpanded = String(entry.isOpen);
    if (!entry.isOpen) return item.querySelector('.explained')?.remove();
    const { title, text, wrong, right } = await this.asks.explain(code);
    if (!entry.isOpen || item.querySelector('.explained')) return;
    /** @param {string} name @param {string} sample */
    const sample = (name, sample) => sample ? make('div.sample', {}, make('span.guess', {}, name), make('pre', { tabIndex: 0 }, sample.trimEnd())) : undefined;
    item.append(make('div.explained', {}, make('h3', {}, withCode(title)), make('p', {}, withCode(text)), sample('Wrong', wrong), sample('Right', right)));
  }
}
let made = 0;

/** @param {Pick<Found, 'errors' | 'warnings' | 'diagnostics'>} found */
export const summary = ({ errors, warnings, diagnostics }) => {
  const notes = diagnostics.filter(({ severity }) => severity === 'info').length;
  return [errors && count(errors, 'error'), warnings && count(warnings, 'warning'), notes && count(notes, 'note')].filter(Boolean).join(', ') || 'No problems';
};
