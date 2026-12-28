// The page in the panel: a program that runs beside its source. The extension says which files there are and where the cursor is, `show.wasm` runs the
// program on a thread of its own, and this file puts them together.
import type { Problem, Shown } from '../../../playground/compiler/index.js';
import { compile } from '../../../playground/compiler/module.js';
import { type Said, Stage } from '../../../playground/compiler/stage.js';
import thread from 'thread:player';
import type { Chosen, Place, Spot, ToPage } from '../src/messages';
import { ChoicesForm } from './choices';
import { fill, get, make, withCode } from './dom';

/** A phone and a tablet that many people have, in px. */
const SIZES = { phone: [390, 844], tablet: [820, 1180] } as const;
/** Around a window that doesn't fill the panel. */
const MARGIN = 12;
/** Half a word is always a mistake, so mistakes wait until somebody stops typing. In ms. */
const PATIENCE = 400;
/** How long it is said that states began again. */
const A_WHILE = 6000;
/** Lines that are kept of what a program prints. */
const MOST_LINES = 200;

/** A program as it was at one time. */
interface Program {
  readonly files: Readonly<Record<string, string>>;
  readonly packages: unknown;
}

const host = acquireVsCodeApi();
const view = get('view');
const frame = get('window');
const mark = get('mark');
const empty = get('empty');
const over = get('over');
const component = get<HTMLSelectElement>('component');
const stay = get<HTMLButtonElement>('stay');
const size = get<HTMLSelectElement>('size');
const own = get('own');
const wide = get<HTMLInputElement>('wide');
const high = get<HTMLInputElement>('high');
const zoom = get('zoom');
const colors = get<HTMLSelectElement>('colors');
const more = get<HTMLButtonElement>('more');
const around = get('around');
const printed = get<HTMLDetailsElement>('printed');

let chosen: Chosen = {};
/** The newest program, whether it has mistakes or not. */
let program: Program | undefined;
/** The last one without mistakes, which the picture shows, and what it was shown with. */
let good: (Program & { readonly options: string }) | undefined;
let shown: Shown | undefined;
let spot: Spot | undefined;
/** The component that the cursor is in, and `null` for the app. */
let cursor: string | null = null;
/** The component that the panel stays with. `undefined` if it follows the cursor. */
let stays: string | null | undefined;
/** It stays with the next one that it shows. */
let isToStay = false;
let hasApp = false;
/** Only the answer to the last question counts. */
let asked = 0;
let stage: Stage | undefined;

// --- The program ---------------------------------------------------------------------------------------------------------------------------------------

/** What the page of an extension can't get as a file: threads begin from an address that the page has made itself. */
const player = URL.createObjectURL(new Blob([thread], { type: 'text/javascript' }));

const loaded = (async () => {
  const address = document.body.dataset.module ?? '';
  // Here and not in the thread, which reaches nothing of the extension in some editors.
  const module = await compile(address);
  stage = new Stage(frame, { address, module, thread: () => new Worker(player, { name: 'program' }), heard: hear });
  layout();
  return stage;
})();
loaded.catch(error => explain(`What runs programs can't be loaded: ${error.message}`));

const isDark = (): boolean => {
  const { classList } = document.body;
  return chosen.colors ? chosen.colors === 'dark' : classList.contains('vscode-dark') || (classList.contains('vscode-high-contrast') && !classList.contains('vscode-high-contrast-light'));
};

/** What a program is shown with. */
const options = () => {
  const wanted = stays === undefined ? cursor : stays;
  const { theme, locale, props } = chosen;
  return {
    stage: true, component: wanted, dark: isDark(), theme, locale, with: chosen.with,
    props: props?.[wanted ?? ''],
  };
};

