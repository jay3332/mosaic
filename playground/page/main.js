// Puts the page together: the program on the left, what is known about it on the right, and the compiler behind both.
import { start } from '../compiler/index.js';
import { bytes as allBytes, show as canShow } from '../made/about.js';
import { examples } from '../made/programs.js';
import { AddressError, pack, unpack } from './address.js';
import { Completion } from './complete.js';
import { drawIcons, get, keyOf, make, say, setIcon, withCode } from './dom.js';
import { Editor, movePlace, moveMarks } from './editor.js';
import { Hover, knownFrom, targetFrom } from './hover.js';
import { dropProgram, getItem, getProgram, getPrograms, keepProgram, newId, setItem } from './keep.js';
import { Library, nameOf } from './library.js';
import { Links } from './links.js';
import { Places } from './places.js';
import { Preview } from './preview.js';
import { ProblemList, summary } from './problems.js';
import { ProgramMenu } from './programs.js';
import { showFormatted, showOutline, showOutput } from './result.js';
import { Signature } from './signature.js';
import { makeSplit } from './split.js';

/** @typedef {import('../compiler/index.js').Problem} Problem */
/** @typedef {import('../compiler/index.js').Problems} Problems */
/** @typedef {{ from: number, to: number, text: string }} Change */

/** The name of the file for the compiler. */
const FILE = 'main.mos';
/** The same for the language server. */
const OWN = `play:///${FILE}`;
/** So long after the last key, what is found is shown. Before that, half a word would be a mistake again and again. */
const PAUSE = 400;
/** Milliseconds after which a stop in the loading is worth a word. */
const PATIENCE = 15_000;

const theme = /** @type {any} */ (window).theme;
const isMac = /Mac|iP(hone|ad)/.test(navigator.platform), hasFinger = matchMedia('(pointer: coarse)'), isNarrow = matchMedia('(max-width: 59.99em)');

drawIcons(document);

// ---- The program

/**
 * What is open. `id` is there if it is kept in this browser, and `known` is the text that this page has read or written there last. `example` is there if it
 * began as one of ours. `isForeign`: it came from a link, and `isAllowed`: somebody wants it to run all the same.
 * @type {{ title: string, original: string, id?: string, known?: string, example?: string, isForeign?: boolean, isAllowed?: boolean, isFresh?: boolean }}
 */
let now = { title: '', original: '' };
let isOpening = false;
/** What is behind `#` in the address, as far as it is about the program that is open. */
let address = '';
/** @type {ReturnType<typeof setTimeout> | undefined} */
let keeping;

/** @param {typeof now & { text?: string }} program */
const open = ({ text, ...program }) => {
  keep();
  now = program;
  way.length = 0;
  library.close();
  showWay();
  isOpening = true;
  try {
    editor.open(text ?? program.original);
  } finally {
    isOpening = false;
  }
  check();
  preview.leave();
  shown.clear();
  waitForResult();
  showName();
  if (program.id || !program.isForeign) setItem('last', program.id ?? `example:${program.example ?? ''}`);
};
const showName = () => {
  const { title, id, isForeign } = now;
  get('name').replaceChildren(title || 'Program', id ? make('small', {}, ' yours') : isForeign ? make('small', {}, ' from a link') : '');
};
/** The page has another program in its address than the one that is open. */
const clearAddress = () => {
  if (location.hash) history.replaceState(history.state, '', location.pathname + location.search);
  address = '';
};

/** @param {string} name */
const openExample = name => {
  const example = examples.find(example => example.name === name) ?? examples[0];
  open({ title: example.title, original: example.text, example: example.name });
};
/** @param {string} id */
const openKept = id => {
  const program = getProgram(id);
  if (!program) return false;
  open({ title: program.title, original: program.text, id, known: program.text, isForeign: program.isForeign });
  return true;
};

