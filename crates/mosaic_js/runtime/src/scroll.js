// `Scroll`, sizes, and lists that only make what is near the visible part.
import { inOrder, kill, turn, turnInFrame, now } from './tree.js';
import { eachKeyed, removeNodes } from './block.js';
import { canScroll, chain, isHere, isMirrored, nearest, press } from './event.js';
import { frontLayer } from './layer.js';
import { elementsOf, entering, lessMotion, seen } from './motion.js';

/** The std's `ScrollPosition` */
export const scrollPosition = el => ({
  $offset: { $x: Math.abs(el.scrollLeft), $y: el.scrollTop },
  $viewport: { $width: el.clientWidth, $height: el.clientHeight },
  $content: { $width: el.scrollWidth, $height: el.scrollHeight },
});
export const onScroll = (el, f) => el.addEventListener('scroll', () => turn(f, scrollPosition(el)), { passive: true });
/** `stick_to_end`. `el` is the element that scrolls. Gives a function that says whether it does so, for a value that changes. */
export const stickToEnd = (el, sticks = true) => {
  let end = true;
  // How far it can go, along the axes that it has.
  const far = () => [el.classList.contains('Sy') ? 0 : el.scrollWidth - el.clientWidth, el.classList.contains('Sx') ? 0 : el.scrollHeight - el.clientHeight];
  // Tests don't wait for the browser to tell about sizes.
  const follow = el._follow = () => {
    if (!end || !sticks) return;
    const [x, y] = far();
    el.scrollTo(isMirrored(el) ? -x : x, y);
  };
  el.addEventListener('scroll', () => {
    const [x, y] = far();
    end = Math.abs(el.scrollLeft) >= x - 1 && el.scrollTop >= y - 1;
  }, { passive: true });
  const sizes = new ResizeObserver(follow), each = (nodes, how) => nodes.forEach(n => { if (n.nodeType === 1) sizes[how](n) });
  each([el, ...el.children], 'observe');
  // Where the content scrolls itself, any of its children can grow, and there can be new ones.
  new MutationObserver(list => list.forEach(r => (each(r.removedNodes, 'unobserve'), each(r.addedNodes, 'observe')))).observe(el, { childList: true });
  return is => {
    sticks = is;
    follow();
  };
};

/** What a mouse button or a finger went down on last. */
export const pressed = { _on: undefined };
export const onPressed = e => { pressed._on = e.target };
/** How far a key moves an element that scrolls, or nothing if it doesn't or can't. Something that only goes sideways does so by pages, too. */
export const stepOf = (el, key, shift) => {
  const sideways = el.classList.contains('Sx'), view = sideways ? el.clientWidth : el.clientHeight, arrow = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].indexOf(key),
    // A little of what was seen before stays.
    page = Math.max(view - 40, view / 2);
  let by = arrow < 0 ? { PageUp: -page, PageDown: page, ' ': shift ? -page : page, Home: -1e9, End: 1e9 }[key] : arrow % 2 ? 40 : -40;
  const x = arrow < 0 ? sideways : arrow > 1;
  if (arrow < 0 && x && isMirrored(el)) by = -by;
  if (by && /\bS[xy]\b/.test(el.className) && canScroll(el, x ? by : 0, x ? 0 : by)) return x ? { left: by } : { top: by };
};
/**
 * What a key scrolls that nobody has used, as `[element, step, whether browsers do it]`: the innermost around the view with the focus that can still move this
 * way, or else the first one inside. Without a focus, the view that was pressed last takes its place, and then the layer in front or the window.
 */
export const scrollFor = (key, shift) => {
  const at = document.activeElement || document.body, name = at.localName;
  // There it moves the caret, chooses something or clicks.
  if (name === 'textarea' || at.isContentEditable || /^(input|select)$/.test(name) && !/^Page/.test(key) || name === 'button' && key === ' ') return;
  const layerOf = el => nearest(el, n => n._layer) || null, has = at !== document.body && !at._layer;
  let front = document.body;
  front = frontLayer() || front;                                                    //?LAYER
  const on = has ? at : pressed._on?.isConnected && layerOf(pressed._on) === layerOf(front) ? pressed._on : null;
  for (const el of chain(on)) {
    const step = stepOf(el, key, shift);
    if (step) return [el, step, /^Arrow/.test(key) || !!step.top];
  }
  const from = has ? at : front;
  for (const el of from.querySelectorAll('.Sy,.Sx')) {
    const step = layerOf(el) === layerOf(from) && isHere(el) && stepOf(el, key, shift);
    if (step && el.checkVisibility({ visibilityProperty: true })) return [el, step, false];
  }
};
/** `keydown`, after everything else that listens to it. Browsers only scroll what is around the focus or was pressed last, and sideways only by arrows. */
export const onScrollKey = e => {
  // Tests of programs scroll by themselves.
  if (e.defaultPrevented || e.isComposing || e.ctrlKey || e.metaKey || e.altKey || !e.isTrusted) return;
  const [el, step, byBrowser] = scrollFor(e.key, e.shiftKey) || [];
  if (!el || byBrowser) return;
  e.preventDefault();
  el.scrollBy({ ...step, behavior: e.repeat || lessMotion() ? 'instant' : 'smooth' });
};

