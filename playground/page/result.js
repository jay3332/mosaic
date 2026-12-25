// What is known about a program: the outline, the formatted text, and what the generator makes. Each is only asked for while somebody looks at it.
import { colorLines } from './colors.js';
import { count, make, segments, size, withCode } from './dom.js';
import { getItem, setItem } from './keep.js';

/** @typedef {import('../compiler/index.js').Outline} Outline */

/** A text in color, line by line. @param {string} text @param {Set<number>} [changed] Lines that are different. @param {boolean} [isPlain] Another language than Mosaic. */
export const listing = (text, changed = new Set, isPlain = false) => {
  const lines = text.replace(/\n$/, '').split('\n'), colors = isPlain ? [] : colorLines(lines);
  return make('div.listing', {}, lines.map((line, i) => make(changed.has(i) ? 'div.changed' : 'div', {}, isPlain ? line : colored(line, colors[i]))));
};
/** @param {string} line @param {import('./colors.js').Piece[]} colors */
const colored = (line, colors) => {
  const parts = [];
  let at = 0;
  for (const { kind, from, to } of colors) {
    if (from > at) parts.push(line.slice(at, from));
    parts.push(make(`span.${kind || 'x'}`, {}, line.slice(from, to)));
    at = to;
  }
  parts.push(line.slice(at));
  return parts;
};
/** One line of code. @param {string} text */
const code = text => colored(text, colorLines([text])[0]);

/** @param {Element} pane @param {Outline} outline @param {(place: { from: number, to: number }) => void} go */
export const showOutline = (pane, { files }, go) => {
  const [{ docs = '', declarations, tests } = { docs: '', declarations: [], tests: 0 }] = files;
  /** The first sentences of a description. @param {string | undefined} docs */
  const about = docs => docs ? make('p', {}, withCode(docs.split('\n\n')[0].replaceAll('\n', ' '))) : undefined;
  pane.replaceChildren(declarations.length || docs ? make('div.declared', {},
    about(docs),
    declarations.map(({ signature, line, from, to, exported, docs, parts = [] }) => make('section', {},
      make('h3', {}, make('button', { onclick: () => go({ from, to }) }, make('span', {}, exported ? [make('span.k', {}, 'export'), ' '] : undefined, code(signature)), make('small', { 'aria-label': `line ${line}` }, line))),
      about(docs),
      parts.length ? make('ul', {}, parts.map(({ kind, signature, docs, from, to }) => make('li', {},
        // Most signatures begin with what they are, but not those of properties and events.
        make('button', { onclick: () => go({ from, to }) }, make('span', {}, signature.startsWith(`${kind} `) ? code(signature) : [make('span.k', {}, kind), ' ', code(signature.replace(/^on /, ''))])),
        about(docs)))) : undefined)),
    tests ? make('section', {}, make('p', {}, count(tests, 'test'))) : undefined) : make('p.quietly', {}, 'The program declares nothing yet.'));
};

/**
 * @param {Element} pane
 * @param {{ text: string, changed?: { text: string, changes: { from: number, to: number, text: string }[] }, isWrong: boolean }} what `changed` if it isn't formatted.
 * @param {() => void} use
 */
export const showFormatted = (pane, { text, changed, isWrong }, use) => {
  pane.className = 'pane framed';
  if (isWrong) {
    // It was formatted before the mistake, and it will be again. What was shown stays until then.
    const words = pane.querySelector('.head span');
    if (words) words.textContent = 'Waits until the program can be read again';
    pane.querySelector('.head button')?.remove();
    if (!words) pane.replaceChildren(make('div.head', {}, make('span', {}, 'The program can only be formatted when it can be read')));
    return;
  }
  const lines = changed ? newLines(changed) : new Set;
  const scroll = pane.querySelector('.scroll'), at = scroll?.scrollTop ?? 0;
  pane.replaceChildren(
    make('div.head', {}, make('span', {}, changed ? `${count(lines.size, 'line')} would change` : 'The program is formatted'),
      changed ? make('div.tools', {}, make('button.small', { onclick: use }, 'Use this')) : undefined),
    make('div.scroll', { tabIndex: 0, role: 'group', 'aria-label': 'Formatted program' }, listing(changed?.text ?? text, lines)));
  /** @type {Element} */ (pane.querySelector('.scroll')).scrollTop = at;
};

/** The lines of the new text that weren't there before. @param {{ text: string, changes: { from: number, to: number, text: string }[] }} changed */
const newLines = ({ text, changes }) => {
  const lines = new Set;
  let by = 0;
  for (const { from, to, text: put } of changes) {
    const start = from + by, first = text.slice(0, start).split('\n').length - 1, last = first + put.split('\n').length - 1;
    for (let i = first; i <= last; i++) if (text.split('\n')[i] !== undefined) lines.add(i);
    by += put.length - (to - from);
  }
  return lines;
};

/** What a browser gets. */
const languages = /** @type {const} */ ([{ value: 'html', name: 'HTML' }, { value: 'css', name: 'CSS' }, { value: 'js', name: 'JavaScript' }]);

/**
 * What the generator made.
 * @param {Element} pane @param {import('../compiler/index.js').Page} page For people to read.
 * @param {import('../compiler/index.js').Page} [small] For browsers, as soon as it is known.
 */
export const showOutput = async (pane, page, small) => {
  const kept = getItem('output'), { value, name } = languages.find(({ value }) => value === kept) ?? languages[2], text = page[value];
  const words = make('span.state', {}, text ? 'With names and lines for people' : `The program needs no ${name}`);
  const isFocused = !!pane.querySelector('input:focus'), isSame = pane.querySelector('input:checked')?.getAttribute('value') === value, at = isSame ? pane.querySelector('.scroll')?.scrollTop ?? 0 : 0;
  pane.className = 'pane framed';
  pane.replaceChildren(
    make('div.head', {}, words, make('div.tools', {}, segments('Language', [...languages], value, to => {
      setItem('output', to);
      showOutput(pane, page, small);
    }))),
    make('div.scroll', { tabIndex: 0, role: 'group', 'aria-label': name }, text ? listing(text, undefined, true) : undefined));
  /** @type {Element} */ (pane.querySelector('.scroll')).scrollTop = at;
  if (isFocused) /** @type {HTMLElement} */ (pane.querySelector('input:checked')).focus();
  if (!text || !small) return;
  words.textContent = `${size(small.sizes[value])} for browsers`;
  if (!globalThis.CompressionStream) return;
  const packed = await new Response(new Blob([small[value]]).stream().pipeThrough(new CompressionStream('gzip'))).arrayBuffer();
  words.textContent = `${size(small.sizes[value])} for browsers, ${size(packed.byteLength)} with gzip`;
};
