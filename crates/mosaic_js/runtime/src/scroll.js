// `Scroll`, sizes, and lists that only make what is near the visible part.
import { inOrder, kill, turn, turnInFrame, now } from './tree.js';
import { eachKeyed, removeNodes } from './block.js';
import { press } from './event.js';
import { elementsOf, entering, seen } from './motion.js';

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
  // Tests don't wait for the browser to tell about sizes.
  const follow = el._follow = () => { if (end && sticks) el.scrollTop = el.scrollHeight };
  el.addEventListener('scroll', () => { end = el.scrollTop + el.clientHeight >= el.scrollHeight - 1 }, { passive: true });
  const sizes = new ResizeObserver(follow), each = (nodes, how) => nodes.forEach(n => { if (n.nodeType === 1) sizes[how](n) });
  each([el, ...el.children], 'observe');
  // Where the content scrolls itself, any of its children can grow, and there can be new ones.
  new MutationObserver(list => list.forEach(r => (each(r.removedNodes, 'unobserve'), each(r.addedNodes, 'observe')))).observe(el, { childList: true });
  return is => {
    sticks = is;
    follow();
  };
};

/** The size of an element's box, without transforms. */
export const sizeOf = el => {
  const { width, height } = getComputedStyle(el);
  return [parseFloat(width) || 0, parseFloat(height) || 0];
};
export const observed = { _sizes: undefined, _of: new WeakMap };
/** Tells about new sizes of elements that somebody watches. */
export const checkSizes = els => turnInFrame(() =>
  els.flatMap(el => observed._of.get(el)).sort((a, b) => a[0] - b[0] || inOrder(a[2], b[2])).forEach(c => c[1]()));
/**
 * Runs `f(width, height)` for the first size of an element of `o`, which is before `mount`, and when it has changed. `rank` is 1 for `self.width` and
 * `self.height`, which are cells that `f` sets, and 2 for `resize`. `sides` are those that count: 1 the width, 2 the height. After its first size, `f` hears of
 * at most one other in a turn, and of the rest in the next frame. If the root of a component is replaced, all of its roots share one `f`.
 */
export const watchSize = (o, el, f, rank, sides = 3) => {
  const of = observed._of;
  const check = [rank, () => {
    const size = sizeOf(el), old = f._size;
    if (o._path < 0 || !el.isConnected || old && (f._turn === now._turn || !(sides & 1 && size[0] !== old[0] || sides & 2 && size[1] !== old[1]))) return;
    if (old) f._turn = now._turn;
    f(...f._size = size);
    return true;
  }, el];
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
