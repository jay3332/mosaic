// Where things are in the small DOM. There are no fonts and nothing is laid out exactly: a letter is 8 px wide, a line 20 px high, and children are one below the
// other, beside each other or on top of each other, as their parent places them. That is enough to know what is above, beside or in front of something, which part of a
// list can be seen, and about how large something is. Tests that ask for exact places need a browser.
import { state } from './nodes.js';
import { valuesOf } from './styles.js';

const LETTER = 8, LINE = 20;
/** Boxes by element: `{ x, y, w, h }` from the corner of the page, without scrolling, and `inside`, the size of what is in it. */
let boxes = new Map, version = -1, size = '';
export const boxOf = el => {
  const { innerWidth: width, innerHeight: height } = globalThis;
  if (version !== state.version || size !== width + 'x' + height) {
    version = state.version, size = width + 'x' + height, boxes = new Map;
    const { body, documentElement } = state.window.document;
    boxes.set(documentElement, { x: 0, y: 0, w: width, h: height, inside: [width, height] });
    place(body, 0, 0, width, height);
  }
  return boxes.get(el) || { x: 0, y: 0, w: 0, h: 0, inside: [0, 0] };
};

const read = new Map;
/** A length in px, `undefined` if it depends on something else. */
const px = (text, whole) => {
  if (!text) return undefined;
  if (!read.has(text)) {
    const found = /^(-?[\d.]+)(px|%)?$/.exec(text);
    read.set(text, found ? [+found[1], found[2]] : null);
  }
  const [value, unit] = read.get(text) || [];
  return unit === '%' ? whole === undefined ? undefined : whole * value / 100 : unit || value === 0 ? value : undefined;
};
const limited = (value, low, high) => Math.max(low ?? 0, Math.min(high ?? Infinity, value));
const isOut = v => v.position === 'absolute' || v.position === 'fixed', TEXTS = /^(p|h\d|span|input|textarea|label)$/;
const isText = el => TEXTS.test(el.localName) || !el.children.length && !!el.textContent;
const textSize = (el, width) => {
  const text = el.localName === 'input' ? 'x' : el.localName === 'textarea' ? el.value || 'x' : el.textContent, fits = Math.max(1, Math.floor(width / LETTER));
  if (!text) return [0, LINE];
  const line = parseFloat(valuesOf(el)['line-height']) || LINE, height = line < 5 ? LINE : line, lines = text.split('\n');
  return [Math.min(width, Math.max(...lines.map(l => l.length)) * LETTER), height * lines.reduce((sum, l) => sum + Math.max(1, Math.ceil(l.length / fits)), 0)];
};
const padded = new WeakMap;
/** Padding and border. */
const pads = v => {
  if (!padded.has(v)) padded.set(v, ['left', 'top', 'right', 'bottom'].map(side => (px(v['padding-' + side]) || 0) + (px(v[`border-${side}-width`]) || 0)));
  return padded.get(v);
};
/** Where something begins that needs `used` of `room`. */
const start = (how, room, used) => room === undefined || !how ? 0 : /center/.test(how) ? Math.max(0, room - used) / 2 : /end/.test(how) ? Math.max(0, room - used) : 0;
/** Moves something that has its place already, with all that is in it. */
const shift = (el, x, y) => {
  if (!x && !y) return;
  for (const n of [el, ...el.querySelectorAll('*')]) {
    const box = boxes.get(n);
    if (box) box.x += x, box.y += y;
  }
};

