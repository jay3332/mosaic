// Shows a program in the page: it is painted into a canvas by `player.js`, and hears what people do there.
//
//   import { Stage } from './compiler/stage.js';
//   const stage = new Stage(element, { heard: ({ printed, stopped }) => … });
//   const answer = await stage.show({ 'main.mos': '…' });
//
// The program is not code of the page, but data for the interpreter: it can't reach anything, not even the network. So it needs no frame.
import { Compiler } from './index.js';

/** @typedef {import('./index.js').Place} Place */
/**
 * What a program that is shown says.
 * @typedef {object} Said
 * @property {string[]} [printed] Lines from `print`.
 * @property {Partial<Place> & { message: string }} [stopped] Why it doesn't go on, and where that is in its text.
 * @property {boolean} [stuck] It didn't answer for some seconds, and was ended.
 * @property {string} [open] An address that it wants to open. The page decides.
 * @property {string} [title] What it calls its window.
 * @property {{ service: string, by: string | null }[]} [stand_ins] What is played now, for a program that is shown with `stage`.
 * @property {string[]} [unanswered] What nobody has answered: `GET https://example.com/people`.
 */

/** Every second a program is asked whether it is still there. After so many questions without an answer it is ended. */
const STUCK = 4;
const CURSORS = /** @type {Record<string, string>} */ ({ auto: 'default', arrow: 'default', resize_horizontal: 'ew-resize', resize_vertical: 'ns-resize', not_allowed: 'not-allowed', hidden: 'none' });
const MODES = /** @type {Record<string, string>} */ ({ email: 'email', url: 'url', phone: 'tel', number: 'numeric', decimal: 'decimal', search: 'search', one_time_code: 'numeric', card_number: 'numeric', card_code: 'numeric' });
/** Keys that only change others. */
const HELD = /^(Shift|Control|Alt|AltGraph|Meta|CapsLock|NumLock|ScrollLock|Dead|Process|Fn|Unidentified)$/;
const isApple = /Mac|iPhone|iPad/.test(navigator.platform);

export class Stage {
  #place;
  #heard;
  #options;
  /** @type {Compiler} */ #player;
  /** Makes pages. @type {Compiler | undefined} */ #maker;
  /** @type {Worker | undefined} */ #thread;
  /** @type {HTMLCanvasElement | undefined} */ #canvas;
  /** What the keyboard writes to. The program has the text; browsers and phones only need to see it. */
  #field = document.createElement('textarea');
  #isComposing = false;
  /** Escape was pressed, so the next Tab leaves. */ #isLeaving = false;
  #isShown = false;
  #see = () => this.#send({ event: 'shown', is: !document.hidden });
  #lastTouched = -Infinity;
  /** Questions since the last answer. The time says nothing: browsers stop the clocks of a page for minutes, and the thread of the page can be busy. */
  #unanswered = 0;
  #clock;
  #sizes;
  #zoom = 1;

  /**
   * @param {HTMLElement} place The canvas fills it. Its size is that of the program's window.
   * @param {object} [options]
   * @param {(said: Said) => void} [options.heard]
   * @param {string | URL} [options.address] Where the module is: `show.wasm` next to the page, if nothing is said.
   * @param {WebAssembly.Module} [options.module] The module itself, if the page has it already.
   * @param {() => Worker} [options.thread] Makes a thread out of `player.js`, for pages that can't load it as a file.
   * @param {(bytes: number) => void} [options.progress] As for `start`.
   * @throws {Error} if this browser can't paint on another thread, before anything is in the page.
   */
  constructor(place, { heard = () => {}, address = new URL('../show.wasm', import.meta.url), module, thread = () => new Worker(new URL('player.js', import.meta.url), { type: 'module', name: 'program' }), progress } = {}) {
    if (!HTMLCanvasElement.prototype.transferControlToOffscreen) throw Error("this browser can't paint on another thread");
    this.#place = place;
    this.#heard = heard;
    this.#options = { address, thread };
    const field = this.#field;
    Object.assign(field.style, { position: 'absolute', opacity: '0', border: '0', padding: '0', resize: 'none', pointerEvents: 'none', overflow: 'hidden', width: '1px', height: '1em' });
    field.ariaLabel = 'The program. Press Escape and then Tab to leave it';
    field.autocapitalize = field.autocomplete = 'off';
    field.spellcheck = false;
    if (getComputedStyle(place).position === 'static') place.style.position = 'relative';
    place.append(field);
    this.#listen();
    this.#player = new Compiler({ address, module, progress, worker: () => this.#open() });
    this.#sizes = new ResizeObserver(() => this.#resized());
    this.#sizes.observe(place);
    this.#clock = setInterval(() => this.#ask(), 1000);
  }

