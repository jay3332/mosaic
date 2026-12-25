// The compiler for the page: every function gives a promise, and the work is done on another thread.
//
//   import { start } from './compiler/index.js';
//   const mosaic = start();
//   const found = await mosaic.check({ 'main.mos': 'const a = b\n' });
//   if (found) for (const problem of found.diagnostics) …

/** The form of requests and answers that this file knows. */
const INTERFACE = 1;

/**
 * The texts of a program by their paths: `{ 'main.mos': '…', 'cards/row.mos': '…' }`.
 * @typedef {Record<string, string>} Files
 */
/**
 * A place in a file. `text.slice(from, to)` is what is there.
 * @typedef {object} Place
 * @property {string} file
 * @property {number} line From 1.
 * @property {number} column From 1, in characters as people count them.
 * @property {number} from
 * @property {number} to
 */
/**
 * A piece of a text with what comes there.
 * @typedef {object} Edit
 * @property {string} file
 * @property {number} from
 * @property {number} to
 * @property {string} text
 */
/**
 * @typedef {object} Fix
 * @property {string} title What it does: ``Write `320px` ``.
 * @property {boolean} certain Whether it is what was meant. The others are guesses.
 * @property {Edit[]} edits They don't overlap. All of them are needed, and they can be in several files.
 */
/**
 * @typedef {object} ProblemParts
 * @property {string} code `type.mismatch`. `explain` says more about it.
 * @property {'error' | 'warning' | 'info'} severity
 * @property {string} message One sentence, starting lower-case, with code between `` ` ``.
 * @property {number} end_line
 * @property {number} end_column
 * @property {string[]} [notes] More to know, one sentence each.
 * @property {(Place & { message: string })[]} [related] Other places that explain it. They can be in the library, in `std/…`.
 * @property {Fix[]} [fixes] The best one first.
 * @typedef {Place & ProblemParts} Problem
 */
/**
 * @typedef {object} Problems
 * @property {boolean} ok There are no errors, though there may be warnings.
 * @property {number} errors
 * @property {number} warnings
 * @property {number} fixable How many `fix` can mend without guessing.
 * @property {Problem[]} diagnostics The most basic ones first, so not in the order of their places.
 * @property {number} [omitted] How many there are besides these.
 */
/**
 * A file that is different now.
 * @typedef {object} Changed
 * @property {string} file
 * @property {string} text All of its new text.
 * @property {{ from: number, to: number, text: string }[]} changes How it came out of the old one: small pieces in order, with places in the old text.
 */
/** @typedef {{ file: string, line: number, column: number, code: string, title: string }} Done */
/** @typedef {Problems & { fixed: Done[], changed: Changed[] }} Fixed */
/** @typedef {Problems & { changed: Changed[] }} Formatted */
/**
 * @typedef {object} Part
 * @property {string} kind `property`, `event`, `field`, `case`, `state`, `computed`, `const`, `func` or `token`.
 * @property {string} name
 * @property {string} signature `busy: bool = false`
 * @property {string} [docs]
 * @property {number} from Where its name is.
 * @property {number} to
 */
/**
 * @typedef {object} Declaration
 * @property {string} kind The keyword: `component`, `func`, `struct` and so on.
 * @property {string} name
 * @property {string} signature `component Row`
 * @property {boolean} exported
 * @property {number} line
 * @property {number} from Where its name is.
 * @property {number} to
 * @property {string} [docs]
 * @property {Part[]} [parts]
 */
/** @typedef {{ ok: true, name: string, files: { file: string, docs?: string, declarations: Declaration[], tests: number }[] }} Outline */
/** @typedef {{ ok: true, code: string, severity: string, title: string, text: string, wrong: string, right: string }} Explanation */
/**
 * What a browser gets.
 * @typedef {object} Page
 * @property {true} ok
 * @property {string} html The file `index.html`, which asks for `app.css` and `app.js`. Empty if a function runs.
 * @property {string} css
 * @property {string} js An ES module.
 * @property {string} page All three as one document that needs nothing else, for `srcdoc`.
 * @property {string[]} packages What the script imports from others.
 * @property {string | null} run The function that the page calls, if it isn't an app. What it prints goes to `console.log`.
 * @property {{ html: number, css: number, js: number }} sizes In bytes.
 */