/** Once is enough. */
let isWarned = false;
/** Keeps the program in this browser, once somebody has changed it. */
const keep = () => {
  clearTimeout(keeping);
  keeping = undefined;
  const { text } = editor;
  if (!now.id || text === now.known) return;
  // Somebody has gone on with it in another tab.
  const there = getProgram(now.id), isElsewhere = there && there.text !== now.known;
  if (now.isFresh && (text === now.original || !text.trim())) {
    // It is what it was again, so there is nothing to keep.
    if (!isElsewhere) dropProgram(now.id);
    now.id = now.known = undefined;
    if (now.example) setItem('last', `example:${now.example}`);
  } else {
    if (isElsewhere) now.id = newId(), notice('This program was changed in another tab too. Now both are in the list.');
    now.known = text;
    if (!keepProgram({ id: now.id, title: now.title, text, time: Date.now(), isForeign: now.isForeign && !now.isAllowed || undefined }) && !isWarned) isWarned = true, notice("This browser doesn't keep programs. Copy the link if you want to come back to this one.");
    setItem('last', now.id);
  }
  showName();
};
const edited = () => {
  if (!now.id && editor.text !== now.original) {
    now.id = newId();
    now.isFresh = true;
    // From here on it is somebody's own.
    if (now.isForeign || !now.title) now.title = titleOf(editor.text);
    showName();
  }
  clearAddress();
  clearTimeout(keeping);
  keeping = setTimeout(keep, 300);
};
/** What a program is called that has no name: how it describes itself, or its first component. @param {string} text */
const titleOf = text => {
  const [, about] = /^\/\/! *(.+?)[.:]?\s*$/.exec(text.slice(0, 200).split('\n', 1)[0]) ?? [], [, name] = /\bcomponent\s+(\p{Lu}[\p{L}\p{N}_]*)/u.exec(text) ?? [];
  return about && about.length <= 40 ? about : about ? `${about.slice(0, 38).trimEnd()}…` : name && name !== 'App' ? name : 'Program';
};
/** Shows what was written in another tab meanwhile, if nothing is lost here. */
const catchUp = () => {
  if (!now.id || document.hidden || editor.text !== now.known) return;
  const there = getProgram(now.id);
  if (there && there.text !== now.known) openKept(now.id);
};
addEventListener('pagehide', keep);
addEventListener('focus', catchUp);
document.addEventListener('visibilitychange', () => {
  if (document.hidden && keeping) keep();
  catchUp();
});

const menu = new ProgramMenu({
  open: ({ name }) => {
    clearAddress();
    openExample(name);
    editorFirst();
  },
  openKept: id => {
    clearAddress();
    openKept(id);
    editorFirst();
  },
  drop: id => {
    const program = getProgram(id);
    dropProgram(id);
    if (now.id === id) now.id = now.known = undefined, showName();
    if (program) notice(`${program.title} was deleted.`, { name: 'Undo', do: () => keepProgram(program) });
  },
  empty: () => {
    clearAddress();
    open({ title: '', original: '' });
    editorFirst();
  },
  now: () => {
    // What was written just now is in the list too.
    keep();
    return now;
  },
});
/** After a choice the program is what counts, but on a phone the keyboard stays away. */
const editorFirst = () => {
  if (isNarrow.matches) choose('program');
  if (!hasFinger.matches) editor.area.focus({ preventScroll: true });
};

// ---- What is said once

/** @param {string} text @param {{ name: string, do: () => void }} [action] */
const notice = (text, action) => {
  const place = get('notice'), [words] = place.children;
  words.replaceChildren(text, ...action ? [' ', make('button.small', { onclick: () => {
    place.hidden = true;
    action.do();
  } }, action.name)] : []);
  place.hidden = false;
  say(text);
};
get('notice').lastElementChild.onclick = () => get('notice').hidden = true;

// ---- The compiler

/** @type {ReturnType<typeof start>} */
let mosaic;
/** Why there is no compiler. */
let failure = '';
let isLoaded = false;
/** Whether the compiler can say what something is, and what can stand somewhere. */
let canTell = false;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let patience;

const load = () => {
  const bar = get('loading');
  failure = '';
  isLoaded = false;
  /** @param {number} bytes */
  const progress = bytes => {
    if (failure || isLoaded) return;
    bar.hidden = false;
    bar.value = Math.min(bytes / allBytes, 1);
    headline(`Loading the compiler, ${Math.floor(bar.value * 100)} %`);
    get('again').hidden = true;
    clearTimeout(patience);
    patience = setTimeout(() => {
      headline('The compiler is still loading');
      get('again').hidden = false;
    }, PATIENCE);
  };
  const compiler = mosaic = start({ progress });
  progress(0);
  const done = () => {
    clearTimeout(patience);
    bar.hidden = true;
  };
  compiler.ready.then(({ requests }) => {
    if (compiler !== mosaic) return;
    done();
    isLoaded = true;
    canTell = requests.includes('ask');
    get('again').hidden = true;
  }, error => {
    if (compiler !== mosaic) return;
    done();
    failure = error.message[0].toUpperCase() + error.message.slice(1);
    headline(failure);
    get('again').hidden = false;
    say(failure);
    waitForResult();
  });
};
get('again').onclick = () => {
  mosaic.close();
  load();
  waitForResult();
  check();
};

const files = () => ({ [FILE]: editor.text });
/** Asks something about the program. Gives nothing if there is a newer program by then. @template T @param {(files: Record<string, string>) => Promise<T>} question */
const ask = async question => {
  const { text } = editor, compiler = mosaic;
  try {
    const answer = await question(files());
    return text === editor.text && compiler === mosaic ? answer : undefined;
  } catch (/** @type {any} */ error) {
    if (compiler !== mosaic || error.kind === 'start' || error.kind === 'closed') return;
    if (text === editor.text) {
      headline(`No answer: ${error.message}`);
      say(`The compiler gave no answer: ${error.message}`);
    }
  }
};

