// The program while it runs. The engine paints it into a canvas, and it is data for an interpreter on a thread of its own: `compiler/stage.js`. So it can
// reach nothing of the page, and a loop that never ends stops nobody.
import { Stage } from '../compiler/stage.js';
import { show as allBytes, showPacked } from '../made/about.js';
import { get, icon, make, say, segments, size, withCode } from './dom.js';
import { getItem, setItem } from './keep.js';

/** @typedef {import('../compiler/index.js').Files} Files */
/** @typedef {import('../compiler/index.js').Shown} Shown */

/** Lines that the console keeps. */
const MOST_LINES = 200;
/** Milliseconds after which a stop in the loading is worth a word. */
const PATIENCE = 15_000;
const BEHIND = 'As it was before the errors';

/** Where a program wants to go. Without the name before an `@`, which can look like another site. @param {string} text */
const addressOf = text => {
  try {
    const address = new URL(text);
    address.username = address.password = '';
    if (/^https?:$/.test(address.protocol)) return address;
  } catch {} // It leads nowhere.
};

const widths = [{ name: 'Full', value: '' }, { name: '768', value: '768', label: '768 pixels' }, { name: '390', value: '390', label: '390 pixels' }];

export class Preview {
  #pane = get('preview');
  /** There once somebody wants to see a program, because what it needs is large. @type {Stage | undefined} */ #stage;
  /** What was asked for last. @type {{ files: Files, isDark: boolean } | undefined} */ #wanted;
  /** What is shown, which is older while there are errors. @type {Files | undefined} */ #shown;
  /** This browser can't show anything. */ #isTooOld = false;
  /** How much of what programs need is there, in percent. */ #loaded = 0;
  /** Nothing of it has come for a while. */ #isSlow = false;
  /** @type {ReturnType<typeof setTimeout> | undefined} */ #patience;
  #isRunning = false;
  /** The component that somebody chose in place of the app. @type {string | undefined} */ #part;
  #hasApp = false;
  /** Only the answer to the last question counts. */ #asked = 0;
  #lines = 0;
  #errors = 0;