/**
 * Why there is no page although the program has no mistakes.
 * @typedef {object} NotYet
 * @property {false} ok
 * @property {string} reason
 * @property {(Partial<Place> & { what: string })[]} missing What is about the whole program has no place.
 */
/**
 * A program that runs.
 * @typedef {object} Shown
 * @property {true} ok
 * @property {string | null} component The path of the component that is shown: `cards.row.Row`. `null` if it is the `app`.
 * @property {string[]} components Those of the program that can be shown.
 * @property {{ name: string, why: string }[]} lost States that begin again, because the changed text has no place for them.
 * @property {Choices} [choices] What can be chosen. This and the rest are only there with `stage`.
 * @property {boolean} [has_app] Whether there is an app, too.
 * @property {{ service: string, by: string | null }[]} [stand_ins] What is played, and by whom. Without `by` nobody answers.
 * @property {string[]} [left_out] Files with errors, which the component doesn't need.
 * @property {{ name: string, why: string }[]} [wrong] Properties that couldn't have the value that was chosen.
 */
/**
 * What a program is shown with. Only `component`, `dark` and `language` are for every program; the rest is for a page that lets somebody choose, and says `stage`.
 * @typedef {object} Showing
 * @property {string | null} [component] One of them, in place of the `app`. Without one it is the `app`, or else the component from before, or the last one. `null` is the `app`.
 * @property {boolean} [dark]
 * @property {number} [width]
 * @property {number} [height]
 * @property {number} [scale]
 * @property {boolean} [reduced_motion]
 * @property {string} [language]
 * @property {boolean} [stage] Stand-ins play what isn't there, such as the network, and the answer says which, and what can be chosen.
 * @property {any} [packages] What the language server says about them.
 * @property {string} [theme]
 * @property {string} [locale]
 * @property {number} [text_scale]
 * @property {Record<string, any>} [props]
 * @property {Record<string, string>} [with] What plays a service.
 */
/**
 * A property that can have another value.
 * @typedef {object} Prop
 * @property {string} name
 * @property {string} type As in the language: `string?`.
 * @property {'bool' | 'number' | 'text' | 'case' | 'json'} kind What it is chosen with.
 * @property {string[]} [options] For a `case`.
 * @property {any} [value] What it has now. Not there if JSON can't say it, as for a function.
 * @property {boolean} [is_given]
 * @property {boolean} [is_made_up] Nobody has said a value, and the component has none of its own.
 */
/** @typedef {{ themes: string[], languages: string[], props: Prop[], services: { name: string, by: string[] }[] }} Choices */
/**
 * A view in the text of the program.
 * @typedef {object} View
 * @property {string} file
 * @property {number} line
 * @property {number} column
 * @property {number} from
 * @property {number} to
 * @property {[number, number, number, number]} area Where it is, in px: from the left, from the top, how wide and how high.
 */
/**
 * What the module is.
 * @typedef {object} Version
 * @property {string} version
 * @property {number} interface
 * @property {boolean} web Whether `compile` can give a page.
 * @property {boolean} show Whether `show` can run a program.
 * @property {string[]} requests Every `do` that there is. The function `ask` needs `ask`.
 */

/**
 * Why there is no answer. `kind` is
 * - `start`: the compiler couldn't be loaded, and nothing works,
 * - `question`: the question makes no sense, which is a mistake in the page,
 * - `stopped`: the compiler has a mistake, or the program is nested too deeply,
 * - `time`: it took too long,
 * - `closed`: `close` was called.
 *
 * After `stopped` and `time` everything goes on with the next question.
 */