// ---- Problems

const nothing = /** @type {Problems} */ ({ ok: true, errors: 0, warnings: 0, fixable: 0, diagnostics: [] });
/** What is shown. */
let found = nothing;
/** An answer that waits until nobody types any more. @type {{ answer: Problems, text: string } | undefined} */
let waiting;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let pause;
let typed = -Infinity;
/** What was said last about problems. */
let told = '';

const check = async () => {
  const answer = await ask(files => mosaic.check(files));
  if (!answer) return;
  waiting = { answer, text: editor.text };
  settle();
};
const settle = () => {
  clearTimeout(pause);
  const left = typed + PAUSE - performance.now();
  if (left > 0) pause = setTimeout(settle, left);
  else if (waiting && waiting.text === editor.text) {
    const { answer } = waiting;
    waiting = undefined;
    show(answer);
  }
};

/** @param {Problems} answer */
const show = answer => {
  found = answer;
  list.show(answer, editor.text);
  editor.mark(list.problems.map(({ from, to, severity }) => ({ from, to, kind: severity })).reverse());
  const { errors, diagnostics, fixable } = answer, all = summary(answer), badge = get('tab-count');
  headline(all);
  badge.hidden = !diagnostics.length;
  badge.textContent = String(diagnostics.length + (answer.omitted ?? 0));
  badge.classList.toggle('warning', !errors);
  get('fix-all').hidden = !fixable;
  get('fix-all').textContent = fixable === 1 ? 'Fix 1' : `Fix all ${fixable}`;
  get('fix-all').title = 'Make every fix that is certain';
  get('previous').hidden = get('next').hidden = !diagnostics.length;
  if (all !== told) say(all);
  told = all;
  select();
  refresh();
  offerFixes(answer);
};
/** The program of a link that was tried with its fixes. @type {string | undefined} */
let offered;
/** What an older Mosaic knew without an import is a mistake now, and every fix for that is certain. @param {Problems} answer */
const offerFixes = async ({ errors, fixable }) => {
  const { text } = editor;
  if (!errors || !fixable || !now.isForeign || text !== now.original || text === offered) return;
  offered = text;
  const answer = await ask(files => mosaic.fix(files));
  if (answer && !answer.errors) notice('This program was written for an older Mosaic.', { name: 'Make it fit', do: () => get('fix-all').click() });
};
/** The words above the list. With the list closed they are about the problem at the caret. @param {string} text */
const headline = text => {
  if (text !== headline.text) hover.recheck();
  headline.text = text;
  tellAtCaret();
};
headline.text = '';
const tellAtCaret = () => {
  const here = isListOpen() ? undefined : problemAt(editor.selection.start), place = get('problems-text');
  const text = here && editor.isFocused ? here.message : headline.text;
  if (place.dataset.text === text) return;
  place.dataset.text = text;
  place.replaceChildren(.../** @type {any[]} */ (withCode(text)));
};

/** @param {number} at */
const problemAt = at => list.problems.find(({ from, to }) => from <= at && at <= to);

const list = new ProblemList({
  go: ({ from, to }) => goTo(from, to),
  explain: code => mosaic.explain(code),
  fix: async (problem, fix) => {
    const answer = await ask(files => mosaic.apply(files, fix));
    if (answer) change(answer.changed, `Done: ${fix.title}`);
  },
});
/** @param {number} from @param {number} [to] */
const goTo = (from, to = from) => {
  closeLibrary();
  if (isNarrow.matches) choose('program');
  // On a phone the keyboard would hide half of what somebody wants to see.
  if (hasFinger.matches && !editor.isFocused) editor.point(from);
  else editor.go(from, to);
};

/** Puts what the compiler has changed into the editor. @param {{ file: string, changes: Change[] }[]} changed @param {string} words */
const change = (changed, words) => {
  const [{ changes } = { changes: [] }] = changed.filter(({ file }) => file === FILE);
  // Nothing changes unseen under a file of the library.
  closeLibrary();
  editor.change(changes);
  say(words.replaceAll('`', ''));
};
get('fix-all').onclick = async () => {
  const answer = await ask(files => mosaic.fix(files));
  if (!answer) return;
  change(answer.changed, `Made ${answer.fixed.length === 1 ? 'one fix' : `${answer.fixed.length} fixes`}`);
  (get('fix-all').hidden ? get('problems-toggle') : get('fix-all')).focus();
};
const format = async () => {
  const answer = await ask(files => mosaic.format(files));
  if (!answer) return;
  if (answer.changed.length) change(answer.changed, 'Formatted');
  else say(answer.errors ? "The program can't be formatted, because it can't be read" : 'The program is formatted already');
  if (!answer.changed.length && answer.errors) notice("The program can't be formatted, because it can't be read. The problems below say where.");
};
get('format').onclick = format;