/** How wide something is that nobody makes wider or narrower. */
const ownWidth = el => {
  const v = valuesOf(el), given = px(v.width) ?? (v.display === 'none' || isOut(v) ? 0 : undefined), [left, , right] = pads(v);
  if (given !== undefined) return given;
  const parts = isText(el) ? [textSize(el, Infinity)[0]] : el.children.filter(c => !isOut(valuesOf(c))).map(ownWidth), gap = px(v['column-gap']) || 0;
  const inside = isRow(v) ? parts.reduce((a, b) => a + b, 0) + gap * Math.max(parts.length - 1, 0) : Math.max(0, ...parts);
  return limited(inside + left + right, px(v['min-width']), px(v['max-width']));
};
const isRow = v => /flex$/.test(v.display) && !(v['flex-direction'] || 'row').startsWith('column');
/** Where the columns of a grid begin, and how wide each is. */
const columnsOf = (v, x, width, gap) => {
  const text = v['grid-template-columns'] || '', repeated = /repeat\(\s*(\d+|auto-fi[lt])\s*,\s*(?:minmax\(\s*(?:min\(\s*)?)?([\d.]+px)?/.exec(text), least = parseFloat(repeated?.[2]) || width;
  const tracks = repeated ? Array(+repeated[1] || Math.max(1, Math.floor((width + gap) / (least + gap)))).fill('1fr') : text === 'none' ? ['1fr'] : text.match(/(?:[^\s()]|\([^()]*\))+/g) || ['1fr'];
  // What a track needs isn't known here, so all without a size share the rest.
  const fixed = tracks.map(t => px(t, width)), part = (t, i) => fixed[i] === undefined ? parseFloat(/([\d.]+)fr/.exec(t)?.[1]) || 1 : 0, parts = tracks.reduce((sum, t, i) => sum + part(t, i), 0);
  const left = Math.max(0, width - gap * (tracks.length - 1) - fixed.reduce((sum, w) => sum + (w || 0), 0));
  return tracks.map((t, i) => {
    const w = fixed[i] ?? left * part(t, i) / parts, at = x;
    x += w + gap;
    return [at, w];
  });
};

/** Gives something its place. `width` is what there is, and `height` what it has to have, if that is known. */
const place = (el, x, y, width, height) => {
  const v = valuesOf(el);
  if (v.display === 'none') return { w: 0, h: 0 };
  const w = limited(px(v.width, width) ?? width, px(v['min-width'], width), px(v['max-width'], width)), [left, top, right, bottom] = pads(v), whole = px(v.height, height) ?? height;
  const own = { x, y, w, h: 0, inside: [0, 0] }, inner = Math.max(0, w - left - right), room = whole === undefined ? undefined : Math.max(0, whole - top - bottom);
  boxes.set(el, own);
  let used = [0, 0];
  if (isText(el)) {
    used = textSize(el, inner);
  } else {
    const all = el.children.map(c => [c, valuesOf(c)]).filter(([, v]) => v.display !== 'none'), flow = all.filter(([, v]) => !isOut(v)), x0 = x + left, y0 = y + top;
    used = (isRow(v) ? inRow : v.display === 'grid' ? inGrid : inColumn)(flow, v, x0, y0, inner, room);
    all.filter(([, v]) => isOut(v)).forEach(([c, own]) => {
      const isFixed = own.position === 'fixed', wide = isFixed ? innerWidth : w, high = isFixed ? innerHeight : whole ?? used[1] + top + bottom, sides = ['left', 'top', 'right', 'bottom'].map((side, i) => px(own[side], i % 2 ? high : wide));
      const [a, b, c2, d] = sides, width = a !== undefined && c2 !== undefined ? wide - a - c2 : Math.min(wide, px(own.width, wide) ?? ownWidth(c)), box = place(c, 0, 0, width, b !== undefined && d !== undefined ? high - b - d : undefined);
      shift(c, (isFixed ? 0 : x) + (a ?? (c2 === undefined ? 0 : wide - c2 - box.w)), (isFixed ? 0 : y) + (b ?? (d === undefined ? 0 : high - d - box.h)));
    });
  }
  own.h = limited(whole ?? used[1] + top + bottom, px(v['min-height'], height), px(v['max-height'], height));
  own.inside = [used[0] + left + right, used[1] + top + bottom];
  // A `Span` is somewhere in its text.
  if (isText(el)) el.querySelectorAll('*').forEach(n => boxes.set(n, { ...own }));
  return own;
};
const grows = v => parseFloat(v['flex-grow']) || 0;
const inRow = (flow, v, x, y, width, height) => {
  const gap = px(v['column-gap']) || 0, own = flow.map(([c, v]) => px(v.width, width) ?? Math.min(width, ownWidth(c))), parts = flow.reduce((sum, [, v]) => sum + grows(v), 0);
  const left = Math.max(0, width - own.reduce((a, b) => a + b, 0) - gap * Math.max(flow.length - 1, 0)), wraps = v['flex-wrap'] === 'wrap', isReversed = v['flex-direction'] === 'row-reverse';
  let at = x, line = y, high = 0, widest = 0;
  (isReversed ? [...flow].reverse() : flow).forEach(([c, v]) => {
    const w = own[flow.findIndex(f => f[0] === c)] + (parts && !wraps ? left * grows(v) / parts : 0);
    if (wraps && at > x && at + w > x + width) line += high + gap, at = x, high = 0;
    const box = place(c, at, line, w, v['align-self'] === 'stretch' && !wraps ? height : undefined);
    at += box.w + gap, high = Math.max(high, box.h), widest = Math.max(widest, at - gap - x);
  });
  if (!wraps) flow.forEach(([c, own]) => shift(c, start(v['justify-content'], width, widest), start(own['align-self'] || v['align-items'], Math.max(high, height || 0), boxes.get(c).h)));
  return [widest, line + high - y];
};
const inColumn = (flow, v, x, y, width, height) => {
  const gap = /flex$/.test(v.display) ? px(v['row-gap']) || 0 : 0, parts = height === undefined ? 0 : flow.reduce((sum, [, v]) => sum + grows(v), 0), isPlain = !/flex$/.test(v.display);
  const run = heights => {
    let at = y, widest = 0;
    flow.forEach(([c, own], i) => {
      const how = own['align-self'] || v['align-items'] || 'stretch', isWide = isPlain || !own.width && how === 'stretch', box = place(c, x, at, isWide ? width : px(own.width, width) ?? Math.min(width, ownWidth(c)), heights?.[i] ?? px(own.height, height));
      if (!isPlain) shift(c, start(how, width, box.w), 0);
      at += box.h + gap, widest = Math.max(widest, box.w);
    });
    return [widest, Math.max(0, at - (flow.length ? gap : 0) - y)];
  };
  const used = run();
  if (!parts) {
    const by = isPlain ? 0 : start(v['justify-content'], height, used[1]);
    flow.forEach(([c]) => shift(c, 0, by));
    return used;
  }
  const left = Math.max(0, height - used[1] + flow.reduce((sum, [c, v]) => sum + (grows(v) ? boxes.get(c)?.h || 0 : 0), 0));
  return run(flow.map(([, v]) => grows(v) ? left * grows(v) / parts : undefined));
};
const inGrid = (flow, v, x, y, width, height) => {
  const gap = [px(v['column-gap']) || 0, px(v['row-gap']) || 0], isStack = flow.every(([, v]) => /^1\s*\/\s*1/.test(v['grid-area'] || '')) || flow.length < 2, columns = isStack ? [[x, width]] : columnsOf(v, x, width, gap[0]);
  let at = y, high = 0, end = y;
  flow.forEach(([c, own], i) => {
    if (!isStack && i && i % columns.length === 0) at += high + gap[1], high = 0;
    const [left, w] = columns[isStack ? 0 : i % columns.length], isWide = (own['justify-self'] || v['justify-items'] || 'stretch') === 'stretch', isHigh = /^(stretch|normal)$/.test(own['align-self'] || v['align-items'] || 'stretch');
    const box = place(c, left, at, isWide ? w : Math.min(w, px(own.width, w) ?? ownWidth(c)), isStack && isHigh ? height : undefined);
    shift(c, start(own['justify-self'] || v['justify-items'], w, box.w), 0);
    high = Math.max(high, box.h), end = Math.max(end, at + high);
  });
  if (isStack) flow.forEach(([c, own]) => shift(c, 0, start(own['align-self'] || v['align-items'], Math.max(high, height || 0), boxes.get(c).h)));
  return [flow.length ? width : 0, end - y];
};