/** Shows the newest program, and as long as that has mistakes the last one without, which goes on. */
async function update(): Promise<void> {
  const now = program;
  if (!now) return;
  const number = ++asked;
  try {
    const stage = await loaded;
    if (number !== asked) return;
    const wanted = options();
    const key = JSON.stringify(wanted);
    const answer = await show(stage, now, wanted);
    if (!answer || number !== asked) return;
    if ('components' in answer) {
      forgetErrors();
      accept(answer, { ...now, options: key });
      return;
    }
    if ('diagnostics' in answer) sayErrors(answer.errors, answer.diagnostics);
    else sayNothing(sentence(answer.reason), wayOut());
    // Another look, or another component, is possible all the same.
    if (!good || good.options === key) return;
    const older = await show(stage, good, wanted);
    if (older && 'components' in older && number === asked) accept(older, { ...good, options: key });
  } catch (error) {
    if (number === asked) fail(error);
  }
}

async function show(stage: Stage, { files, packages }: Program, wanted: ReturnType<typeof options>): Promise<Awaited<ReturnType<Stage['show']>>> {
  try {
    return await stage.show(files, { ...wanted, packages });
  } catch (error) {
    // Something was chosen for another package, and this one doesn't have it.
    if (kindOf(error) !== 'question' || !(wanted.theme || wanted.with)) throw error;
    return stage.show(files, { ...wanted, packages, theme: undefined, with: undefined });
  }
}

const kindOf = (error: unknown): string | undefined => (error as { kind?: string } | undefined)?.kind;

function accept(answer: Shown, of: NonNullable<typeof good>): void {
  good = of;
  shown = answer;
  hasApp = answer.has_app ?? (answer.component === null);
  if (isToStay || (stays !== undefined && stays !== answer.component)) stays = answer.component;
  isToStay = wasStuck = false;
  frame.classList.add('is-there');
  empty.replaceChildren();
  say('stopped');
  say('nothing');
  isNew = true;
  const { lost, left_out = [], choices, stand_ins, wrong = [] } = answer;
  sayForAWhile(lost.map(({ name, why }) => `\`${name}\` began again: ${why}`).join('. '));
  leftOut = left_out;
  sayAround(stand_ins);
  showParts();
  if (choices) more.hidden = !form.show(answer.component, choices, wrong, chosen);
  openChoices();
}

function fail(error: unknown): void {
  const kind = kindOf(error);
  if (kind === 'closed') return;
  const message = error instanceof Error ? error.message : String(error);
  if (kind === 'time') isStuck();
  // The program was ended while there was a newer one, which runs now.
  else if (kind === 'stopped' && wasStuck && program?.files !== good?.files) void update();
  else if (kind === 'question') sayNothing(sentence(message));
  else if (kind !== 'start' && !(kind === 'stopped' && wasStuck)) explain(`The program can't be shown, because of a mistake in Mosaic: ${message}`, runAgain());
  wasStuck = false;
}

/** The program was ended, because it didn't answer. */
let wasStuck = false;
function isStuck(): void {
  explain("The program didn't answer for some seconds, so it was ended. It may be in a loop that never ends.", runAgain());
}

function hear(said: Said): void {
  if (said.stuck) {
    wasStuck = true;
    isStuck();
  }
  if (said.stopped) {
    const { message, file, line = 1, from = 0 } = said.stopped;
    say('stopped', 'error', ['Stopped: ', ...withCode(message)], file ? { file, line, from } : undefined, runAgain());
  }
  if (said.printed) print(said.printed.map(text => new Text(text)));
  // A place in the web that it wants to go to is only a link, with all of its address.
  const address = said.open === undefined ? undefined : webAddress(said.open);
  if (address) print([make('span', {}, 'It wants to open ', make('a', { href: address }, address))]);
  if (said.stand_ins) sayAround(said.stand_ins, said.unanswered);
}

const runAgain = () => make('button', { onclick: () => {
  say('stopped');
  void update();
} }, 'Run again');

/** Without the name before an `@`, which can look like another site. */
function webAddress(text: string): string | undefined {
  try {
    const address = new URL(text);
    address.username = address.password = '';
    return /^https?:$/.test(address.protocol) ? address.href : undefined;
  } catch {
    return undefined;
  }
}

// --- What is said about it -------------------------------------------------------------------------------------------------------------------------------

