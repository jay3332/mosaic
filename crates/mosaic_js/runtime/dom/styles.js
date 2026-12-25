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
  if (!tried.has(key)) tried.set(key, ['', el.localName, '#' + el.getAttribute('id'), ...new Set(el.classes.map(name => '.' + name))].flatMap(key => index.get(key) || []).sort((a, b) => a.at - b.at));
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
        'min-width': width >= number, 'max-width': width <= number, 'min-height': height >= number, 'max-height': height <= number, 'prefers-color-scheme': value === 'light',
        'prefers-reduced-motion': value === 'no-preference', hover: value !== 'none', 'any-hover': value !== 'none', pointer: value !== 'coarse', 'any-pointer': value !== 'coarse',
      }[name] ?? false;
    });
    return !isNever && all !== isNot;
  }));
  return asked.get(query);
};

const INLINE = /^(a|b|br|button|canvas|code|em|i|img|input|label|small|span|strong|sub|sup|svg|textarea)$/;
const INHERITED = ['visibility', 'direction', 'font-size', 'line-height', 'font-weight', 'font-family', 'color', 'white-space', 'letter-spacing', 'text-align', 'cursor'];
const USUAL = {
  opacity: '1', transform: 'none', scale: 'none', rotate: 'none', translate: 'none', filter: 'none', position: 'static', 'z-index': 'auto', 'flex-direction': 'row', 'flex-wrap': 'nowrap', 'flex-grow': '0',
  'overflow-x': 'visible', 'overflow-y': 'visible', overflow: 'visible', 'row-gap': 'normal', 'column-gap': 'normal', direction: 'ltr', visibility: 'visible', 'font-size': '16px', 'line-height': 'normal',
  'background-color': 'rgba(0, 0, 0, 0)', 'background-image': 'none', 'box-shadow': 'none', 'mix-blend-mode': 'normal', 'backdrop-filter': 'none', 'clip-path': 'none', 'font-weight': '400', color: 'rgb(0, 0, 0)',
  'padding-top': '0px', 'padding-right': '0px', 'padding-bottom': '0px', 'padding-left': '0px', 'grid-template-columns': 'none', 'grid-area': 'auto',
};
const SIDES = ['top', 'right', 'bottom', 'left'], four = value => { const [top, end = top, bottom = top, start = end] = value.split(/\s+/); return [top, end, bottom, start] };
const SHORT = {
  overflow: value => { const [x, y = x] = value.split(/\s+/); return [['overflow-x', x], ['overflow-y', y], ['overflow', value]] },
  padding: value => four(value).map((v, i) => ['padding-' + SIDES[i], v]),
  'padding-inline': value => { const [a, b = a] = value.split(/\s+/); return [['padding-left', a], ['padding-right', b]] },
  'padding-block': value => { const [a, b = a] = value.split(/\s+/); return [['padding-top', a], ['padding-bottom', b]] },
  'padding-inline-start': value => [['padding-left', value]], 'padding-inline-end': value => [['padding-right', value]],
  'padding-block-start': value => [['padding-top', value]], 'padding-block-end': value => [['padding-bottom', value]],
  gap: value => { const [a, b = a] = value.split(/\s+/); return [['row-gap', a], ['column-gap', b]] },
  flex: value => [['flex-grow', value === 'none' ? '0' : value === 'auto' ? '1' : value.split(/\s+/)[0]]],
  'flex-flow': value => value.split(/\s+/).map(v => [/wrap/.test(v) ? 'flex-wrap' : 'flex-direction', v]),
  font: value => { const found = /([\d.]+px)(?:\/([\d.]+(?:px)?))?/.exec(value); return found ? [['font-size', found[1]], ['line-height', found[2] || 'normal']] : [] },
  border: value => { const found = /(?:^|\s)([\d.]+)(?:px)?(?:\s|$)/.exec(value); return SIDES.map(side => [`border-${side}-width`, found ? found[1] + 'px' : '0px']) },
  'border-width': value => four(value).map((v, i) => [`border-${SIDES[i]}-width`, v]),
  margin: value => four(value).map((v, i) => ['margin-' + SIDES[i], v]),
  inset: value => four(value).map((v, i) => [SIDES[i], v]),
  'margin-inline-start': value => [['margin-left', value]], 'margin-inline-end': value => [['margin-right', value]], 'margin-block-start': value => [['margin-top', value]], 'margin-block-end': value => [['margin-bottom', value]],
  'inset-inline-start': value => [['left', value]], 'inset-inline-end': value => [['right', value]], 'inset-block-start': value => [['top', value]], 'inset-block-end': value => [['bottom', value]],
  'place-items': value => { const [a, b = a] = value.split(/\s+/); return [['align-items', a], ['justify-items', b]] },
  'place-self': value => { const [a, b = a] = value.split(/\s+/); return [['align-self', a], ['justify-self', b]] },
  'grid-template': value => value.includes('/') ? [['grid-template-columns', value.slice(value.lastIndexOf('/') + 1).trim()]] : [],
};
/** By element: `{ looks, up, rules, style, values }`. The values stay the same object while the same rules fit, so that those inside need nothing new either. */
let known = new WeakMap;
/** The values of an element by their names in CSS. Those for its size are what was written. */
export const valuesOf = el => {
  let old = known.get(el);
  if (old?.looks === state.looks) return old.values;
  const up = el.parentElement && valuesOf(el.parentElement), style = el.ownStyle?.cssText || '';
  const fitting = candidates(el).filter(({ steps, media }) => matching(el, steps) && media.every(queryHolds)), same = old && old.up === up && old.style === style && old.flags === flagsOf(el)
    && old.rules.length === fitting.length && old.rules.every((rule, i) => rule === fitting[i]);
  if (!same) known.set(el, old = { up, style, rules: fitting, flags: flagsOf(el), values: valuesNow(el, up, fitting, style) });
  old.looks = state.looks;
  return old.values;
};
const flagsOf = el => (el.isOpen ? 1 : 0) | (el.hasAttribute('hidden') ? 2 : 0) | (el.hasAttribute('popover') ? 4 : 0);
const valuesNow = (el, up, fitting, style) => {
  const out = Object.create(null), found = [...fitting.flatMap(rule => rule.declarations), ...readDeclarations(style)];
  if (up) for (const name in up) if (name.startsWith('--') || INHERITED.includes(name)) out[name] = up[name];
  const all = [...found.filter(d => !d[2]), ...found.filter(d => d[2])], filled = (text, depth = 0) => depth > 20 ? text : text.replace(/var\(\s*(--[^\s,()]+)\s*(?:,((?:[^()]|\((?:[^()]|\([^()]*\))*\))*))?\)/g,
    (_, name, usual = '') => filled(out[name] ?? usual.trim(), depth + 1));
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
