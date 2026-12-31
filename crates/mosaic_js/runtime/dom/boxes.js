// About where things are in the small DOM. There are no fonts and nothing is laid out exactly: a letter is 8 px wide, and rows, columns, boxes and grids place their
// children with gaps, padding, alignment and shares. That is enough to know what is above, beside or inside of something, which part of a list can be
// seen, and about how large something is. Tests that ask for exact places need a browser.
import { state } from './nodes.js';
import { valuesOf } from './styles.js';

const LETTER = 8, LINE = 20;
/** Boxes by element: `{ x, y, w, h }` in the page, as if nothing were scrolled, and `inside`, the size of what is in it. */
let boxes = new Map, widths = new Map, leasts = new Map, version = -1, size = '';
export const boxOf = el => {
  const { innerWidth: width, innerHeight: height } = globalThis;
  if (version !== state.version || size !== width + 'x' + height) {
    version = state.version, size = width + 'x' + height, boxes = new Map, widths = new Map, leasts = new Map;
    const { body, documentElement } = state.window.document;
    boxes.set(documentElement, { x: 0, y: 0, w: width, h: height, inside: [width, height] });
    place(body, 0, 0, width, height);
    turnAround(documentElement, 0);
  }
  return boxes.get(el) || { x: 0, y: 0, w: 0, h: 0, inside: [0, 0] };
};

/** Everything was placed from left to right. What is in an element that goes from right to left is on its other side. `was`: where the element was before. */
const turnAround = (el, was) => {
  const own = boxes.get(el), isTurned = el.closest('[dir]')?.dir === 'rtl';
  for (const c of el.children) {
    const box = boxes.get(c);
    if (!box) continue;
    const { x } = box, v = valuesOf(c);
    if (v.position !== 'fixed') box.x = own.x + (isTurned && !v.left ? own.w - (x - was) - box.w : x - was);
    turnAround(c, x);
  }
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
  if (unit === '%') return whole === undefined ? undefined : whole * value / 100;
  return unit || value === 0 ? value : undefined;
};
const SIDES = ['left', 'top', 'right', 'bottom'], padded = new WeakMap;
/** Padding and border. */
const pads = v => {
  if (!padded.has(v)) padded.set(v, SIDES.map(side => (px(v['padding-' + side]) || 0) + (px(v[`border-${side}-width`]) || 0)));
  return padded.get(v);
};
const limited = (value, low, high) => Math.max(low ?? 0, Math.min(high ?? Infinity, value));
const sum = list => list.reduce((a, b) => a + b, 0);
const isOut = v => v.position === 'absolute' || v.position === 'fixed', isFlex = v => /flex$/.test(v.display);
const isRow = v => isFlex(v) && !(v['flex-direction'] || 'row').startsWith('column');
const isText = el => /^(p|h\d|span|input|textarea|label)$/.test(el.localName) || !el.children.length && !!el.textContent;
const grows = v => parseFloat(v['flex-grow']) || 0;
/** How a child lies in its parent, across a row or a column, or in its cell. */
const across = (own, v) => own['align-self'] || v['align-items'] || 'stretch', along = (own, v) => own['justify-self'] || v['justify-items'] || 'stretch';

const textSize = (el, width) => {
  const text = el.localName === 'input' ? 'x' : el.localName === 'textarea' ? el.value || 'x' : el.textContent;
  if (!text) return [0, LINE];
  const given = parseFloat(valuesOf(el)['line-height']), line = given >= 5 ? given : LINE;
  const lines = text.split('\n').map(l => l.length), fits = Math.max(1, Math.floor(width / LETTER));
  return [Math.min(width, Math.max(...lines) * LETTER), line * sum(lines.map(count => Math.max(1, Math.ceil(count / fits))))];
};
/** How wide something is that nobody makes wider or narrower, or with `isLeast`, how wide it has to be at least so that nothing comes out of it. */
const ownWidth = (el, isLeast) => {
  const known = isLeast ? leasts : widths;
  if (!known.has(el)) known.set(el, widthNow(el, isLeast));
  return known.get(el);
};
const widthNow = (el, isLeast) => {
  const v = valuesOf(el), given = px(v.width), [left, , right] = pads(v), low = px(v['min-width']);
  if (v.display === 'none') return 0;
  if (given !== undefined) return limited(given, low);
  if (isLeast && !/^(visible)?$/.test(v['overflow-x'] || '')) return low ?? 0;
  const parts = !isText(el) ? el.children.filter(c => !isOut(valuesOf(c))).map(c => ownWidth(c, isLeast))
    : [isLeast ? LETTER * Math.max(...el.textContent.split(/\s/).map(word => word.length)) : textSize(el, Infinity)[0]];
  // A `layout` says so how wide it wants to be, and at least has to be.
  const said = !parts.length && /^minmax\(([\d.]+)px,\s*([\d.]+)px\)$/.exec(v['grid-template-columns']);
  if (said) parts.push(+said[isLeast ? 1 : 2]);
  const inside = isRow(v) ? sum(parts) + (px(v['column-gap']) || 0) * Math.max(parts.length - 1, 0) : Math.max(0, ...parts);
  return limited(inside + left + right, low, px(v['max-width']));
};