/** @param {1 | -1} way */
const step = way => {
  const { problems } = list, at = editor.selection.start;
  if (!problems.length) return say(headline.text);
  closeLibrary();
  const next = way > 0 ? problems.find(({ from }) => from > at) ?? problems[0] : problems.findLast(({ from }) => from < at) ?? problems[problems.length - 1];
  if (isNarrow.matches) choose('program');
  editor.go(next.from);
  hover.tell([next], editor, next.from);
  const { line, message } = next;
  say(`Problem ${problems.indexOf(next) + 1} of ${problems.length}, line ${line}: ${message}`.replaceAll('`', ''));
};
get('next').onclick = () => step(1);
get('previous').onclick = () => step(-1);

const isListOpen = () => !get('program').classList.contains('closed');
/** @param {boolean} isOpen */
const openList = isOpen => {
  get('program').classList.toggle('closed', !isOpen);
  get('problems-toggle').ariaExpanded = String(isOpen);
  get('split-problems').tabIndex = isOpen ? 0 : -1;
  tellAtCaret();
};
get('problems-toggle').onclick = () => {
  openList(!isListOpen());
  if (!isNarrow.matches) setItem('list', isListOpen() ? undefined : 'closed');
};
get('problems-list').addEventListener('keydown', (/** @type {KeyboardEvent} */ event) => {
  if (event.key === 'Escape') editor.area.focus();
});

// ---- What the language server knows

/**
 * Asks the language server. Nobody has to hear that it gave no answer: there is no card then, and no list.
 * @param {string} method @param {object} params @param {{ isLast?: boolean }} [options]
 */
const tell = async (method, params, options) => {
  if (!canTell) return;
  try {
    return await mosaic.ask(files(), method, params, options);
  } catch {}
};
/** The same about the program. @param {string} method @param {object} params @param {{ isLast?: boolean }} [options] */
const tellHere = (method, params, options) => tell(method, method === 'completionItem/resolve' ? params : { textDocument: { uri: OWN }, ...params }, options);

/** The file in an editor. @param {Editor} from */
const uriOf = from => from === editor ? OWN : library.uri;
/** @param {string} uri @param {number} line */
const whereIs = (uri, line) => uri === OWN ? `line ${line}` : nameOf(uri);
/** What was asked about last. The card and the links ask about the same place, and otherwise the second question would drop the first. */
let looked = { uri: '', text: '', at: -1, known: /** @type {Promise<import('./hover.js').Known | undefined> | undefined} */ (undefined) };
/** What is at a place, and where that is declared. @param {Editor} from @param {number} at */
const lookUp = (from, at) => {
  const uri = uriOf(from), { text } = from;
  if (looked.known && looked.at === at && looked.uri === uri && looked.text === text) return looked.known;
  const about = { textDocument: { uri }, position: from.positionOf(at) };
  const found = Promise.all([tell('textDocument/hover', about), tell('textDocument/definition', about)]).then(([hover, definition]) => {
    // Something newer was asked meanwhile, or there is no answer for another reason.
    if (hover === undefined || definition === undefined) if (looked.known === found) looked.known = undefined;
    return knownFrom(from, hover, definition, uri, whereIs);
  });
  looked = { uri, text, at, known: found };
  return found;
};
/** The editor that can be seen. */
const inSight = () => library.editor ?? editor;

const hover = new Hover(get('tip'), {
  editor: inSight,
  problems: (from, at) => from === editor ? list.problems.filter(({ from, to }) => from <= at && (at < to || from === to && at === from)) : [],
  ask: lookUp,
  go: target => goToTarget(target),
});
const links = new Links(get('tip').parentElement, { isMac, editor: inSight, ask: lookUp, go: (from, at) => define(from, at) });
get('editor').addEventListener('scroll', () => {
  hover.hide();
  completion.place();
  signature.place();
}, { passive: true });

/** Goes to where something is declared. @param {Editor} from @param {number} at */
const define = async (from, at) => {
  const { text } = from, uri = uriOf(from), answer = await tell('textDocument/definition', { textDocument: { uri }, position: from.positionOf(at) });
  if (from !== inSight() || from.text !== text) return;
  const target = targetFrom(answer, whereIs);
  if (target) goToTarget(target);
  else if (canTell) hover.note('Nothing is known about where this is declared.', from, at);
};