/** The size of an element's box, without transforms. */
export const sizeOf = el => {
  const { width, height } = getComputedStyle(el);
  return [parseFloat(width) || 0, parseFloat(height) || 0];
};
export const observed = { _sizes: undefined, _of: new WeakMap };
/** Tells about new sizes of elements that somebody watches. Without one there is no turn. */
export const checkSizes = els => {
  const found = els.flatMap(el => observed._of.get(el)).filter(c => c[3]());
  if (found.length) turnInFrame(() => found.sort((a, b) => a[0] - b[0] || inOrder(a[2], b[2])).forEach(c => c[1]()));
};
/**
/**
 * Runs `f(width, height)` for the first size of an element of `o`, which is before `mount`, and when it has changed. `sides` tells what counts: 1 is the width,
 * 2 the height, 3 both, for an instance that uses `self.width` or `self.height`, which are cells that `f` sets. Without it, it is for `resize`, which comes after
 * those and hears of both. After its first size, `f` hears of at most one other in a turn, and of the rest in the next frame. If the root of a component is
 * replaced, all of its roots can share one `f`.
 */
export const watchSize = (o, el, f, sides) => {
  const of = observed._of;
  const isNew = () => {
    const [width, height] = sizeOf(el), old = f._size;
    return o._path >= 0 && el.isConnected && (!old || sides !== 2 && width !== old[0] || sides !== 1 && height !== old[1]);
  }, check = [sides ? 1 : 2, () => {
    if (!isNew() || f._size && f._turn === now._turn) return;
    if (f._size) f._turn = now._turn;
    f(...f._size = sizeOf(el));
    return true;
  }, el, isNew];
  (o._sizes ||= []).push(check), now._sizes.add(check);
  observed._sizes ||= new ResizeObserver(entries => checkSizes(entries.map(e => e.target)));
  if (!of.has(el)) of.set(el, []);
  of.get(el).push(check);
  observed._sizes.observe(el, { box: 'border-box' });
  now._first.push(check);
};

/**
 * A `for` in a `Column(lazy: true)`: `r` is a place that is everything inside of its element. Space is left where the items without blocks would be, as high as
 * they were, or as the others are on average. Blocks are made less than one screen away, and removed when they are more than two away.
 */