/** Lines over the lower edge of the picture, so that nothing moves when they come and go. */
const lines = new Map<string, HTMLElement>();

/** Says something in a line, or without words nothing any more. With a place, a click leads there. */
function say(name: string, kind = '', words?: (string | Node)[], place?: Place, action?: HTMLElement): void {
  lines.get(name)?.remove();
  lines.delete(name);
  if (!words) return;
  const text = place
    ? make('button', { className: 'words', title: 'Go to the source', onclick: () => host.postMessage({ type: 'goto', place }) }, ...words)
    : make('span', { className: 'words' }, ...words);
  const line = make('div', { className: `line ${kind}` }, text, action);
  lines.set(name, line);
  over.append(line);
}

let patience: ReturnType<typeof setTimeout> | undefined;
/** The newest mistakes, for the line that waits. */
let sayThem = () => {};

function sayErrors(count: number, diagnostics: readonly Problem[]): void {
  const first = diagnostics.find(({ severity }) => severity === 'error') ?? diagnostics[0];
  if (!first) return;
  const errors = count === 1 ? 'an error' : `${count} errors`;
  sayThem = () => {
    const { file, line, from } = first;
    if (!good) empty.replaceChildren('It is shown as soon as there are no errors.');
    say('errors', 'error', [good ? `As it was before ${errors}: ` : `${count === 1 ? 'An error' : errors}: `, ...withCode(first.message)], { file, line, from });
  };
  clearTimeout(patience);
  if (good) patience = setTimeout(() => sayThem(), PATIENCE);
  else sayThem();
}

/** There are none any more, also none that were still waiting. */
function forgetErrors(): void {
  clearTimeout(patience);
  say('errors');
}

/** Why there is nothing to show. What was there goes on. */
function sayNothing(why: string, action?: HTMLElement): void {
  forgetErrors();
  if (good) say('nothing', '', withCode(why), undefined, action);
  else explain(why, action);
}

const sentence = (text: string) => text && text[0]?.toUpperCase() + text.slice(1);

/** In place of the picture. */
function explain(text: string, action?: HTMLElement): void {
  frame.classList.remove('is-there');
  empty.replaceChildren(...withCode(text), ...action ? [make('br'), action] : []);
}

let isOver: ReturnType<typeof setTimeout> | undefined;
function sayForAWhile(words: string): void {
  clearTimeout(isOver);
  say('lost', '', words ? withCode(words) : undefined);
  if (words) isOver = setTimeout(() => say('lost'), A_WHILE);
}

/** Files with mistakes that the component doesn't need. */
let leftOut: readonly string[] = [];

/** What is different from the real program: who plays its services, and what is missing. */
function sayAround(standIns: NonNullable<Shown['stand_ins']> = [], unanswered: readonly string[] = []): void {
  const words = [
    leftOut.length && `Without ${leftOut.join(', ')}, because of errors there`,
    standIns.length && `Stand-ins: ${standIns.map(({ service, by }) => `${service} (${by ?? 'nobody answers'})`).join(', ')}`,
    unanswered.length && `No answer to ${unanswered.join(', ')}`,
  ].filter(Boolean).join('. ');
  around.hidden = !words;
  if (around.textContent !== words) around.textContent = around.title = words;
}

/** The text has changed since the last line that was printed. */
let isNew = true;
function print(things: Node[]): void {
  const list = printed.querySelector('ol') as HTMLOListElement;
  if (isNew) list.replaceChildren();
  isNew = false;
  const isAtEnd = list.scrollTop + list.clientHeight >= list.scrollHeight - 4;
  list.append(...things.map(thing => make('li', {}, thing)));
  while (list.childElementCount > MOST_LINES) list.firstChild?.remove();
  const last = list.lastElementChild?.textContent ?? '';
  const count = list.childElementCount;
  (printed.querySelector('summary span') as HTMLElement).textContent = `Printed${count > 1 ? ` ${count} lines` : ''}: ${last.slice(0, 200)}`;
  printed.hidden = false;
  if (isAtEnd) list.scrollTop = list.scrollHeight;
}