/** @type {Library} */
const library = new Library(get('library'), {
  read: async uri => (await tell('workspace/textDocumentContent', { uri }))?.text,
  select: () => hover.follow(inSight()),
  key: event => {
    if (event.key !== 'Escape' || hover.isShown) return keysFor(/** @type {Editor} */ (library.editor), event);
    leaveLibrary();
    return true;
  },
  scroll: () => hover.hide(),
});

/**
 * Where somebody was before going to a definition. The browser's own way back goes through them, on a phone with a gesture, so `history.state` says which one is
 * shown. Places in the program move with its text.
 * @typedef {{ uri: string, from: number, to: number, range?: import('./library.js').Range }} Stop
 */
const way = /** @type {Stop[]} */ ([]);
let wayAt = history.state?.way ?? 0;
/** @returns {Stop} */
const stopHere = () => {
  const { start, end } = editor.selection;
  return library.isShown ? { uri: library.uri, from: 0, to: 0, range: library.range } : { uri: OWN, from: start, to: end };
};
/** @param {Stop} stop Gives whether it is there. */
const showStop = async ({ uri, from, to, range }) => {
  hover.hide();
  if (uri === OWN) {
    library.close();
    showWay();
    editor.go(from, to);
  } else if (!range || !await library.open(uri, range)) return false;
  showWay();
  say(uri === OWN ? `The program, line ${editor.lineAt(from) + 1}` : `${nameOf(uri)}, line ${(range?.start.line ?? 0) + 1}, for reading only`);
  return true;
};
/** @param {import('./hover.js').Target} target */
const goToTarget = async ({ uri, range }) => {
  if (isNarrow.matches) choose('program');
  const from = stopHere(), isOwn = uri === OWN;
  if (!await showStop({ uri, range, from: isOwn ? editor.placeOf(range.start) : 0, to: isOwn ? editor.placeOf(range.end) : 0 })) return notice(`${nameOf(uri)} can't be opened.`);
  way.length = wayAt = history.state?.way ?? 0;
  way.push(from);
  history.pushState({ way: ++wayAt }, '');
  showWay();
};
addEventListener('popstate', ({ state }) => {
  const from = stopHere(), before = wayAt, stop = way[wayAt = state?.way ?? 0];
  // It is about a program that isn't open any more.
  if (!stop) return closeLibrary();
  way[before] = from;
  if (location.hash !== address) history.replaceState(state, '', location.pathname + location.search + address);
  showStop(stop);
});
/** The library covers the program, which is still there under it. */
const showWay = () => {
  get('editor').inert = library.isShown;
  get('back').lastElementChild.textContent = way[wayAt - 1]?.uri === OWN ? 'Back to the program' : 'Back';
};
get('back').onclick = () => way[wayAt - 1] ? history.back() : leaveLibrary();
/** Goes to the program, however many files of the library somebody has looked at. */
const leaveLibrary = () => {
  if (!library.isShown) return;
  const last = way.findLastIndex(({ uri }, i) => i < wayAt && uri === OWN);
  if (last >= 0 && history.state?.way === wayAt) return history.go(last - wayAt);
  closeLibrary();
  editorFirst();
};
/** What comes next is about the program. */
const closeLibrary = () => {
  hover.hide();
  library.close();
  showWay();
};

// ---- The editor

const select = () => {
  hover.follow(editor);
  completion.follow();
  places.follow();
  signature.follow();
  list.highlight(editor.isFocused ? problemAt(editor.selection.start) : undefined);
  tellAtCaret();
};
/** Milliseconds, when the first half of Ctrl K Ctrl I was pressed. */
let begun = -Infinity;
/** The keys that both editors have. @param {Editor} from @param {KeyboardEvent} event */
const keysFor = (from, event) => {
  const { ctrlKey, metaKey, altKey, shiftKey } = event, key = keyOf(event), isCommand = (isMac ? metaKey : ctrlKey) && !altKey && !shiftKey, isSecond = performance.now() - begun < 2000;
  if (/^(Control|Meta|Shift|Alt)$/.test(key)) return false;
  begun = isCommand && key === 'k' ? performance.now() : -Infinity;
  if (isCommand && key === 'k') return true;
  if (isCommand && key === 'i' && isSecond) hover.open(from);
  // The tools of the browser have this key everywhere else.
  else if (key === 'F12' && !ctrlKey && !metaKey && !altKey && !shiftKey) define(from, from.selection.start);
  else return false;
  return true;
};
/** @type {Editor} */
const editor = new Editor(get('editor'), {
  change: (change, how) => {
    typed = how === 'change' ? -Infinity : performance.now();
    list.problems = moveMarks(list.problems, change);
    for (const stop of way) if (stop.uri === OWN) stop.from = movePlace(stop.from, [change]), stop.to = movePlace(stop.to, [change]);
    hover.hide();
    links.clear();
    places.move(change);
    // What somebody waits for comes first.
    completion.typed(change, how);
    signature.typed(how);
    if (isOpening) return;
    edited();
    check();
  },
  select,
  // Where there are places to fill in, Tab goes to the next one, if nothing in the list was chosen.
  key: event => event.key === 'Tab' && !completion.isChosen && places.key(event) && (completion.close(), true) || completion.key(event) || places.key(event) || signature.key(event) || keysFor(editor, event),
});
const places = new Places(editor);
/** @type {Completion} */
const completion = new Completion(editor, { card: get('suggestions'), about: get('suggestion'), row: get('suggestion-row') }, {
  ask: tellHere,
  isTouched: () => hasFinger.matches,
  done: all => {
    places.begin(all);
    signature.typed('keys');
  },
  show: () => signature.place(),
});
const signature = new Signature(editor, get('signature'), { ask: tellHere, taken: () => completion.side });