export const eachLazy = (r, items, d) => {
  const el = r._parent;
  if (!r._lazy) {
    const make = r._make, key = r._key;
    // Only some of the items are in the place, so what it gets are pairs of an item and its number.
    r._make = (b, p) => {
      make(b, ...p);
      const update = b._u;
      b._u = update && ((d, p) => update(d, ...p));
    };
    r._key = key ? p => key(p[0]) : p => p[1];
    r._lazy = {
      _items: items,
      _pairs: new Map,      // by number, those that have blocks
      _index: undefined,    // numbers by key
      _added: undefined,    // keys that weren't in the list before it changed last
      _heights: new Map,    // by key, with the gap behind
      _usual: 0,            // their average
      _tops: undefined,     // where each item begins, and where the last one ends
      _scroller: undefined,
      _gap: 0,
      _bottom: 0,           // the element's own padding
    };
    now._first.push([0, () => {
      const l = r._lazy, style = getComputedStyle(el), scroller = l._scroller = scrollerOf(el), all = scroller === document.scrollingElement ? globalThis : scroller, again = e => {
        if (el.isConnected) return (e.type ? turn : turnInFrame)(fillLazy, r, 0);
        observer.disconnect();
        all.removeEventListener('scroll', again);
        all.removeEventListener('resize', again);
      }, observer = new ResizeObserver(again);
      l._bottom = parseFloat(style.paddingBottom);
      l._gap = parseFloat(style.rowGap) || 0;
      l._usual = 40 + l._gap;
      scroller.style.overflowAnchor = 'none';
      all.addEventListener('scroll', again, { passive: true });
      all.addEventListener('resize', again);
      observer.observe(el);
      observer.observe(scroller);
      fillLazy(r, -1);
    }]);
  }
  r._lazy._items = items;
  if (r._lazy._scroller) fillLazy(r, d);
};
export const scrollerOf = el => {
  for (el = el.parentElement; el && !/auto|scroll/.test(getComputedStyle(el).overflowY);) el = el.parentElement;
  return el || document.scrollingElement;
};
/** The elements of a block that take space. */
export const rowsOf = b => elementsOf(b).filter(el => !el._layer);
/** `d` is 0 if only the scroll or sizes have changed. */
export const fillLazy = (r, d, again = 9) => {
  const l = r._lazy, el = r._parent, items = l._items, n = items.length, key = r._key, heights = l._heights, topOf = b => rowsOf(b)[0]?.getBoundingClientRect().top;
  let stale = d;
  const known = l._index;
  // What appears because of a scroll was there.
  if (d || again === 9) l._added = new Set;
  // What was measured stays known for items that are gone, until those are most of it.
  if (heights.size > n * 2 + 100) heights.clear();
  r._in.forEach(b => {
    const k = key(b._v), height = rowsOf(b).reduce((sum, el) => sum + sizeOf(el)[1] + l._gap, 0);
    if (height !== heights.get(k)) heights.set(k, height), stale = 1;
  });
  if (stale) {
    // A better guess moves what is on the screen, which is made up for below. When something has really changed, it has to move.
    if (!d && heights.size) l._usual = [...heights.values()].reduce((sum, h) => sum + h) / heights.size;
    if (d) l._index = new Map;
    const tops = l._tops = [0];
    items.forEach((v, i) => {
      const k = key([v, i]);
      if (d) l._index.set(k, i), known?.has(k) || l._added.add(k);
      tops.push(tops[i] + (heights.get(k) ?? l._usual));
    });
  }
  const tops = l._tops, view = l._scroller === document.scrollingElement ? { top: 0, height: innerHeight } : l._scroller.getBoundingClientRect(), end = view.top + view.height;
  // Everything is counted from the first block that shows, which stays where it is.
  const anchor = r._in.find(b => l._index.has(key(b._v)) && rowsOf(b).some(el => el.getBoundingClientRect().bottom > view.top) && topOf(b) < end), before = anchor && topOf(anchor);
  const start = view.top - (anchor ? before - tops[l._index.get(key(anchor._v))] : el.getBoundingClientRect().top + parseFloat(getComputedStyle(el).paddingTop));
  const find = y => {
    let low = 0, high = n;
    while (low < high) {
      const middle = low + high >> 1;
      tops[middle + 1] > y ? high = middle : low = middle + 1;
    }
    return low;
  };
  const wanted = new Set, add = (room, may) => { for (let i = find(start - room), last = find(start + view.height + room); i <= last && i < n; i++) if (!may || may.has(i)) wanted.add(i) };
  const old = new Map(r._in.map(b => [l._index.get(key(b._v)), b]));
  add(view.height);
  add(view.height * 2, old);
  old.forEach((b, i) => { if (i !== undefined && isHeld(b)) wanted.add(i) });
  // Those that are still in the list but far away go without a transition.
  r._in = r._in.filter(b => {
    const i = l._index.get(key(b._v)), far = i !== undefined && !wanted.has(i);
    if (far) kill(b), removeNodes(b);
    return !far;
  });
  const numbers = [...wanted].sort((a, b) => a - b), fresh = numbers.some(i => !old.has(i)), pairs = new Map(numbers.map(i => {
    const p = l._pairs.get(i);
    return [i, p && p[0] === items[i] ? p : [items[i], i]];
  }));
  l._pairs = pairs;
  eachKeyed(r, [...pairs.values()], d);
  for (const b of r._in) if (!l._added.has(key(b._v))) elementsOf(b).forEach(el => entering.delete(el));   //?ENTER
  let at = 0;
  r._in.forEach((b, i) => {
    const [first] = rowsOf(b), top = tops[numbers[i]];
    if (!first) return;
    first.style.marginBlockStart = top > at ? top - at + 'px' : '';
    at = tops[numbers[i] + 1];
  });
  el.style.paddingBottom = l._bottom + tops[n] - at + 'px';
  if (!d) {
    const moved = anchor && topOf(anchor) - before;
    if (moved) {
      l._scroller.scrollTop += moved;
      // They stay where they are on the screen.
      for (const child of el.children) if (seen.has(child)) seen.get(child)._at[1] += moved;   //?PLACES
    }
  }
  // Until what shows was measured.
  if ((fresh || d) && again) fillLazy(r, 0, again - 1);
};
/** Whether something in a block has the focus, or holds a press, which can belong to a gesture or a drag. */
export const isHeld = b => elementsOf(b).some(el => [document.activeElement, ...[...press._of.values()].flatMap(p => p._nodes)].some(n => el.contains(n)));