  /**
   * Shows a program, or goes on with its changed text: state stays where it still fits. `undefined` if there is a newer question.
   * @param {import('./index.js').Files} files
   * @param {import('./index.js').Showing} [options] What is said about the size and the person here takes the place of what the browser says.
   */
  async show(files, options = {}) {
    const answer = await this.#player.show(files, {
      ...this.#size(),
      reduced_motion: matchMedia('(prefers-reduced-motion: reduce)').matches,
      language: navigator.language,
      ...options,
    });
    if (answer?.ok) {
      this.#isShown = true;
      this.#unanswered = 0;
      // Meanwhile it can have changed.
      this.#resized();
    }
    return answer;
  }

  /**
   * The view at a place of the program, in px, or without one the view that has the focus. `undefined` if there is none, if nothing is shown, or if
   * there is a newer question.
   * @param {number} [x] @param {number} [y]
   * @returns {Promise<import('./index.js').View | undefined>}
   */
  async at(x, y) {
    if (!this.#isShown) return;
    try {
      const answer = await this.#player.at(x, y);
      if (answer?.file) return /** @type {import('./index.js').View} */ (answer);
    } catch {} // It has stopped meanwhile, which `heard` says.
  }

  /** How large the page shows the program: 0.5 for half as large. Whoever changes the size of the element with `transform` says it here, so that everything stays sharp and under the pointer. */
  get zoom() {
    return this.#zoom;
  }
  set zoom(zoom) {
    if (zoom === this.#zoom) return;
    this.#zoom = zoom;
    this.#resized();
  }

  /**
   * Makes a page of the program, as `compile` of a `Compiler` does. `show.wasm` has the generator, and `mosaic.wasm` doesn't.
   *
   * It has a thread of its own: it can take a second, and the generator can't do every program yet and sometimes stops. The program that runs notices neither.
   * @param {import('./index.js').Files} files
   * @param {Parameters<Compiler['compile']>[1]} [options]
   * @returns {ReturnType<Compiler['compile']>}
   */
  async compile(files, options) {
    await this.#player.ready;
    this.#maker ??= new Compiler({ address: this.#options.address, module: this.#player.module });
    try {
      return await this.#maker.compile(files, options);
    } catch (/** @type {any} */ error) {
      if (error.kind !== 'stopped' && error.kind !== 'time') throw error;
      console.warn(error.message);
      return { ok: false, reason: 'the part of the compiler that makes web pages has a mistake that this program finds', missing: [] };
    }
  }

  /** Ends the program. What is loaded stays, and the next `show` begins anew. */
  stop() {
    this.#isShown = false;
    if (this.#player.module) this.#player.interrupt();
    // Nothing runs yet, and what is loading would begin again. But what waits for it doesn't begin any more.
    else this.#player.forget('show');
  }

  /** Whether everything is there that programs need. */
  get isLoaded() {
    return !!this.#player.module;
  }

  /** Takes the program away. */
  close() {
    clearInterval(this.#clock);
    this.#sizes.disconnect();
    document.removeEventListener('visibilitychange', this.#see);
    this.#player.close();
    this.#maker?.close();
    this.#canvas?.remove();
    this.#field.remove();
  }

  /** Makes the thread, and a canvas for it: one that was given to a thread can't be given to another. */
  #open() {
    const canvas = document.createElement('canvas');
    Object.assign(canvas.style, { position: 'absolute', inset: '0', width: '100%', height: '100%', touchAction: 'none' });
    canvas.ariaHidden = 'true';
    this.#canvas?.remove();
    this.#canvas = canvas;
    this.#place.prepend(canvas);
    const thread = this.#thread = this.#options.thread();
    const offscreen = canvas.transferControlToOffscreen();
    thread.postMessage({ canvas: offscreen }, [offscreen]);
    thread.addEventListener('message', ({ data }) => {
      if (thread !== this.#thread) return;
      if (data.here) this.#unanswered = 0;
      if (data.said) this.#hear(data.said);
    });
    return thread;
  }

  #ask() {
    // Browsers slow down what can't be seen.
    if (!this.#isShown || document.hidden) this.#unanswered = 0;
    else if (++this.#unanswered > STUCK) {
      this.#isShown = false;
      this.#player.interrupt();
      this.#heard({ stuck: true });
      return;
    }
    this.#thread?.postMessage({ ask: 1 });
  }

  /** @param {any} said */
  #hear({ cursor, copy, paste, field, ...rest }) {
    if (cursor && this.#canvas) this.#canvas.style.cursor = CURSORS[cursor] ?? cursor;
    // Only what somebody has just asked for in the program.
    const isAsked = performance.now() - this.#lastTouched < 1000;
    if (copy !== undefined && isAsked) navigator.clipboard?.writeText(copy).catch(() => {});
    if (paste && isAsked) navigator.clipboard?.readText().then(text => this.#send({ event: 'paste', text }), () => {});
    if (field !== undefined) this.#show(field);
    if (rest.stopped) this.#isShown = false;
    if (Object.keys(rest).length) this.#heard(rest);
  }

  /** Where text goes in the program, or false. @param {any} state */
  #show(state) {
    const field = this.#field;
    // Without text to write, phones show no keyboard.
    field.inputMode = state ? MODES[state.kind] ?? 'text' : 'none';
    if (!state) return void (field.value = '');
    // The list of an input method comes to where the caret is.
    Object.assign(field.style, { left: `${state.x}px`, top: `${state.y}px`, height: `${state.height}px` });
    field.enterKeyHint = state.multiline ? 'enter' : 'done';
    if (this.#isComposing) return;
    if (field.value !== state.text) field.value = state.text;
    const units = (/** @type {number} */ characters) => [...state.text].slice(0, characters).join('').length;
    const [from, to] = state.selection.map(units);
    field.setSelectionRange(Math.min(from, to), Math.max(from, to), from > to ? 'backward' : 'forward');
  }

  /** Of the window of the program in px, and how many pixels of the display each has. */
  #size() {
    const { width, height } = this.#place.getBoundingClientRect(), zoom = this.#zoom;
    return { width: width / zoom, height: height / zoom, scale: devicePixelRatio * zoom };
  }

  #resized() {
    const size = this.#size();
    if (size.width && size.height) this.#send({ event: 'resize', ...size });
  }

  /** @param {any[]} events */
  #send(...events) {
    if (this.#isShown) this.#thread?.postMessage({ events });
  }

  #listen() {
    const place = this.#place, field = this.#field;
    /** @param {any} event */
    const at = event => {
      const box = place.getBoundingClientRect(), zoom = this.#zoom;
      return { time: performance.now(), x: (event.clientX - box.left) / zoom, y: (event.clientY - box.top) / zoom, shift: event.shiftKey, control: event.ctrlKey, alt: event.altKey, meta: event.metaKey };
    };
    for (const name of /** @type {const} */ (['down', 'move', 'up', 'cancel', 'leave'])) {
      place.addEventListener(`pointer${name}`, event => {
        if (name === 'down') {
          this.#lastTouched = performance.now();
          place.setPointerCapture(event.pointerId);
          field.focus({ preventScroll: true });
          event.preventDefault();
        }
        // The mouse is number 0, whatever the browser calls it.
        this.#send({ event: name, ...at(event), kind: event.pointerType, id: event.pointerType === 'mouse' ? 0 : event.pointerId, button: Math.max(event.button, 0), pressure: event.pressure });
      });
    }
    // The browser would take the focus away again.
    place.addEventListener('mousedown', event => event.preventDefault());
    place.addEventListener('contextmenu', event => event.preventDefault());
    place.addEventListener('wheel', event => {
      event.preventDefault();
      const by = event.deltaMode === 1 ? 100 / 3 : event.deltaMode === 2 ? place.clientHeight : 1;
      this.#send({ event: 'wheel', ...at(event), dx: event.deltaX * by, dy: event.deltaY * by, precise: event.deltaMode === 0 && (Math.abs(event.deltaY) < 50 || event.deltaX !== 0) });
    }, { passive: false });
    /** @type {Map<string, { key: string, base?: string }>} What is held, by its place on the keyboard: without Shift, a key goes up with another name. */
    const down = new Map();
    field.addEventListener('keydown', event => {
      const { key, shiftKey, ctrlKey, altKey, metaKey, repeat } = event;
      // An input method has it.
      if (event.isComposing || event.keyCode === 229 || HELD.test(key)) return;
      const isLeaving = this.#isLeaving;
      this.#isLeaving = key === 'Escape';
      if (key === 'Tab' && isLeaving) return;
      const command = isApple ? metaKey : ctrlKey && !event.getModifierState('AltGraph');
      // These are the browser's: a new tab, the address, loading the page again, the whole screen, its tools. And with `v` it gives the text without asking anybody.
      // Shortcuts are the same with Greek or Cyrillic letters on the keyboard.
      const base = /^[^\0-\u024f]$/.test(key) ? /^(?:Key|Digit)(.)$/.exec(event.code)?.[1].toLowerCase() ?? key : [...key].length === 1 ? key.toLowerCase() : undefined;
      if (command && !/^([aczxyb]|Arrow\w+|Home|End|Backspace|Delete|Enter)$/i.test(base ?? key) || /^F(5|11|12)$/.test(key)) return;
      this.#lastTouched = performance.now();
      event.preventDefault();
      down.set(event.code || key, { key, base });
      this.#send({ event: 'key', key, base, time: performance.now(), shift: shiftKey, control: ctrlKey, alt: altKey, meta: metaKey, repeated: repeat, command });
    });
    field.addEventListener('keyup', event => {
      // While Command is held, Macs don't tell of other keys that go up.
      const all = isApple && event.key === 'Meta' ? [...down.keys()] : [event.code || event.key];
      for (const code of all) {
        const held = down.get(code);
        if (!held) continue;
        down.delete(code);
        this.#send({ event: 'key_up', ...held, time: performance.now() });
      }
    });
    field.addEventListener('paste', event => {
      event.preventDefault();
      this.#send({ event: 'paste', text: event.clipboardData?.getData('text/plain') ?? '' });
    });
    // Phones, dictation and the list of symbols write without keys.
    field.addEventListener('beforeinput', event => {
      if (event.isComposing) return;
      event.preventDefault();
      const key = /** @type {Record<string, string>} */ ({ deleteContentBackward: 'Backspace', deleteContentForward: 'Delete', insertLineBreak: 'Enter', insertParagraph: 'Enter' })[event.inputType];
      if (key) this.#send({ event: 'key', key, time: performance.now() }, { event: 'key_up', key, time: performance.now() });
      else if (event.data) this.#send({ event: 'text', text: event.data });
    });
    field.addEventListener('compositionstart', () => this.#isComposing = true);
    field.addEventListener('compositionupdate', event => this.#send({ event: 'compose', text: event.data }));
    field.addEventListener('compositionend', event => {
      this.#isComposing = false;
      this.#send({ event: 'compose', text: '' }, ...event.data ? [{ event: 'text', text: event.data }] : []);
    });
    document.addEventListener('visibilitychange', this.#see);
    for (const name of ['focus', 'blur']) field.addEventListener(name, () => this.#send({ event: 'focus', has: name === 'focus' }));
  }
}
