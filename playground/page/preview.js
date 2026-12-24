// The program while it runs. It is in a frame that can't reach the page: `stage.html` says how. All that comes from it is only words, and is looked at
// before it is used.
import { get, icon, make, say, withCode } from './dom.js';
import { getItem, names, newId, setItem } from './keep.js';

/** Without an answer for so long, a program that is asked every second is called stuck. */
const STUCK = 4000;
/** Lines that the console keeps. */
const MOST_LINES = 200;
/** Where the runtime says a place in the program. */
const PLACE = /\bmain\.mos:(\d+)(?::(\d+))?/;

const widths = [{ name: 'Full', value: '' }, { name: '768', value: '768' }, { name: '390', value: '390' }];

export class Preview {
  #pane = get('preview');
  /** @type {HTMLIFrameElement | undefined} */ #frame;
  /** The frame has said that it is there. */ #isReady = false;
  /** What runs, or will as soon as the frame is there. @type {string | undefined} */ #page;
  #isDark = false;
  /** When it has last answered. */ #heard = 0;
  /** @type {ReturnType<typeof setInterval> | undefined} */ #clock;
  #lines = 0;
  #errors = 0;

  /**
   * @param {object} asks
   * @param {(line: number, column: number) => void} asks.go
   * @param {() => void} asks.again Somebody wants the program to run, whatever was in the way.
   */
  constructor(asks) {
    this.asks = asks;
    const width = getItem('width') ?? '';
    this.size = make('span.size');
    this.words = make('span.state');
    this.stage = make('div.stage');
    this.over = make('div.over');
    this.log = make('ol', { hidden: true, tabIndex: 0, id: 'console', 'aria-label': 'Console' });
    this.toggle = make('button.quiet.small', { 'aria-expanded': 'false', 'aria-controls': 'console', onclick: () => this.#openConsole(this.log.hidden) }, icon('chevron_down'), make('span', {}, 'Console'));
    this.#pane.classList.add('framed');
    this.#pane.replaceChildren(
      make('div.head', {},
        make('button.small', { id: 'run', title: 'Ctrl Enter', onclick: () => this.asks.again() }, icon('rotate_cw'), 'Run again'),
        this.words,
        make('div.tools', {}, this.size,
          make('div.segments', { role: 'radiogroup', 'aria-label': 'Width' }, widths.map(({ name, value }) => make('label', {},
            make('input', { type: 'radio', name: 'width', value, checked: value === width, 'aria-label': value ? `${value} pixels` : 'Full', onchange: () => this.#setWidth(value) }), name))))),
      this.stage,
      make('div.console', {}, make('div.head', {}, this.toggle, make('div.tools', {}, make('button.quiet.small', { onclick: () => this.#clear() }, 'Clear'))), this.log));
    this.#setWidth(width);
    addEventListener('message', event => this.#hear(event));
    // In browsers that give the frame no process of its own, the page stops with the program. Then it goes away without a word, and what it has said last stays.
    addEventListener('pagehide', () => mark(false));
    document.addEventListener('visibilitychange', () => mark(!document.hidden && this.isRunning));
  }

  /** Says why nothing runs, instead of the program. @param {string} text @param {{ name: string, do: () => void }} [action] @param {boolean} [isAlone] Without all that is around a program. */
  explain(text, action, isAlone = false) {
    this.stop();
    this.#pane.classList.toggle('alone', isAlone);
    this.over.replaceChildren(make('p', {}, withCode(text)), action ? make('button.primary', { onclick: action.do }, icon('play'), action.name) : '');
    if (!this.over.parentNode) this.stage.append(this.over);
  }

  /** Whether a program is there. */
  get isRunning() {
    return !!this.#page;
  }

  /** What runs. */
  get page() {
    return this.#page;
  }

  /** @param {string} page @param {boolean} isDark */
  run(page, isDark) {
    this.#pane.classList.remove('alone');
    this.over.remove();
    this.state('');
    this.#clear();
    this.#page = page;
    this.#isDark = isDark;
    this.#heard = performance.now();
    if (this.#frame && this.#isReady) this.#start();
    else if (!this.#frame) this.#open();
    clearInterval(this.#clock);
    this.#clock = setInterval(() => this.#ask(), 1000);
    mark(true);
  }

  stop() {
    clearInterval(this.#clock);
    this.#page = undefined;
    this.#frame?.remove();
    this.#frame = undefined;
    this.#isReady = false;
    this.size.textContent = '';
    mark(false);
  }

  /** A few words next to the button, such as that the program shown is an older one. @param {string} text */
  state(text) {
    if (this.words.textContent !== text) this.words.textContent = text;
  }

  /** @param {boolean} isDark */
  setDark(isDark) {
    this.#isDark = isDark;
    this.#send({ isDark });
  }

  #open() {
    const frame = this.#frame = make('iframe', { title: 'The program' });
    // Scripts, and nothing else: no origin of ours, no forms, no windows, no dialogs, no way to put another page in the place of this one.
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.src = new URL('stage.html', import.meta.url).href;
    frame.addEventListener('load', () => {
      if (frame !== this.#frame) return;
      this.#isReady = true;
      this.#start();
    });
    this.stage.append(frame);
  }

  #start() {
    this.#send({ run: { page: this.#page, isDark: this.#isDark } });
  }

  /** @param {object} message */
  #send(message) {
    // Its origin is none, so there is no other name for it than `*`. Nobody else can be in this frame: the rules of the page allow it only what is in our folder.
    if (this.#isReady) this.#frame?.contentWindow?.postMessage(message, '*');
  }

  #ask() {
    const now = performance.now();
    if (!document.hidden) mark(true);
    // Browsers slow down a page that can't be seen.
    if (document.hidden || !this.#isReady) this.#heard = now;
    else if (now - this.#heard > STUCK) {
      this.explain("The program doesn't answer. It may be in a loop that never ends.", { name: 'Run again', do: () => this.asks.again() });
      say("The program was stopped, because it didn't answer");
      return;
    }
    this.#send({ ask: 1 });
  }

  /** @param {MessageEvent} event */
  #hear({ source, data }) {
    if (!this.#frame || source !== this.#frame.contentWindow || typeof data !== 'object' || !data) return;
    if (data.kind === 'here') this.#heard = performance.now();
    if (data.kind !== 'said' || !Array.isArray(data.messages)) return;
    const lines = [];
    for (const message of data.messages.slice(0, 101)) {
      if (typeof message !== 'object' || !message) continue;
      const { kind, level, text, line, column, width, height, count } = message;
      if (kind === 'size' && Number.isFinite(width) && Number.isFinite(height)) this.size.textContent = `${Math.round(width)} × ${Math.round(height)}`;
      else if (kind === 'more' && Number.isSafeInteger(count)) lines.push(this.#line('info', `… and ${count} more`));
      else if (typeof text !== 'string') continue;
      else if (kind === 'console') lines.push(this.#line(level === 'error' ? 'error' : level === 'warn' ? 'warning' : 'info', text));
      else if (kind === 'error') lines.push(this.#line('error', text, Number.isSafeInteger(line) && line > 0 ? `script, ${line}:${Number.isSafeInteger(column) ? column : 0}` : ''));
    }
    if (!lines.length) return;
    const { log } = this, isAtEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
    log.append(...lines);
    while (log.childElementCount > MOST_LINES) log.firstChild?.remove();
    if (isAtEnd) log.scrollTop = log.scrollHeight;
    this.#count();
  }

  /** @param {string} level @param {string} text @param {string} [where] In the script that was made, for those who look for a mistake in the generator. */
  #line(level, text, where) {
    this.#lines++;
    if (level === 'error') this.#errors++;
    text = text.slice(0, 2000);
    const [, line, column] = PLACE.exec(text) ?? [];
    return make(`li.${level}`, {}, make(`span.severity.${level}`), make('span', { title: where ?? '' }, text,
      line ? [' ', make('button', { onclick: () => this.asks.go(Number(line), Number(column ?? 1)) }, `line ${line}`)] : undefined));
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
  #openConsole(isOpen) {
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

const RUNNING = 'running:', tab = newId();
/** Says every second that a program runs in this tab, and that the page is alive. @param {boolean} isRunning */
const mark = isRunning => void setItem(RUNNING + tab, isRunning ? String(Date.now()) : undefined);
/** Whether a page stopped while a program was running: it said so, and then nothing more. */
export const wasStuck = (() => {
  const stuck = names().filter(name => name.startsWith(RUNNING) && Date.now() - Number(getItem(name)) > STUCK);
  for (const name of stuck) setItem(name, undefined);
  return stuck.length > 0;
})();