// --- Which component -------------------------------------------------------------------------------------------------------------------------------------

function showParts(): void {
  if (shown) {
    const name = (path: string) => path.replace(/^main\./, '');
    fill(component, [...hasApp ? [['', 'App'] as const] : [], ...shown.components.map(path => [path, name(path)] as const)]);
    get('which').hidden = false;
    component.value = shown.component ?? '';
  }
  stay.ariaPressed = String(stays !== undefined);
  keep();
  host.postMessage({ type: 'shown', component: shown?.component ?? null, stays: stays !== undefined });
}

const keep = () => spot && host.setState({ spot, stays });

component.onchange = () => {
  stays = component.value || null;
  showParts();
  void update();
};
function follow(): void {
  stays = undefined;
  showParts();
  void update();
}
/** What the panel stays with may be gone, or have another name. */
const wayOut = () => stays === undefined ? undefined : make('button', { onclick: follow }, 'Follow the cursor');
stay.onclick = () => {
  if (stays !== undefined) return follow();
  stays = shown?.component ?? null;
  showParts();
};

// --- How it is shown -------------------------------------------------------------------------------------------------------------------------------------

function choose(what: Partial<Chosen>): void {
  chosen = { ...chosen, ...what };
  host.postMessage({ type: 'choose', chosen });
}

const form = new ChoicesForm(get('choices'), what => {
  choose(what);
  void update();
});

/** Puts the window of the program into the middle, as large as it can be without being larger than it is. */
function layout(): void {
  const wanted = chosen.size === 'own' ? chosen.own : chosen.size && SIZES[chosen.size];
  size.value = chosen.size ?? '';
  own.hidden = chosen.size !== 'own';
  view.classList.toggle('is-full', !wanted);
  if (!wanted) {
    frame.removeAttribute('style');
    zoom.textContent = '';
    if (stage) stage.zoom = 1;
    return;
  }
  const [width, height] = wanted;
  const { clientWidth, clientHeight } = view;
  const factor = Math.min(1, Math.max((clientWidth - 2 * MARGIN) / width, 0.05), Math.max((clientHeight - 2 * MARGIN) / height, 0.05));
  Object.assign(frame.style, {
    position: 'absolute', width: `${width}px`, height: `${height}px`, transformOrigin: '0 0', transform: `scale(${factor})`,
    left: `${Math.round((clientWidth - width * factor) / 2)}px`, top: `${Math.round((clientHeight - height * factor) / 2)}px`,
  });
  zoom.textContent = factor < 1 ? `${Math.round(factor * 100)} %` : '';
  if (stage) stage.zoom = factor;
}
new ResizeObserver(layout).observe(view);

size.onchange = () => {
  const { clientWidth, clientHeight } = frame;
  choose({ size: (size.value || undefined) as Chosen['size'], ...size.value === 'own' && !chosen.own ? { own: [clientWidth, clientHeight] as const } : {} });
  setOwn();
  layout();
};
const setOwn = () => [wide.valueAsNumber, high.valueAsNumber] = chosen.own ?? SIZES.phone;
own.oninput = () => {
  if (!wide.reportValidity() || !high.reportValidity() || !wide.value || !high.value) return;
  choose({ own: [wide.valueAsNumber, high.valueAsNumber] });
  layout();
};
colors.onchange = () => {
  choose({ colors: (colors.value || undefined) as Chosen['colors'] });
  void update();
};
let wasDark = isDark();
// The editor has other colors now.
new MutationObserver(() => {
  if (wasDark === (wasDark = isDark())) return;
  void update();
}).observe(document.body, { attributeFilter: ['class'] });

more.onclick = () => {
  choose({ isOpen: !chosen.isOpen });
  openChoices();
};
function openChoices(): void {
  more.ariaExpanded = String(!!chosen.isOpen);
  get('choices').hidden = more.hidden || !chosen.isOpen;
}

// --- From a view to its line -------------------------------------------------------------------------------------------------------------------------------

