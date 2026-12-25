// What the style sheet says about an element, for the small DOM: all rules whose selectors are known here, with inheritance and `var()`, and without math.
import { state } from './nodes.js';
import { matching, parse, split } from './select.js';

let rules = [], index = null, tried = new Map;
/** Rules by the last class, id or element of their selectors, so that few are tried for an element. */
const candidates = el => {
  if (!index) {
    index = new Map;
    rules.forEach((rule, i) => {
      rule.at = i;
      index.has(rule.steps.key) ? index.get(rule.steps.key).push(rule) : index.set(rule.steps.key, [rule]);
    });
  }
  const key = `${el.localName} ${el.attributes.get('id') || ''} ${el.attributes.get('class') || ''}`;
  if (!tried.has(key)) {
    const keys = ['', el.localName, '#' + el.getAttribute('id'), ...new Set(el.classes.map(name => '.' + name))];
    tried.set(key, keys.flatMap(key => index.get(key) || []).sort((a, b) => a.at - b.at));
  }
  return tried.get(key);
};
/** Reads a style sheet. Rules that nobody here can follow are left out. */
export const addSheet = text => {
  text = text.replace(/\/\*[^]*?\*\//g, '');
  const body = (from, media, isWeak) => {
    // `from` is behind a `{` or at the start. Gives where the block ends.
    let i = from, start = from, quote = '';
    for (; i < text.length; i++) {
      const c = text[i];
      if (quote) { if (c === '\\') i++; else if (c === quote) quote = ''; continue }
      if (c === '"' || c === "'") quote = c;
      else if (c === ';') start = i + 1;
      else if (c === '}') return i + 1;
      else if (c === '{') {
        const head = text.slice(start, i).trim(), at = /^@([\w-]+)\s*([^]*)$/.exec(head);
        if (!at) i = rule(head, i + 1, media, isWeak);
        else if (/^(media|container)$/.test(at[1])) i = body(i + 1, [...media, at[1] === 'media' ? at[2] : 'not all'], isWeak);
        else if (/^(layer|supports)$/.test(at[1])) i = body(i + 1, media, isWeak || at[1] === 'layer');
        else i = skip(i + 1);
        start = i--;
      }
    }
    return i;
  }, skip = i => {
    for (let depth = 1; depth && i < text.length; i++) depth += text[i] === '{' ? 1 : text[i] === '}' ? -1 : 0;
    return i;
  }, rule = (head, i, media, isWeak) => {
    const end = skip(i), declarations = readDeclarations(text.slice(i, end - 1));
    for (const part of split(head)) {
      let steps;
      try { [steps] = parse(part) } catch { continue }
      rules.push({ steps, declarations, media, rank: [isWeak ? 0 : 1, ...steps.weight, rules.length] });
    }
    return end;
  };
  body(0, [], false);
  rules.sort((a, b) => a.rank.reduce((d, x, i) => d || x - b.rank[i], 0));
  index = null, tried = new Map;
  state.version++, state.looks++;
};
export const forget = () => { rules = [], index = null, tried = new Map, known = new WeakMap };
const readDeclarations = text => (text.match(/(?:[^;"'(]|"[^"]*"|'[^']*'|\((?:[^()"']|"[^"]*"|\((?:[^()]|\([^()]*\))*\))*\))+/g) || []).map(part => {
  const i = part.indexOf(':'), value = part.slice(i + 1).trim(), name = part.slice(0, i).trim();
  return i > 0 && [name.startsWith('--') ? name : name.toLowerCase(), value.replace(/\s*!important$/, ''), /!important$/.test(value)];
}).filter(d => d);

/** Answers to media queries for a window with this size. */
let asked = new Map, askedFor = '';
/** Whether a media query is right for this window: a light one with a mouse and motion. */
export const queryHolds = query => {
  const { innerWidth: width, innerHeight: height } = globalThis;
  if (askedFor !== width + 'x' + height) asked = new Map, askedFor = width + 'x' + height;
  if (!asked.has(query)) asked.set(query, split(query).some(part => {
    const isNever = /^(not all|print)$/.test(part), isNot = !isNever && /^not\b/.test(part);
    const all = [...part.matchAll(/\(\s*([\w-]+)\s*(?::\s*([^()]+))?\)/g)].every(([, name, text = '']) => {
      const value = text.trim(), number = parseFloat(value);
      return {
        'min-width': width >= number, 'max-width': width <= number, 'min-height': height >= number, 'max-height': height <= number,
        'prefers-color-scheme': value === 'light', 'prefers-reduced-motion': value === 'no-preference',
        hover: value !== 'none', 'any-hover': value !== 'none', pointer: value !== 'coarse', 'any-pointer': value !== 'coarse',
      }[name] ?? false;
    });
    return !isNever && all !== isNot;
  }));
  return asked.get(query);
};

const INLINE = /^(a|b|br|button|canvas|code|em|i|img|input|label|small|span|strong|sub|sup|svg|textarea)$/;
const INHERITED = ['visibility', 'direction', 'font-size', 'line-height', 'font-weight', 'font-family', 'color', 'white-space', 'letter-spacing', 'text-align', 'cursor'];
const USUAL = {
  opacity: '1', transform: 'none', scale: 'none', rotate: 'none', translate: 'none', filter: 'none', position: 'static', 'z-index': 'auto',
  'flex-direction': 'row', 'flex-wrap': 'nowrap', 'flex-grow': '0', 'row-gap': 'normal', 'column-gap': 'normal', 'grid-template-columns': 'none', 'grid-area': 'auto',
  overflow: 'visible', 'overflow-x': 'visible', 'overflow-y': 'visible', direction: 'ltr', visibility: 'visible',
  'font-size': '16px', 'line-height': 'normal', 'font-weight': '400', color: 'rgb(0, 0, 0)', 'background-color': 'rgba(0, 0, 0, 0)', 'background-image': 'none',
  'box-shadow': 'none', 'mix-blend-mode': 'normal', 'backdrop-filter': 'none', 'clip-path': 'none',
  'padding-top': '0px', 'padding-right': '0px', 'padding-bottom': '0px', 'padding-left': '0px',
};
const SIDES = ['top', 'right', 'bottom', 'left'];
/** The values of four sides, or of two axes. */
const four = value => { const [top, end = top, bottom = top, start = end] = value.split(/\s+/); return [top, end, bottom, start] };
const sides = name => value => four(value).map((v, i) => [name(SIDES[i]), v]), pair = (a, b) => value => { const [x, y = x] = value.split(/\s+/); return [[a, x], [b, y]] };
/** What stands for others. Everything goes from left to right. */
const SHORT = {
  overflow: value => [...pair('overflow-x', 'overflow-y')(value), ['overflow', value]],
  padding: sides(side => 'padding-' + side), margin: sides(side => 'margin-' + side), inset: sides(side => side), 'border-width': sides(side => `border-${side}-width`),
  gap: pair('row-gap', 'column-gap'), 'place-items': pair('align-items', 'justify-items'), 'place-self': pair('align-self', 'justify-self'),
  border: value => { const width = /(?:^|\s)([\d.]+)(?:px)?(?:\s|$)/.exec(value)?.[1] || 0; return SIDES.map(side => [`border-${side}-width`, width + 'px']) },
  flex: value => [['flex-grow', value === 'none' ? '0' : value === 'auto' ? '1' : value.split(/\s+/)[0]]],
  'flex-flow': value => value.split(/\s+/).map(v => [/wrap/.test(v) ? 'flex-wrap' : 'flex-direction', v]),
  font: value => { const found = /([\d.]+px)(?:\/([\d.]+(?:px)?))?/.exec(value); return found ? [['font-size', found[1]], ['line-height', found[2] || 'normal']] : [] },
  'grid-template': value => value.includes('/') ? [['grid-template-columns', value.slice(value.lastIndexOf('/') + 1).trim()]] : [],
};
for (const [name, to] of [['padding', side => 'padding-' + side], ['margin', side => 'margin-' + side], ['inset', side => side]]) {
  SHORT[name + '-inline'] = pair(to('left'), to('right')), SHORT[name + '-block'] = pair(to('top'), to('bottom'));
  const ends = [['inline-start', 'left'], ['inline-end', 'right'], ['block-start', 'top'], ['block-end', 'bottom']];
  for (const [end, side] of ends) SHORT[`${name}-${end}`] = value => [[to(side), value]];
}
/**
 * By element: `{ version, looks, up, style, flags, rules, values }`. The values stay the same object while nothing about them changes, so that those inside need nothing new
 * either.
 */
let known = new WeakMap, wide = 0, high = 0;
/** The values of an element by their names in CSS. Those for its size are what was written. */
export const valuesOf = el => {
  // Media queries have other answers in a window with another size.
  if (wide !== globalThis.innerWidth || high !== globalThis.innerHeight) wide = globalThis.innerWidth, high = globalThis.innerHeight, state.version++, state.looks++;
  let old = known.get(el);
  if (old?.version === state.version) return old.values;
  const up = el.parentElement && valuesOf(el.parentElement), style = el.ownStyle?.cssText || '', isSame = old && old.up === up && old.style === style;
  if (!isSame || old.looks !== state.looks) {
    const rules = old?.looks === state.looks ? old.rules : candidates(el).filter(({ steps, media }) => matching(el, steps) && media.every(queryHolds)), flags = flagsOf(el);
    if (isSame && old.flags === flags && old.rules.length === rules.length && old.rules.every((rule, i) => rule === rules[i])) old.looks = state.looks;
    else known.set(el, old = { version: 0, looks: state.looks, up, style, flags, rules, values: valuesNow(el, up, rules, style) });
  }
  old.version = state.version;
  return old.values;
};
/** Attributes that browsers have rules for. */
const flagsOf = el => (el.isOpen ? 1 : 0) | (el.hasAttribute('hidden') ? 2 : 0) | (el.hasAttribute('popover') ? 4 : 0);
const VAR = /var\(\s*(--[^\s,()]+)\s*(?:,((?:[^()]|\((?:[^()]|\([^()]*\))*\))*))?\)/g;
const valuesNow = (el, up, fitting, style) => {
  const out = Object.create(null), found = [...fitting.flatMap(rule => rule.declarations), ...readDeclarations(style)];
  if (up) for (const name in up) if (name.startsWith('--') || INHERITED.includes(name)) out[name] = up[name];
  const all = [...found.filter(d => !d[2]), ...found.filter(d => d[2])];
  const filled = (text, depth = 0) => depth > 20 ? text : text.replace(VAR, (_, name, usual = '') => filled(out[name] ?? usual.trim(), depth + 1));
  for (const [name, value] of all) if (name.startsWith('--') && value !== 'inherit') out[name] = value === 'initial' ? undefined : value;
  for (const [name, value] of all) {
    if (name.startsWith('--')) continue;
    for (const [part, text] of SHORT[name]?.(filled(value)) || [[name, filled(value)]]) out[part] = text === 'inherit' ? up?.[part] : text;
  }
  // What browsers have by themselves.
  if (/^(head|script|style|template|title|meta|link)$/.test(el.localName) || el.hasAttribute('popover') && !el.isOpen || el.hidden && !out.display) out.display = 'none';
  out.display ||= INLINE.test(el.localName) ? 'inline' : 'block';
  if (el.hasAttribute('popover')) out.position ||= 'fixed';
  return out;
};
export const usual = name => USUAL[name] ?? '';
export const isShown = (el, seen) => {
  if (!el.isConnected || seen && (valuesOf(el).visibility || 'visible') !== 'visible') return false;
  for (let n = el; n?.nodeType === 1; n = n.parentNode) if (valuesOf(n).display === 'none') return false;
  return true;
};