// ---- The right side

const panes = ['preview', 'outline', 'formatted', 'output'];
/** The one on the right, and the only one on a phone if it isn't the program. */
let pane = panes.includes(getItem('pane') ?? '') ? /** @type {string} */ (getItem('pane')) : 'preview';
let isProgram = true;
/** The texts that each pane shows. @type {Map<string, string>} */
const shown = new Map;

const tabs = /** @type {HTMLButtonElement[]} */ ([...document.querySelectorAll('[role=tab]')]);
/** @param {string} name @param {boolean} [isFocused] */
const choose = (name, isFocused) => {
  if (name === 'program') isProgram = true;
  else {
    isProgram = false;
    pane = name;
    setItem('pane', name);
  }
  arrange();
  if (isFocused) get(`tab-${name}`).focus();
  refresh();
};
/** Shows what is chosen, with one pane or two. */
const arrange = () => {
  const one = isNarrow.matches, chosen = one && isProgram ? 'program' : pane;
  document.querySelector('main')?.setAttribute('data-pane', chosen);
  for (const tab of tabs) {
    const { pane: name = '' } = tab.dataset, isChosen = name === chosen;
    tab.ariaSelected = String(isChosen);
    tab.tabIndex = isChosen ? 0 : -1;
    tab.setAttribute('aria-controls', name);
    if (name !== 'program') get(name).hidden = name !== pane;
  }
  const program = get('program');
  if (one) program.setAttribute('role', 'tabpanel'), program.setAttribute('aria-labelledby', 'tab-program'), program.removeAttribute('aria-label');
  else program.removeAttribute('role'), program.removeAttribute('aria-labelledby'), program.setAttribute('aria-label', 'Program');
};
const row = /** @type {HTMLElement} */ (document.querySelector('[role=tablist]'));
row.addEventListener('click', ({ target }) => {
  const tab = /** @type {HTMLElement} */ (target).closest('[role=tab]');
  if (tab instanceof HTMLElement) choose(tab.dataset.pane ?? '');
});
row.addEventListener('keydown', event => {
  const all = tabs.filter(tab => tab.offsetParent), at = all.indexOf(/** @type {any} */ (document.activeElement)), { key } = event;
  const next = key === 'ArrowRight' ? at + 1 : key === 'ArrowLeft' ? at - 1 : key === 'Home' ? 0 : key === 'End' ? all.length - 1 : undefined;
  if (next === undefined || at < 0) return;
  event.preventDefault();
  choose(all[(next + all.length) % all.length].dataset.pane ?? '', true);
});
isNarrow.addEventListener('change', () => {
  arrange();
  openList(isNarrow.matches ? false : getItem('list') !== 'closed');
  refresh();
});
// Without the module that runs programs and makes web pages, the rest works.
get('tab-output').hidden = get('tab-preview').hidden = !canShow;
if (!canShow && (pane === 'output' || pane === 'preview')) pane = 'outline';

const preview = new Preview({
  go: (line, column) => {
    const lines = editor.text.split('\n'), at = lines.slice(0, line - 1).join('\n').length + (line > 1 ? 1 : 0) + column - 1;
    goTo(Math.min(at, editor.text.length));
  },
  again: () => runAgain(),
  loading: (words, again) => {
    const element = get('output');
    if (pane !== 'output' || element.querySelector('.listing')) return;
    element.replaceChildren(make('p.quietly', {}, words), again ? make('p.quietly', {}, make('button', { onclick: () => {
      again();
      refresh();
    } }, 'Try again')) : '');
  },
});

/** Before there is anything to show. */
const waitForResult = () => {
  const words = failure ? 'There is nothing to show without the compiler.' : isLoaded ? '' : 'Waits for the compiler.';
  preview.explain(words, undefined, true);
  for (const name of panes.slice(1)) {
    get(name).className = 'pane';
    get(name).replaceChildren(make('p.quietly', {}, words));
  }
};