/** Where something begins that needs `used` of `room`. */
const start = (how, room, used) => {
  if (!how || room === undefined) return 0;
  const left = Math.max(0, room - used);
  return /center/.test(how) ? left / 2 : /end/.test(how) ? left : 0;
};
/** Moves something that has its place already, with all that is in it. */
const shift = (el, x, y) => {
  if (!x && !y) return;
  for (const n of [el, ...el.querySelectorAll('*')]) {
    const box = boxes.get(n);
    if (box) box.x += x, box.y += y;
  }
};
/** Gives something its place. `width` is what there is, and `height` what it has to have, if that is known. */
const place = (el, x, y, width, height) => {
  const v = valuesOf(el);
  if (v.display === 'none') return { w: 0, h: 0 };
  const w = limited(px(v.width, width) ?? width, px(v['min-width'], width), px(v['max-width'], width)), whole = px(v.height, height) ?? height;
  const [left, top, right, bottom] = pads(v), own = { x, y, w, h: 0, inside: [0, 0] };
  const inner = Math.max(0, w - left - right), room = whole === undefined ? undefined : Math.max(0, whole - top - bottom);
  boxes.set(el, own);
  let used;
  if (isText(el)) used = textSize(el, inner);
  else {
    const all = el.children.map(c => [c, valuesOf(c)]).filter(([, v]) => v.display !== 'none'), how = isRow(v) ? inRow : v.display === 'grid' ? inGrid : inColumn;
    used = how(all.filter(([, v]) => !isOut(v)), v, x + left, y + top, inner, room);
    for (const [c, v] of all) if (isOut(v)) v.position === 'fixed' ? outside(c, v, 0, 0, innerWidth, innerHeight) : outside(c, v, x, y, w, whole ?? used[1] + top + bottom);
  }
  own.h = limited(whole ?? used[1] + top + bottom, px(v['min-height'], height), px(v['max-height'], height));
  own.inside = [used[0] + left + right, used[1] + top + bottom];
  // A `Span` is somewhere in its text.
  if (isText(el)) el.querySelectorAll('*').forEach(n => boxes.set(n, { ...own }));
  if (v.translate && v.translate !== 'none') {
    const [right, down] = v.translate.split(/\s+/);
    shift(el, px(right, own.w) || 0, px(down, own.h) || 0);
  }
  return own;
};
/** What has its place by its distance from sides of the window, or of what it is in. */
const outside = (el, v, x, y, width, height) => {
  const [left, top, right, bottom] = SIDES.map((side, i) => px(v[side], i % 2 ? height : width));
  const w = /^m(ax|in)-content$/.test(v.width) ? ownWidth(el, v.width === 'min-content')
    : left !== undefined && right !== undefined ? width - left - right : Math.min(width, px(v.width, width) ?? ownWidth(el));
  const box = place(el, x, y, w, top !== undefined && bottom !== undefined ? height - top - bottom : undefined);
  shift(el, left ?? (right === undefined ? 0 : width - right - box.w), top ?? (bottom === undefined ? 0 : height - bottom - box.h));
};

// These give how much of the width and the height is used. `flow` has children with their styles.