export class CompilerError extends Error {
  name = 'CompilerError';
  /**
   * @param {'start' | 'question' | 'stopped' | 'time' | 'closed'} kind
   * @param {string} message
   * @param {string[]} [hints]
   */
  constructor(kind, message, hints = []) {
    super(message);
    this.kind = kind;
    this.hints = hints;
  }
}

/**
 * Starts the compiler. There is one for a page.
 * @param {ConstructorParameters<typeof Compiler>[0]} [options]
 */
export const start = options => new Compiler(options);

/** A question that has a newer one of its kind behind it isn't given up before so many milliseconds. */
const PATIENCE = 2000;

/** @typedef {{ question: object, kind?: string, isUrgent?: boolean, done: (answer?: any) => void, failed: (error: CompilerError) => void }} Asked */

export class Compiler {
  /** Not asked yet. @type {Asked[]} */
  #waiting = [];
  /** The one that is being answered. @type {Asked | undefined} */
  #asked;
  /** @type {Worker | undefined} */
  #worker;
  /** @type {WebAssembly.Module | undefined} */
  #module;
  #isReady = false;
  /** Why nothing works any more. @type {CompilerError | undefined} */
  #failure;
  #count = 0;
  /** How many messages the language server got. */
  #messages = 0;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  #clock;
  #begun = 0;
  /** How long the slowest answer to a kind of question took. Without one nobody knows whether this machine is slow. @type {Map<string | undefined, number>} */
  #slowest = new Map();
  #options;
  /** What the module is, once it is there. Rejects if it can't be loaded. @type {Promise<Version>} */
  ready;

  /**
   * @param {object} [options]
   * @param {string | URL} [options.address] Where the module is: next to the page, if nothing is said.
   * @param {(bytes: number) => void} [options.progress] Hears again and again how much of the module is there, counted without compression.
   * @param {number} [options.longest] Milliseconds that a question may take. After that the thread is stopped, and another one started.
   * @param {() => Worker} [options.worker] Makes the thread, for tests.
   * @param {WebAssembly.Module} [options.module] The module of another `Compiler`, so that it isn't loaded twice.
   */
  constructor({ address = new URL('../mosaic.wasm', import.meta.url), module, progress, longest = 10_000, worker = () => new Worker(new URL('worker.js', import.meta.url), { type: 'module', name: 'mosaic' }) } = {}) {
    this.#options = { address: String(address), progress, longest, worker };
    this.#module = module;
    this.#open();
    this.ready = this.#ask({ do: 'version' });
    this.ready.then(({ interface: number }) => {
      if (number !== INTERFACE) this.#fail(new CompilerError('start', 'the page and the compiler are of different versions: load the page again'));
    }, () => {});
  }

  /**
   * What is wrong with a program. `undefined` if `check` was called again before the answer was there: then only the last one counts.
   * @param {Files} files
   * @param {{ limit?: number, first?: string }} [options] `limit`: how many problems, 50 without it. `first`: the file whose problems come first.
   * @returns {Promise<Problems | undefined>}
   */
  check(files, { limit, first } = {}) {
    return this.#ask({ do: 'check', files: list(files), limit, first }, 'check');
  }

  /**
   * What a program declares. `undefined` if there is a newer question, as with `check`.
   * @param {Files} files
   * @param {{ file?: string }} [options] Only this file.
   * @returns {Promise<Outline | undefined>}
   */
  outline(files, { file } = {}) {
    return this.#ask({ do: 'outline', files: list(files), file }, 'outline');
  }

  /**
   * The page that a program becomes, what is wrong with it, or why it can't be made yet. `undefined` if there is a newer question, as with `check`.
   * @param {Files} files
   * @param {{ dev?: boolean, run?: string, component?: string }} [options] `dev`: code for people to read. `run`: a function without parameters
   *   that the page calls. `component`: one of them in place of the `app`. If nothing is said and there is no `app`, it is the function `main`, or
   *   the component that `show` takes.
   * @returns {Promise<Page | Problems | NotYet | undefined>}
   */
  compile(files, { dev, run, component } = {}) {
    return this.#ask({ do: 'compile', files: list(files), dev, run, component }, 'compile');
  }