/** Brings what somebody looks at up to date. */
const refresh = async () => {
  const { text } = editor, compiler = mosaic;
  if (!isLoaded || isNarrow.matches && isProgram || shown.get(pane) === text || waiting) return;
  const name = pane, element = get(name);
  if (name === 'outline') {
    const outline = await ask(files => mosaic.outline(files));
    if (outline) showOutline(element, outline, ({ from, to }) => goTo(from, to));
    else return;
  } else if (name === 'formatted') {
    const answer = await ask(files => mosaic.format(files));
    if (!answer) return;
    showFormatted(element, { text, changed: answer.changed[0], isWrong: !answer.changed.length && !answer.ok && answer.diagnostics.some(({ code }) => code.startsWith('syntax')) }, format);
  } else if (name === 'preview') {
    // Somebody else's program isn't ours to start: it can reach nothing, but it could look like something that it isn't.
    if (now.isForeign && !now.isAllowed) preview.explain('This program came with a link. Have a look at it, and run it if you like. It can reach nothing but its own picture, and copy a text when you press something in it.', { name: 'Run', do: runAgain }, true);
    else {
      const answer = await preview.run(files(), theme.isDark);
      if (answer === undefined || text !== editor.text || compiler !== mosaic) return;
      if (answer && !answer.ok) showWhyNot(/** @type {import('../compiler/index.js').NotYet | Problems} */ (answer));
    }
  } else {
    const answer = await preview.compile(files(), { dev: true });
    // What was loading has said itself why it isn't there, and how to try again.
    if (!answer || text !== editor.text || compiler !== mosaic) return;
    if (answer.ok) {
      showOutput(element, /** @type {import('../compiler/index.js').Page} */ (answer));
      // What people get is made small, and nobody wants to read that. Only its size counts.
      preview.compile(files(), { dev: false }).then(small => {
        if (small?.ok && text === editor.text) showOutput(element, /** @type {import('../compiler/index.js').Page} */ (answer), /** @type {import('../compiler/index.js').Page} */ (small));
      });
    }
    // With errors, what was there stays until they are gone.
    else if ('reason' in answer || !element.querySelector('.listing')) element.className = 'pane', element.replaceChildren(make('p.quietly', {}, 'reason' in answer ? sentence(answer) : 'The code is here when the program has no errors.'));
  }
  shown.set(name, text);
};
/** @param {any} answer */
const sentence = ({ reason, missing }) => {
  const what = missing.map((/** @type {any} */ { what, line }) => line ? `${what} in line ${line}` : what).join(', ');
  return `${reason[0].toUpperCase()}${reason.slice(1)}${what ? `: ${what}` : ''}.`;
};

/** Why the program doesn't run as it is now. @param {import('../compiler/index.js').NotYet | Problems} answer */
const showWhyNot = answer => {
  if ('reason' in answer) preview.explain(sentence(answer), undefined, true);
  else if (preview.isRunning) preview.fallBehind();
  else preview.explain('The program runs here when it has no errors.', undefined, true);
};
/** Begins anew. */
const runAgain = () => {
  if (now.isForeign && !now.isAllowed) {
    now.isAllowed = true;
    // The next time it doesn't ask any more.
    const there = now.id && getProgram(now.id);
    if (there) keepProgram({ ...there, isForeign: undefined });
  }
  preview.stop();
  shown.delete('preview');
  refresh();
};

// ---- The address

/** Opens what is in the address. Gives whether there was something. */
const openAddress = async () => {
  address = location.hash;
  let packed = address.slice(1);
  if (!packed) return false;
  try {
    packed = decodeURIComponent(packed);
  } catch {} // Then `unpack` says that it can't be read.
  if (examples.some(({ name }) => name === packed)) {
    openExample(packed);
    return true;
  }
  try {
    const text = await unpack(packed), own = getPrograms().find(program => program.text === text), example = examples.find(example => example.text === text);
    if (own) openKept(own.id);
    else if (example) openExample(example.name);
    else open({ title: titleOf(text), original: text, isForeign: true });
    return true;
  } catch (/** @type {any} */ error) {
    if (!(error instanceof AddressError)) throw error;
    notice(error.message);
    return false;
  }
};
addEventListener('hashchange', () => {
  if (location.hash !== address) openAddress();
});

