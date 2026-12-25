// Selectors, as `[[compound, combinator], …]` lists from the right to the left, for the small DOM.
import { state } from './nodes.js';

const known = new Map;
/** Reads a list of selectors. It throws for what it doesn't know. */
export const parse = text => {
  if (!known.has(text)) known.set(text, split(text).map(one));
  return known.get(text);
};
/** Parts between commas that aren't in brackets. */
export const split = text => {
  const parts = [''];
  let depth = 0, quote = '';
  for (const c of text) {
    if (quote) quote = c === quote ? '' : quote;
    else if (c === '"' || c === "'") quote = c;
    else if (c === '(' || c === '[') depth++;
    else if (c === ')' || c === ']') depth--;
    if (c === ',' && !depth && !quote) parts.push('');
    else parts[parts.length - 1] += c;
  }
  return parts.map(part => part.trim());
};
const NAME = '(?:\\\\.|[\\w-]|[^\\x00-\\x7f])+';
/** `*`, a class or an id, an attribute, a pseudo-class with what is in its brackets, or an element. */
const PIECE = new RegExp(
  `(\\*)|(?:([.#])(${NAME}))|\\[\\s*(${NAME})\\s*(?:([~^$*|]?=)\\s*("[^"]*"|'[^']*'|[^\\]\\s]+)\\s*)?\\]|(::?)([\\w-]+)(?:\\(((?:[^()]|\\((?:[^()]|\\([^()]*\\))*\\))*)\\))?|(${NAME})`, 'y');