  /**
   * Runs a program, or goes on with its changed text. Only `show.wasm` can do this, and `stage.js` does the rest.
   * @param {Files} files
   * @param {Showing} [options]
   * @returns {Promise<Shown | Problems | NotYet | undefined>}
   */
  show(files, options = {}) {
    return this.#ask({ do: 'show', files: list(files), ...options }, 'show');
  }

  /**
   * The view at a place of the program that runs, or without one the view with the focus. `file` isn't there if there is none.
   * @param {number} [x] @param {number} [y]
   * @returns {Promise<{ ok: true } & Partial<View> | undefined>}
   */
  at(x, y) {
    return this.#ask({ do: 'at', x, y }, 'at');
  }

  /**
   * Makes every fix that is certain, and those that follow from them, until nothing is left to do.
   * @param {Files} files
   * @param {{ likely?: boolean }} [options] `likely`: also the best guess for each of the others.
   * @returns {Promise<Fixed>}
   */
  fix(files, { likely } = {}) {
    return this.#ask({ do: 'fix', files: list(files), likely });
  }

  /**
   * Makes one fix. What was formatted stays so.
   * @param {Files} files The texts that the problem was found in.
   * @param {Fix} fix
   * @returns {Promise<{ ok: true, changed: Changed[] }>}
   */
  apply(files, { edits }) {
    return this.#ask({ do: 'apply', files: list(files), edits });
  }

  /**
   * Formats a program. Files with syntax errors stay as they are, and the errors are in the answer.
   * @param {Files} files
   * @param {{ file?: string }} [options] Only this file.
   * @returns {Promise<Formatted>}
   */
  format(files, { file } = {}) {
    return this.#ask({ do: 'format', files: list(files), file });
  }

  /**
   * What a code means, with a wrong and a right example.
   * @param {string} code
   * @returns {Promise<Explanation>}
   */
  explain(code) {
    return this.#ask({ do: 'explain', code });
  }

  /**
   * Asks the language server, in the words of its protocol, about files with the address `play:///<path>` and those of the library, `mosaic-std:/…`. It comes
   * before all other questions that still wait, because somebody waits for it. `undefined` if there is a newer question with the same method, or no answer.
   * @param {Files} files
   * @param {string} method Such as `textDocument/hover`.
   * @param {object} params
   * @param {{ isLast?: boolean }} [options] `isLast: false` if older questions with this method still count.
   * @returns {Promise<any>}
   */
  async ask(files, method, params, { isLast = true } = {}) {
    const id = ++this.#messages, answer = await this.#ask({ do: 'ask', files: list(files), message: { jsonrpc: '2.0', id, method, params } }, isLast ? method : undefined, true);
    return answer?.said?.find((/** @type {any} */ message) => message.id === id && !message.method)?.result ?? undefined;
  }

  /** What is loaded, for another `Compiler`. There once `ready` is. */
  get module() {
    return this.#module;
  }

  /** Stops the compiler as a mistake in it would, to try what the page does then. It rejects with `stopped`, and everything goes on. */
  stop() {
    return this.#ask({ do: 'stop' });
  }

