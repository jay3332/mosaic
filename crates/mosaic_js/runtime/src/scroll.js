// `Scroll`, sizes, and lists that only make what is near the visible part.
import { inOrder, turn, now } from './tree.js';
import { eachKeyed, each } from './block.js';
import { isMirrored } from './event.js';

/** The std's `ScrollPosition` */
export const scrollPosition = el => ({
  $offset: { $x: Math.abs(el.scrollLeft), $y: el.scrollTop },
  $viewport: { $width: el.clientWidth, $height: el.clientHeight },
  $content: { $width: el.scrollWidth, $height: el.scrollHeight },
});
export const onScroll = (el, f) => el.addEventListener('scroll', () => turn(f, scrollPosition(el)), { passive: true });
/** `stick_to_end` */
export const stickToEnd = el => {
  let end = true;
  const follow = () => { if (end) el.scrollTop = el.scrollHeight };
  el.addEventListener('scroll', () => { end = el.scrollTop + el.clientHeight >= el.scrollHeight - 1 }, { passive: true });
  const observer = new ResizeObserver(follow);
  observer.observe(el);
  observer.observe(el.firstElementChild);
};

/** The size of an element's box, without transforms. */
export const sizeOf = el => {
  const { width, height } = getComputedStyle(el);
  return [parseFloat(width) || 0, parseFloat(height) || 0];
};
export const observed = { _sizes: undefined, _of: new WeakMap };
/**
 * Runs `f(width, height)` for the first size of an element of `o`, which is before `mount`, and as a turn when it has changed. `rank` is 1 for `self.width`
 * and `self.height`, which are cells that `f` sets, and 2 for `resize`.
 */
export const watchSize = (o, el, f, rank) => {
  const of = observed._of;
  let old = [];
  const check = [rank, () => {
    const size = sizeOf(el);
    if (o._path >= 0 && el.isConnected && (size[0] !== old[0] || size[1] !== old[1])) f(...old = size);
  }, el];
  observed._sizes ||= new ResizeObserver(entries => turn(() =>
    entries.flatMap(e => of.get(e.target)).sort((a, b) => a[0] - b[0] || inOrder(a[2], b[2])).forEach(c => c[1]())));
  if (!of.has(el)) of.set(el, []);
  of.get(el).push(check);
  observed._sizes.observe(el, { box: 'border-box' });
  now._first.push(check);
};

/**
 * A `for` in a `Column(lazy: true)`: `r` is a place that is everything inside of its element. Items without blocks take the height that they had, or the average.
 * Blocks are made when they are less than one screen away, and removed when they are more than two away.
 */
export const eachLazy = (r, items, d) => {
  const el = r._parent;
  if (!r._lazy) {
    const style = getComputedStyle(el), again = () => { if (el.isConnected) turn(fillLazy, r, 0) };
    r._lazy = {
      _items: items,
      _from: 0,             // the items that have blocks
      _to: 0,
      _heights: new Map,    // by key, including the gap
      _scroller: undefined,
      _top: 0,              // the element's own padding
      _bottom: 0,
      _gap: 0,
    };
    now._first.push([0, () => {
      const scroller = r._lazy._scroller = scrollerOf(el);
      r._lazy._top = parseFloat(style.paddingTop);
      r._lazy._bottom = parseFloat(style.paddingBottom);
      r._lazy._gap = parseFloat(style.rowGap) || 0;
      scroller.style.overflowAnchor = 'none';
      (scroller === document.scrollingElement ? document : scroller).addEventListener('scroll', again, { passive: true });
      const observer = new ResizeObserver(again);
      observer.observe(el);
      observer.observe(scroller);
      fillLazy(r, 0);
    }]);
  }
  r._lazy._items = items;
  if (r._lazy._scroller) fillLazy(r, d);
};
export const scrollerOf = el => {
  for (el = el.parentElement; el && !/auto|scroll/.test(getComputedStyle(el).overflowY);) el = el.parentElement;
  return el || document.scrollingElement;
};
export const fillLazy = (r, d) => {
  const l = r._lazy, el = r._parent, items = l._items, key = r._key || ((_, i) => i), heights = l._heights, step = l._gap;
  // What was measured stays known for items that are gone, until those are most of it.
  if (heights.size > items.length * 2 + 100) heights.clear();
  r._in.forEach((b, i) => heights.set(key(b._v, l._from + i), b._n.offsetHeight + step));
  let known = 0;
  heights.forEach(h => known += h);
  const usual = heights.size ? known / heights.size : 40 + step, height = i => heights.get(key(items[i], i)) ?? usual, sum = (i, end) => {
    let total = 0;
    while (i < end) total += height(i++);
    return total;
  };
  const view = l._scroller === document.scrollingElement ? { top: 0, height: innerHeight } : l._scroller.getBoundingClientRect(), topOf = b => b._n.getBoundingClientRect().top;
  // The first block that shows keeps its place when guesses above it turn out wrong, so everything is counted from it.
  const anchor = r._in.find(b => b._n.getBoundingClientRect().bottom > view.top && topOf(b) < view.top + view.height), before = anchor && topOf(anchor);
  let at = anchor ? l._from + r._in.indexOf(anchor) : -1;
  if (anchor && items[at] !== anchor._v) at = items.findIndex((v, i) => key(v, i) === key(anchor._v, at));
  const offset = at < 0 ? view.top - el.getBoundingClientRect().top - l._top : sum(0, at) + view.top - before;
  const range = room => {
    let from = 0, at = 0, to;
    while (from < items.length && at + height(from) < offset - room) at += height(from++);
    for (to = from; to < items.length && at < offset + view.height + room; to++) at += height(to);
    return [from, to];
  };
  let [from, to] = range(view.height);
  const [least, most] = range(view.height * 2);
  if (l._from < from && l._from >= least) from = l._from;
  if (l._to > to && l._to <= most) to = Math.min(l._to, items.length);
  l._from = from, l._to = to;
  (r._key ? eachKeyed : each)(r, items.slice(from, to), d);
  el.style.paddingTop = l._top + sum(0, from) + 'px';
  el.style.paddingBottom = l._bottom + sum(to, items.length) + 'px';
  if (anchor && anchor._path >= 0) {
    const moved = topOf(anchor) - before;
    if (moved && !d) l._scroller.scrollTop += moved;
  }
};