/** Where the pointer is over the window, in px of the program. */
let pointer: readonly [number, number] | undefined;

const placeOf = ({ clientX, clientY }: MouseEvent): readonly [number, number] => {
  const box = frame.getBoundingClientRect();
  const factor = stage?.zoom ?? 1;
  return [(clientX - box.left) / factor, (clientY - box.top) / factor];
};

async function markAt(place: readonly [number, number] | undefined): Promise<void> {
  pointer = place;
  const found = place && await stage?.at(...place);
  if (pointer !== place) return;
  mark.hidden = !found;
  if (!found) return;
  const box = frame.getBoundingClientRect();
  const outside = view.getBoundingClientRect();
  const factor = stage?.zoom ?? 1;
  const [x, y, width, height] = found.area;
  Object.assign(mark.style, {
    left: `${box.left - outside.left + x * factor}px`, top: `${box.top - outside.top + y * factor}px`,
    width: `${width * factor}px`, height: `${height * factor}px`,
  });
}

async function go(place?: readonly [number, number]): Promise<void> {
  const found = await stage?.at(...place ?? []);
  if (found) host.postMessage({ type: 'goto', place: { file: found.file, line: found.line, from: found.from } });
}

/** The pointer over the window, wherever it is there. */
let lastMove: PointerEvent | undefined;
for (const name of ['pointerdown', 'pointermove', 'pointerup'] as const) {
  frame.addEventListener(name, event => {
    lastMove = event;
    if (!event.altKey) return void (mark.hidden || markAt(undefined));
    // The program doesn't hear of it.
    event.stopPropagation();
    event.preventDefault();
    if (name === 'pointerdown' && event.button === 0) void go(placeOf(event));
    if (name === 'pointermove') void markAt(placeOf(event));
  }, { capture: true });
}
frame.addEventListener('pointerleave', () => {
  lastMove = undefined;
  void markAt(undefined);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Alt' && lastMove) {
    // The menu of the editor doesn't need to hear of it.
    event.preventDefault();
    if (!event.repeat) void markAt(placeOf(lastMove));
  }
  if (event.altKey && event.key === 'Enter' && frame.contains(document.activeElement)) {
    event.stopPropagation();
    event.preventDefault();
    void go();
  }
}, { capture: true });
document.addEventListener('keyup', event => {
  if (event.key !== 'Alt' || !lastMove) return;
  event.preventDefault();
  void markAt(undefined);
});
window.addEventListener('blur', () => void markAt(undefined));
document.addEventListener('keydown', ({ key }) => key === 'Tab' && view.classList.add('with-keys'), { capture: true });
document.addEventListener('pointerdown', () => view.classList.remove('with-keys'), { capture: true });
// What the program has used is no shortcut of the editor.
frame.addEventListener('keydown', event => event.defaultPrevented && event.stopPropagation());

// --- What the extension says -----------------------------------------------------------------------------------------------------------------------------

/** The texts as they are now, by their paths. */
let files: Record<string, string> = {};

window.addEventListener('message', ({ data }: MessageEvent<ToPage>) => {
  if (data.type === 'start') {
    const kept = host.getState();
    chosen = data.chosen;
    stays = kept?.stays;
    isToStay = data.stays && stays === undefined;
    colors.value = chosen.colors ?? '';
    wasDark = isDark();
    setOwn();
    layout();
  } else if (data.type === 'files') {
    files = data.gone ? { ...files } : {};
    for (const path of data.gone ?? []) delete files[path];
    for (const { path, text } of data.files) files[path] = text;
    spot = data.spot;
    keep();
    const isSame = program && data.gone && !data.gone.length && !data.files.length;
    const before = cursor;
    if (!data.isFromHere) cursor = data.component;
    say('nothing');
    if (isSame && (stays !== undefined || before === cursor)) return;
    if (!isSame) program = { files, packages: data.packages ?? program?.packages };
    void update();
  } else if (data.type === 'nothing') {
    sayNothing(data.why, wayOut());
  }
});
host.postMessage({ type: 'ready' });