  /** Answers the questions of a kind that nobody has begun with `undefined`, as a newer one would. @param {string} kind */
  forget(kind) {
    for (const old of this.#waiting) if (old.kind === kind) old.done();
    this.#waiting = this.#waiting.filter(old => old.kind !== kind);
  }

  /** Ends whatever the thread does, and starts another one. Whoever waits for an answer gets an error. */
  interrupt() {
    this.#worker?.terminate();
    this.#answered()?.failed(new CompilerError('stopped', 'it was interrupted'));
    this.#open();
  }

  /** Ends the thread. Whoever still waits gets an error. */
  close() {
    this.#fail(new CompilerError('closed', 'the compiler was closed'));
  }

  /**
   * @param {object} question
   * @param {string} [kind] Of those of a kind, only the last one counts.
   * @param {boolean} [isUrgent] It comes before those that aren't.
   * @returns {Promise<any>}
   */
  #ask(question, kind, isUrgent) {
    if (this.#failure) return Promise.reject(this.#failure);
    return new Promise((done, failed) => {
      if (kind) {
        // Nobody needs the answers to older questions any more.
        this.forget(kind);
        if (this.#asked?.kind === kind) {
          this.#asked.done();
          // It may never end, and then the newer one, which perhaps corrects that, would wait for nothing.
          this.#limit(Math.max(PATIENCE, 2 * (this.#slowest.get(kind) ?? Infinity)));
        }
      }
      const after = this.#waiting.findIndex(other => !other.isUrgent);
      this.#waiting.splice(isUrgent && after >= 0 ? after : this.#waiting.length, 0, { question, kind, isUrgent, done, failed });
      this.#next();
    });
  }

  #open() {
    this.#isReady = false;
    const { address, worker } = this.#options;
    const thread = this.#worker = worker();
    thread.onmessage = ({ data }) => {
      // One that was stopped can have said something just before.
      if (thread === this.#worker) this.#hear(data);
    };
    thread.onerror = event => {
      event.preventDefault?.();
      this.#fail(new CompilerError('start', event.message || "the compiler's thread can't be started"));
    };
    thread.postMessage(this.#module ? { module: this.#module } : { address });
  }

  #next() {
    if (this.#asked || !this.#isReady || !this.#waiting.length) return;
    const asked = this.#asked = this.#waiting.shift();
    this.#begun = performance.now();
    this.#limit(Infinity);
    this.#worker?.postMessage({ id: ++this.#count, question: asked?.question });
  }

  /** The question that is being answered may take so many milliseconds, and never more than `longest`. @param {number} time */
  #limit(time) {
    const { longest } = this.#options, most = Math.min(time, longest);
    clearTimeout(this.#clock);
    this.#clock = setTimeout(() => {
      const asked = this.#answered();
      if (!this.#slowest.has(asked?.kind)) this.#slowest.set(asked?.kind, 0);
      this.#worker?.terminate();
      asked?.failed(new CompilerError('time', `the compiler took longer than ${longest / 1000} s`));
      this.#open();
    }, this.#begun + most - performance.now());
  }

  #answered() {
    clearTimeout(this.#clock);
    const asked = this.#asked;
    this.#asked = undefined;
    return asked;
  }

  /** @param {{ bytes?: number, module?: WebAssembly.Module, failure?: string, id?: number, answer?: any, stopped?: string }} data */
  #hear({ bytes, module, failure, id, answer, stopped }) {
    if (bytes !== undefined) return this.#options.progress?.(bytes);
    if (failure !== undefined) return this.#fail(new CompilerError('start', failure));
    if (module) {
      this.#module = module;
      this.#isReady = true;
    } else if (id === this.#count && this.#asked) {
      const { kind, done, failed } = this.#asked;
      this.#answered();
      this.#slowest.set(kind, Math.max(this.#slowest.get(kind) ?? 0, performance.now() - this.#begun));
      if (stopped !== undefined) failed(new CompilerError('stopped', stopped));
      else if (answer.error !== undefined) failed(new CompilerError('question', answer.error, answer.hints));
      else done(answer);
    }
    this.#next();
  }

  /** For good. @param {CompilerError} error */
  #fail(error) {
    if (this.#failure) return;
    this.#failure = error;
    this.#worker?.terminate();
    this.#answered()?.failed(error);
    for (const { failed } of this.#waiting.splice(0)) failed(error);
  }
}

/** @param {Files} files */
const list = files => Object.entries(files).map(([path, text]) => ({ path, text }));