/** @type {ReturnType<typeof setTimeout> | undefined} */
let copied;
const share = async () => {
  const button = get('share-text');
  try {
    const link = new URL(`#${await pack(editor.text)}`, location.href).href;
    keep();
    history.replaceState(history.state, '', link);
    address = location.hash;
    const long = link.length > 4000 ? ` It has ${link.length.toLocaleString('en')} characters, and some apps cut off long ones.` : '';
    try {
      await navigator.clipboard.writeText(link);
      say(`The link is copied.${long}`);
      if (long) notice(`The link is copied.${long}`);
    } catch {
      return notice(`This browser doesn't let the page copy. The link is in the address bar now.${long}`);
    }
    button.textContent = 'Copied';
    setIcon(get('share'), 'check');
    clearTimeout(copied);
    copied = setTimeout(() => {
      button.textContent = 'Copy link';
      setIcon(get('share'), 'link');
    }, 2000);
  } catch (/** @type {any} */ error) {
    if (!(error instanceof AddressError)) throw error;
    notice(error.message);
  }
};
get('share').onclick = share;

// ---- Light and dark

const looks = /** @type {const} */ ({ system: ['monitor', 'as on this device', 'light'], light: ['sun', 'light', 'dark'], dark: ['moon', 'dark', 'system'] });
const showTheme = () => {
  const [picture, words] = looks[/** @type {keyof typeof looks} */ (theme.now)];
  setIcon(get('theme'), picture);
  get('theme').ariaLabel = get('theme').title = `Colors: ${words}`;
  preview.setDark(theme.isDark);
};
get('theme').onclick = () => {
  theme.set(looks[/** @type {keyof typeof looks} */ (theme.now)][2]);
  showTheme();
  say(get('theme').title);
};
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', showTheme);
showTheme();

// ---- Keys

get('help-button').onclick = () => get('help').showModal();
if (isMac) {
  // Command and the space bar are the search of the system.
  for (const key of document.querySelectorAll('kbd')) key.textContent = (key.textContent ?? '').replace(/^Ctrl Space$/, '⌃ Space').replace('Ctrl', '⌘').replace('Alt', '⌥').replace('Shift', '⇧');
  get('format').title = '⌘ S';
}
addEventListener('keydown', event => {
  const { shiftKey, altKey } = event, key = keyOf(event), command = (event.ctrlKey || event.metaKey) && !altKey && !shiftKey;
  if (key === 'F8') step(shiftKey ? -1 : 1);
  else if (command && key === 's') format();
  else if (command && key === 'Enter' && !event.isComposing) {
    if (canShow) choose('preview'), runAgain();
  } else if (command && key === '.') {
    const at = editor.selection.start, line = editor.lineAt(at), here = problemAt(at) ?? list.problems.find(({ from }) => editor.lineAt(from) === line);
    if (here) {
      openList(true);
      list.focusOn(here);
    } else say('There is no problem in this line');
  } else if (key === 'Escape' && hover.isShown) hover.hide();
  else return;
  event.preventDefault();
});

// ---- Room

/** @param {string} name */
const percent = name => {
  const [first, second] = name === 'result' ? [get('program').offsetWidth, document.querySelector('.result')?.clientWidth ?? 0] : [document.querySelector('.editor-frame')?.clientHeight ?? 0, get('problems').offsetHeight];
  return Math.round(first / (first + second) * 1000) / 10 || 50;
};
const { style } = document.documentElement;
makeSplit(get('split-result'), {
  name: 'result',
  look: () => ({ at: percent('result'), from: 25, to: 75 }),
  move: at => {
    style.setProperty('--left', `${at}fr`);
    style.setProperty('--right', `${100 - at}fr`);
  },
  reset: () => ['--left', '--right'].forEach(name => style.removeProperty(name)),
});
makeSplit(get('split-problems'), {
  name: 'problems',
  look: () => ({ at: percent('problems'), from: 20, to: 88 }),
  move: at => style.setProperty('--problems', `${100 - at}%`),
  reset: () => style.removeProperty('--problems'),
});

// Safari covers the page with the keyboard and only tells it how much can still be seen. Others make the page smaller, as `interactive-widget` says.
const { visualViewport } = window;
const fit = () => {
  if (!visualViewport || visualViewport.scale > 1.01) return;
  const { height } = visualViewport;
  if (innerHeight - height > 60) style.setProperty('--seen', `${height}px`), scrollTo(0, 0);
  else style.removeProperty('--seen');
};
visualViewport?.addEventListener('resize', fit);
visualViewport?.addEventListener('scroll', fit);

// ---- Begin

// `theme.js` has seen that this browser is too old, and the page says so.
const isOld = document.documentElement.classList.contains('old');
arrange();
openList(isNarrow.matches ? false : getItem('list') !== 'closed');
if (!isOld) load();
waitForResult();
if (!isOld && !await openAddress()) {
  const last = getItem('last') ?? '';
  if (!last || last.startsWith('example:') || !openKept(last)) openExample(last.slice(8));
}