  /**
   * @param {object} asks
   * @param {(line: number, column: number) => void} asks.go
   * @param {() => void} asks.again Somebody wants the program to run, whatever was in the way.
   * @param {(words: string, again?: () => void) => void} asks.loading Says how it goes with the part that is loaded for all this. `again` begins anew.
   */
  constructor(asks) {
    this.asks = asks;
    const width = getItem('width') ?? '';
    this.size = make('span.size');
    this.words = make('span.state');
    this.parts = make('select.small', { hidden: true, 'aria-label': 'What to show', onchange: () => this.#choose(this.parts.value) });
    this.end = make('button.quiet.square.small', { hidden: true, title: 'Stop', 'aria-label': 'Stop', onclick: () => {
      this.explain('The program was stopped.', { name: 'Run', do: () => this.asks.again() }, true);
      this.over.querySelector('button').focus();
    } }, icon('square'));
    // The canvas fills it, so it is as large as the window of the program.
    this.window = make('div.window');
    this.stage = make('div.stage', {}, this.window);
    this.over = make('div.over');
    this.log = make('ol', { hidden: true, tabIndex: 0, id: 'console', 'aria-label': 'Console' });
    this.toggle = make('button.quiet.small', { 'aria-expanded': 'false', 'aria-controls': 'console', onclick: () => this.openConsole(this.log.hidden) }, icon('chevron_down'), make('span', {}, 'Console'));
    this.#pane.classList.add('framed');
    this.#pane.replaceChildren(
      make('div.head', {},
        make('button.small', { id: 'run', title: 'Ctrl Enter', onclick: () => this.asks.again() }, icon('rotate_cw'), 'Run again'),
        this.end,
        this.parts, this.words,
        make('div.tools', {}, this.size,
          segments('Width', widths, width, value => this.#setWidth(value)))),
      this.stage,
      make('div.console', {}, make('div.head', {}, this.toggle, make('div.tools', {}, make('button.quiet.small', { onclick: () => this.#clear() }, 'Clear'))), this.log));
    this.#setWidth(width);
    new ResizeObserver(() => {
      const { clientWidth: width, clientHeight: height } = this.window;
      if (width) this.size.textContent = `${width} × ${height}`;
    }).observe(this.window);
  }

  /** Says why nothing runs, instead of the program. @param {string} text @param {{ name: string, do: () => void }} [action] @param {boolean} [isAlone] Without all that is around a program. */
  explain(text, action, isAlone = false) {
    this.stop();
    this.#cover(text, action, isAlone);
  }

  /** @param {string} text @param {{ name: string, do: () => void }} [action] @param {boolean} [isAlone] */
  #cover(text, action, isAlone = false) {
    this.#pane.classList.toggle('alone', isAlone);
    this.over.replaceChildren(make('p', {}, withCode(text)), action ? make('button.primary', { onclick: action.do }, icon('play'), action.name) : '');
    if (!this.over.parentNode) this.stage.append(this.over);
  }

  /** The text has errors, and the program from before them goes on. */
  fallBehind() {
    this.state(BEHIND);
  }

  /** Whether a program is there. */
  get isRunning() {
    return this.#isRunning;
  }

  /**
   * Runs a program, or goes on with its changed text: what it remembers stays. Gives what is wrong with it if it can't run, and what was there goes on
   * then. `null` if it can't be shown for another reason, which is said in its place, and `undefined` if there is a newer one.
   * @param {Files} files @param {boolean} isDark
   */
  run(files, isDark) {
    this.#wanted = { files, isDark };
    return this.#show(files, isDark);
  }

  /** Shows what is there in another way: another component, or other colors. */
  async #change() {
    if (!this.#wanted) return;
    const { files, isDark } = this.#wanted;
    const answer = await this.#show(files, isDark);
    if (!answer || answer.ok || !this.#shown) return;
    await this.#show(this.#shown, isDark);
    if (this.#isRunning) this.fallBehind();
  }

  /** @param {Files} files @param {boolean} isDark */
  async #show(files, isDark) {
    const stage = this.#open(), asked = ++this.#asked;
    if (!stage) {
      this.#cover("This browser can't show programs. It is too old to paint on a thread of its own.", undefined, true);
      return null;
    }
    if (!stage.isLoaded) this.#sayLoading();
    const show = () => stage.show(files, { component: this.#part, dark: isDark });
    try {
      let answer = await show();
      if (answer && 'reason' in answer && this.#part && asked === this.#asked) {
        // The one that was chosen is gone.
        this.#part = undefined;
        answer = await show();
      }
      if (!answer || asked !== this.#asked) return;
      if (!answer.ok) return answer;
      this.#isRunning = true;
      this.end.hidden = false;
      this.#shown = files;
      this.#pane.classList.remove('alone');
      this.over.remove();
      // What it says from now on is new.
      this.#clear();
      const { lost } = /** @type {Shown} */ (answer);
      this.state(lost.length ? `Began again: ${lost.map(({ name }) => name).join(', ')}` : '', lost.map(({ name, why }) => `${name}: ${why}`).join('\n'));
      this.#showParts(/** @type {Shown} */ (answer));
      return answer;
    } catch (/** @type {any} */ error) {
      if (asked !== this.#asked || error.kind === 'closed') return;
      const again = { name: 'Try again', do: () => this.asks.again() };
      if (error.kind === 'start') {
        this.#close();
        this.explain(`What runs programs can't be loaded: ${error.message}.`, again, true);
      } else if (error.kind === 'time') this.#isStuck();
      else this.explain(`The program can't be shown, because of a mistake in Mosaic: ${error.message}`, again, true);
      return null;
    }
  }

  /** Ends the program, and the next one is another. */
  leave() {
    this.stop();
    this.#part = undefined;
  }

  /** Ends the program. The next one begins anew. */
  stop() {
    this.#asked++;
    this.#wanted = this.#shown = undefined;
    this.#isRunning = false;
    this.#stage?.stop();
    this.parts.hidden = this.end.hidden = true;
  }

  /**
   * What a browser would get of the program. The same module makes it, on another thread. Gives nothing if it can't be loaded, which `loading` hears.
   * @param {Files} files @param {{ dev?: boolean }} options
   * @returns {ReturnType<Stage['compile']>}
   */
  async compile(files, options) {
    const not = (/** @type {string} */ reason) => ({ ok: /** @type {const} */ (false), reason, missing: [] });
    const stage = this.#open();
    if (!stage) return not("this browser can't load the part of the compiler that makes web pages");
    if (!stage.isLoaded) this.#sayLoading();
    try {
      return await stage.compile(files, options);
    } catch (/** @type {any} */ error) {
      if (error.kind === 'closed') return;
      if (error.kind !== 'start') return not(`the part of the compiler that makes web pages has a mistake: ${error.message}`);
      this.#close();
      this.asks.loading(`What makes web pages can't be loaded: ${error.message}.`, () => {});
    }
  }

  /** A few words next to the button, such as that the program shown is an older one. @param {string} text @param {string} [more] */
  state(text, more = '') {
    if (this.words.textContent !== text) this.words.textContent = text;
    this.words.title = more;
  }

  /** @param {boolean} isDark */
  setDark(isDark) {
    if (!this.#wanted || this.#wanted.isDark === isDark) return;
    this.#wanted.isDark = isDark;
    this.#change();
  }

  #open() {
    if (this.#stage || this.#isTooOld) return this.#stage;
    try {
      this.#stage = new Stage(this.window, { heard: said => this.#hear(said), progress: bytes => this.#load(bytes) });
      this.#load(0);
    } catch {
      this.#isTooOld = true;
    }
    return this.#stage;
  }

  /** Nothing comes from this one any more, and the next one is loaded again. */
  #close() {
    clearTimeout(this.#patience);
    this.#stage?.close();
    this.#stage = undefined;
  }

  /** @param {number} bytes */
  #load(bytes) {
    this.#loaded = Math.min(Math.floor(bytes / allBytes * 100), 100);
    this.#isSlow = false;
    this.#sayLoading();
    clearTimeout(this.#patience);
    this.#patience = setTimeout(() => {
      if (this.#stage?.isLoaded) return;
      this.#isSlow = true;
      this.#sayLoading();
    }, PATIENCE);
  }
  #sayLoading() {
    const words = (/** @type {string} */ what) => this.#isSlow ? `${what} is still loading.` : `Loading ${what[0].toLowerCase()}${what.slice(1)}, ${this.#loaded} % of about ${size(showPacked)}`;
    const again = this.#isSlow ? () => this.#close() : undefined;
    // Without a program that waits for it, something else is there, such as the question whether it should run.
    if (this.#wanted && !this.#isRunning) this.#cover(words('What runs programs'), again && { name: 'Try again', do: () => {
      again();
      this.asks.again();
    } }, true);
    this.asks.loading(words('What makes web pages'), again);
  }

  /** @param {Shown} shown */
  #showParts({ component, components }) {
    if (!component) this.#hasApp = true;
    else if (component !== this.#part) this.#hasApp = false;
    const all = [...this.#hasApp ? [{ value: '', name: 'App' }] : [], ...components.map(value => ({ value, name: value.replace(/^main\./, '') }))];
    this.parts.replaceChildren(...all.map(({ value, name }) => make('option', { value }, name)));
    this.parts.value = component ?? '';
    this.parts.hidden = all.length < 2;
  }

  /** @param {string} part */
  #choose(part) {
    this.#part = part || undefined;
    this.#change();
  }

  #isStuck() {
    // If it was a component that somebody chose, the app is the way out.
    this.#part = undefined;
    this.explain("The program doesn't answer. It may be in a loop that never ends.", { name: 'Run again', do: () => this.asks.again() });
    say("The program was stopped, because it didn't answer");
  }

  /** @param {import('../compiler/stage.js').Said} said */
  #hear({ printed = [], stopped, stuck, open }) {
    if (stuck) return this.#isStuck();
    const lines = printed.map(text => this.#line('info', text)), address = addressOf(open ?? '');
    // It decides nothing: where a program leads is only a button, with the whole address on it.
    if (address) lines.push(this.#line('info', `It wants to go to ${address.host}:`, { name: address.href, do: () => window.open(address, '_blank', 'noopener,noreferrer') }));
    if (stopped) {
      const { message, file, line, column } = stopped;
      lines.push(this.#line('error', message, line && file === 'main.mos' ? { name: `line ${line}`, do: () => this.asks.go(line, column ?? 1) } : undefined));
      this.state('Stopped by a mistake');
      say(`The program stopped: ${message}`);
    }
    if (!lines.length) return;
    const { log } = this, isAtEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
    log.append(...lines);
    while (log.childElementCount > MOST_LINES) log.firstChild?.remove();
    this.#count();
    // What somebody has to see, or to decide.
    if (stopped || address) this.openConsole(true);
    else if (isAtEnd) log.scrollTop = log.scrollHeight;
  }

  /** @param {'info' | 'error'} level @param {string} text @param {{ name: string, do: () => void }} [action] */
  #line(level, text, action) {
    this.#lines++;
    if (level === 'error') this.#errors++;
    return make(`li.${level}`, {}, make(`span.severity.${level}`), make('span', {}, text, action ? [' ', make('button', { onclick: action.do }, action.name)] : undefined));
  }

  #count() {
    const { lastChild } = this.toggle;
    lastChild.textContent = this.#errors ? `Console, ${this.#errors === 1 ? 'an error' : `${this.#errors} errors`}` : this.#lines ? `Console, ${this.#lines}` : 'Console';
  }
  #clear() {
    this.log.replaceChildren();
    this.#lines = this.#errors = 0;
    this.#count();
  }
  /** @param {boolean} isOpen */
  openConsole(isOpen) {
    this.log.hidden = !isOpen;
    this.toggle.ariaExpanded = String(isOpen);
    this.log.scrollTop = this.log.scrollHeight;
  }

  /** @param {string} value */
  #setWidth(value) {
    setItem('width', value || undefined);
    this.stage.classList.toggle('narrowed', !!value);
    this.stage.style.setProperty('--wide', value ? `${Number(value) + 2}px` : '100%');
  }
}