/** How wide the children of a row are. Those that grow share what is left, and get at least what they need. */
const widthsIn = (flow, width, gap) => {
  const own = new Map, growing = new Set(flow.filter(([, v]) => grows(v)));
  for (const [c, v] of flow) if (!grows(v)) own.set(c, px(v.width, width) ?? Math.min(width, ownWidth(c)));
  while (growing.size) {
    const left = Math.max(0, width - gap * (flow.length - 1) - sum([...own.values()])), parts = sum([...growing].map(([, v]) => grows(v)));
    const short = [...growing].filter(([c, v]) => (px(v['min-width'], width) ?? ownWidth(c, true)) > left * grows(v) / parts);
    for (const one of short.length ? short : growing) {
      const [c, v] = one;
      own.set(c, short.length ? px(v['min-width'], width) ?? ownWidth(c, true) : left * grows(v) / parts);
      growing.delete(one);
    }
  }
  return own;
};
const inRow = (flow, v, x, y, width, height) => {
  const gap = px(v['column-gap']) || 0, wraps = v['flex-wrap'] === 'wrap', own = widthsIn(flow, width, gap);
  let at = x, line = y, high = 0, widest = 0;
  for (const [c, v2] of v['flex-direction'] === 'row-reverse' ? flow.toReversed() : flow) {
    const w = own.get(c);
    if (wraps && at > x && at + w > x + width) line += high + gap, at = x, high = 0;
    const box = place(c, at, line, w, across(v2, v) === 'stretch' && !wraps ? height : undefined);
    at += box.w + gap, high = Math.max(high, box.h), widest = Math.max(widest, at - gap - x);
  }
  if (!wraps) for (const [c, own] of flow) shift(c, start(v['justify-content'], width, widest), start(across(own, v), Math.max(high, height || 0), boxes.get(c).h));
  return [widest, line + high - y];
};
const inColumn = (flow, v, x, y, width, height) => {
  const isPlain = !isFlex(v), gap = isPlain ? 0 : px(v['row-gap']) || 0, parts = height === undefined ? 0 : sum(flow.map(([, v]) => grows(v)));
  const run = heights => {
    let at = y, widest = 0;
    flow.forEach(([c, own], i) => {
      const how = across(own, v), isWide = isPlain || !own.width && how === 'stretch', w = isWide ? width : px(own.width, width) ?? Math.min(width, ownWidth(c));
      // A long list leaves room this way for the rows that it doesn't make.
      at += px(own['margin-top']) || 0;
      const box = place(c, x, at, w, heights?.[i] ?? px(own.height, height));
      if (!isPlain) shift(c, start(how, width, box.w), 0);
      at += box.h + gap, widest = Math.max(widest, box.w);
    });
    return [widest, flow.length ? at - gap - y : 0];
  };
  const used = run();
  if (parts) {
    const left = Math.max(0, height - used[1] + sum(flow.map(([c, v]) => grows(v) ? boxes.get(c).h : 0)));
    return run(flow.map(([, v]) => grows(v) ? left * grows(v) / parts : undefined));
  }
  if (!isPlain) for (const [c] of flow) shift(c, 0, start(v['justify-content'], height, used[1]));
  return used;
};
/** Where the columns of a grid begin, and how wide each is. */
const columnsOf = (v, x, width, gap) => {
  const text = v['grid-template-columns'] || 'none', repeated = /repeat\(\s*(\d+|auto-fi[lt])\s*,\s*(?:minmax\(\s*(?:min\(\s*)?)?([\d.]+px)?/.exec(text);
  const least = parseFloat(repeated?.[2]) || width, count = repeated && (+repeated[1] || Math.max(1, Math.floor((width + gap) / (least + gap))));
  const tracks = count ? Array(count).fill('1fr') : text === 'none' ? ['1fr'] : text.match(/(?:[^\s()]|\([^()]*\))+/g);
  // What a track needs isn't known here, so all without a size share the rest.
  const fixed = tracks.map(t => px(t, width)), shares = tracks.map((t, i) => fixed[i] === undefined ? parseFloat(/([\d.]+)fr/.exec(t)?.[1]) || 1 : 0);
  const left = Math.max(0, width - gap * (tracks.length - 1) - sum(fixed.map(w => w || 0)));
  return tracks.map((_, i) => {
    const w = fixed[i] ?? left * shares[i] / sum(shares), at = x;
    x += w + gap;
    return [at, w];
  });
};
const inGrid = (flow, v, x, y, width, height) => {
  // The children of a `Box` have the same cell.
  const isBox = flow.length < 2 || flow.every(([, v]) => /^1\s*\/\s*1/.test(v['grid-area'] || ''));
  const columns = isBox ? [[x, width]] : columnsOf(v, x, width, px(v['column-gap']) || 0);
  // A `layout` says so how high it is, and its children aren't in the flow.
  const given = isBox ? px(v['grid-template-rows']) : undefined;
  let at = y, high = 0;
  flow.forEach(([c, own], i) => {
    const [left, w] = columns[i % columns.length], isHigh = isBox && /^(stretch|normal)$/.test(across(own, v));
    if (!isBox && i && i % columns.length === 0) at += high + (px(v['row-gap']) || 0), high = 0;
    const box = place(c, left, at, along(own, v) === 'stretch' ? w : Math.min(w, px(own.width, w) ?? ownWidth(c)), isHigh ? height : undefined);
    shift(c, start(along(own, v), w, box.w), 0);
    high = Math.max(high, box.h);
  });
  if (isBox) for (const [c, own] of flow) shift(c, 0, start(across(own, v), Math.max(high, height || 0), boxes.get(c).h));
  return [flow.length ? width : 0, given ?? at + high - y];
};