const bare = name => name.replace(/\\(.)/g, '$1');
const one = text => {
  const steps = [];
  // `key`: a class, an id or an element that what the selector fits has in any case.
  let i = 0, before = '', tests = [], weight = [0, 0, 0], key = '';
  const push = () => { steps.unshift([tests, before]), tests = [] };
  const lead = /^\s*([>+~])\s*/.exec(text);
  // Inside of `:has()` a selector can begin with a combinator.
  if (lead) before = lead[1], i = lead[0].length;
  while (i < text.length) {
    const gap = /\s*([>+~\s])\s*/y;
    gap.lastIndex = i;
    const between = gap.exec(text);
    if (between) {
      if (gap.lastIndex >= text.length) break;
      push();
      key = '';
      before = between[1].trim() || ' ';
      i = gap.lastIndex;
      continue;
    }
    PIECE.lastIndex = i;
    const found = PIECE.exec(text);
    if (!found) throw Error(`the selector "${text}" isn't known here`);
    const [, all, sign, name, attr, op, value, colons, pseudo, inside, tag] = found, own = name && bare(name), element = tag?.toLowerCase();
    i = PIECE.lastIndex;
    if (all) tests.push(() => true);
    else if (sign === '.') weight[1]++, key ||= '.' + own, tests.push(n => n.classes.includes(own));
    else if (sign === '#') weight[0]++, key ||= '#' + own, tests.push(n => n.getAttribute('id') === own);
    else if (attr) weight[1]++, tests.push(attribute(attr.toLowerCase(), op, value?.replace(/^(["'])(.*)\1$/, '$2')));
    else if (tag) weight[2]++, key ||= element, tests.push(n => n.localName === element);
    else {
      if (colons === '::') throw Error(`"::${pseudo}" is no element here`);
      const test = PSEUDO[pseudo]?.(inside);
      if (!test) throw Error(`":${pseudo}" isn't known here`);
      if (/^(not|is|has)$/.test(pseudo)) parse(inside)[0].weight.forEach((w, i) => { weight[i] += w });
      else if (pseudo !== 'where') weight[1]++;
      tests.push(test);
    }
  }
  push();
  return Object.assign(steps, { weight, key });
};
const attribute = (key, op, value) => n => {
  const own = n.getAttribute(key);
  if (own === null || !op) return own !== null;
  return op === '=' ? own === value : op === '^=' ? own.startsWith(value) : op === '$=' ? own.endsWith(value) : op === '*=' ? own.includes(value)
    : own.split(/\s+/).includes(value);
};
const constant = f => () => f, CONTROL = /^(button|input|textarea|select)$/;
/** A `<fieldset>` takes all in it along. */
const isDisabled = n => {
  if (!CONTROL.test(n.localName) && n.localName !== 'fieldset') return false;
  for (; n?.nodeType === 1; n = n.parentNode) if (n.hasAttribute('disabled') && (n.localName === 'fieldset' || CONTROL.test(n.localName))) return true;
  return false;
};
const inFocus = n => state.focus === n && n.isConnected;
const PSEUDO = {
  not: text => { const of = parse(text); return n => !matches(n, of) },
  is: text => { const of = parse(text); return n => matches(n, of) },
  where: text => { const of = parse(text); return n => matches(n, of) },
  has: text => { const of = parse(text); return n => of.some(s => has(n, s)) },
  root: constant(n => n.parentNode?.nodeType === 9),
  scope: constant(n => n.parentNode?.nodeType === 9),
  'first-child': constant(n => !!n.parentNode && !n.previousElementSibling), 'last-child': constant(n => !!n.parentNode && !n.nextElementSibling),
  'only-child': constant(n => !!n.parentNode && !n.previousElementSibling && !n.nextElementSibling),
  'nth-child': text => {
    const found = /^\s*(?:(odd)|(even)|(-?\d*)n\s*(?:([+-])\s*(\d+))?|(\d+))\s*$/.exec(text);
    if (!found) return;
    const [, odd, even, step, sign, plus, only] = found;
    const a = odd || even ? 2 : only ? 0 : step === '' ? 1 : step === '-' ? -1 : +step, b = odd ? 1 : even ? 0 : only ? +only : plus ? +(sign + plus) : 0;
    return n => {
      const i = n.parentNode?.children.indexOf(n) + 1;
      return a ? (i - b) % a === 0 && (i - b) / a >= 0 : i === b;
    };
  },
  empty: constant(n => !n.childNodes.some(n => n.nodeType !== 8)),
  disabled: constant(isDisabled), enabled: constant(n => CONTROL.test(n.localName) && !isDisabled(n)), checked: constant(n => n.checked === true),
  'read-only': constant(n => n.readOnly === true), 'placeholder-shown': constant(n => n.value === '' && !!n.placeholder),
  focus: constant(inFocus), 'focus-visible': constant(inFocus), 'focus-within': constant(n => !!state.focus && n.contains(state.focus)),
  hover: constant(n => !!state.over && n.contains(state.over)), active: constant(n => !!state.down && n.contains(state.down)),
  'popover-open': constant(n => !!n.isOpen), modal: constant(() => false), link: constant(n => n.localName === 'a' && n.hasAttribute('href')),
};

const before = n => { do n = n.previousSibling; while (n && n.nodeType !== 1); return n };
/** Whether what is left of a selector fits something in the right place. `scope` is where one of `:has()` begins. */
const fits = (n, steps, i, scope) => {
  if (!n || n.nodeType !== 1 || !steps[i][0].every(test => test(n))) return false;
  const how = steps[i][1];
  if (i === steps.length - 1) {
    if (!scope) return true;
    if (how === '~') return n.parentNode === scope.parentNode && (scope.compareDocumentPosition(n) & 4) > 0;
    return how === '>' ? n.parentNode === scope : how === '+' ? before(n) === scope : n !== scope && scope.contains(n);
  }
  if (how === '>') return fits(n.parentNode, steps, i + 1, scope);
  if (how === '+') return fits(before(n), steps, i + 1, scope);
  if (how === '~') {
    for (let x = before(n); x; x = before(x)) if (fits(x, steps, i + 1, scope)) return true;
    return false;
  }
  for (let x = n.parentNode; x; x = x.parentNode) if (fits(x, steps, i + 1, scope)) return true;
  return false;
};
const has = (n, steps) => {
  const how = steps.at(-1)[1], around = how === '+' || how === '~' ? n.parentNode : n;
  return !!around && walk(around, x => fits(x, steps, 0, n), true).length > 0;
};
const walk = (root, is, one) => {
  const out = [];
  for (let n = root.firstChild; n;) {
    if (n.nodeType === 1 && is(n)) {
      out.push(n);
      if (one) return out;
    }
    if (n.firstChild) { n = n.firstChild; continue }
    while (n && n !== root && !n.nextSibling) n = n.parentNode;
    n = n && n !== root ? n.nextSibling : null;
  }
  return out;
};
export const matches = (n, selectors) => selectors.some(steps => fits(n, steps, 0));
export const matching = (n, steps) => fits(n, steps, 0);
export const select = (root, selectors, one) => walk(root, n => matches(n, selectors), one);
