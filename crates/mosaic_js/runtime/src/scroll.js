// `Scroll`, sizes, and lists that only make what is near the visible part.
import { inOrder, kill, turn, turnInFrame, now } from './tree.js';
import { eachKeyed, removeNodes } from './block.js';
import { carrying, standsFor, stepsIn } from './carry.js';
import { canScroll, chain, isHere, isMirrored, press } from './event.js';
import { FOCUSABLE } from './focus.js';
import { frontLayer, layerOf } from './layer.js';
import { elementsOf, entering, lessMotion, seen } from './motion.js';

/** How much of a pull beyond the start can be seen at first. The further, the less. The same as in the scene. */
const GIVES = 0.55;

/** The std's `ScrollPosition` */
export const scrollPosition = el => ({
  $offset: { $x: Math.abs(el.scrollLeft), $y: el.scrollTop },
  $viewport: { $width: el.clientWidth, $height: el.clientHeight },
  $content: { $width: el.scrollWidth, $height: el.scrollHeight },
  $goal: 0, $name: '', $align: 0,
});
const numbersOf = ({ $offset: o, $viewport: v, $content: c }) => [o.$x, o.$y, v.$width, v.$height, c.$width, c.$height].join();
/** `change`: calls `f` when something is different from what the program knows, which takes all of it for 0 at first. */
export const onScroll = (el, f) => {
  const tell = el._tell = (how = turn) => {
    const place = scrollPosition(el);
    // Without a box it keeps its place until it is there again.
    if (!el.getClientRects().length || numbersOf(place) === (el._told ? numbersOf(el._told) : '0,0,0,0,0,0')) return;
    el._told = place;
    how(f, place);
  };
  el.addEventListener('scroll', () => tell(), { passive: true });
  // After the turn that makes it, when it is laid out and at the place where it begins.
  now._later.push([() => {
    el._follow?.();
    tell((f, place) => f(place));
  }]);
  onGrowth(el, () => tell(turnInFrame));
};
/**
 * `pull`: a finger pulls `el` down beyond its start. What is inside goes along with some of that, as in `pull_for` of the scene. Browsers do this in different
 * ways or not at all, so theirs is off here.
 */
export const onPull = (el, f) => {
  // `start` is where the finger is when there is nothing left to scroll, and `last` where it was the last time.
  let start, last, from, ours, pointer, by = 0, moves = new Map, back;
  const say = (distance, letGo) => turn(f, { $distance: distance, $let_go: letGo });
  const show = to => {
    by = to;
    // Also what has come since, such as a word that says what happens.
    for (const n of el.children) if (!moves.has(n)) {
      const move = n.animate({ transform: ['none', 'translateY(9999px)'] }, { duration: 9999, fill: 'both', composite: 'add' });
      move.pause();
      moves.set(n, move);
    }
    moves.forEach(move => { move.currentTime = to });
  };
  const end = counts => {
    const was = by, backs = [];
    moves.forEach((move, n) => {
      move.cancel();
      if (was && !lessMotion()) backs.push(n.animate({ transform: [`translateY(${was}px)`, 'none'] }, { duration: 300, easing: 'cubic-bezier(.2,.8,.2,1)', composite: 'add' }));
    });
    if (was) back = { _by: was, _all: backs };
    moves = new Map, by = 0, start = ours = undefined;
    if (was) say(counts ? was : 0, true);
  };
  // Whoever pulls while the content still goes back catches it where it is: how far the finger would have gone to get it there.
  const caught = () => {
    const at = back?._all[0]?.effect.getComputedTiming().progress ?? 1, left = back ? back._by * (1 - at) : 0, view = el.clientHeight;
    back?._all.forEach(a => a.cancel()), back = undefined;
    return left > 0 && left < view ? (1 / (1 - left / view) - 1) * view / GIVES : 0;
  };
  const isFree = target => {
    for (let n = target; n !== el; n = n.parentElement) if (!n || n.scrollTop > 0 || n.hasAttribute('data-held')) return false;
    return !el.hasAttribute('data-held');
  };
  el.style.overscrollBehaviorY = 'none';
  el.addEventListener('pointerdown', e => { pointer = e.pointerId }, { capture: true, passive: true });
  el.addEventListener('touchstart', e => {
    const { clientX: x, clientY: y } = e.touches[0];
    if (e.touches.length > 1) return;
    from = [x, y];
    // A finger is never quite still.
    start = y + 10, last = y;
  }, { passive: true });
  el.addEventListener('touchmove', e => {
    const { clientX: x, clientY: y } = e.touches[0];
    if (!from || e.defaultPrevented && !ours || !ours && !isFree(e.target)) return;
    // Where the finger will be when the browser has scrolled to the start. What it does about this movement comes later.
    if (!ours && el.scrollTop > 0) start = last + el.scrollTop;
    last = y;
    if (!ours && el.scrollTop > 0) return;
    start ??= y;
    let beyond = y - start;
    if (!by && !ours && (beyond <= 0 || Math.abs(x - from[0]) > y - from[1])) return;
    if (e.cancelable) {
      e.preventDefault();
      // What was pressed isn't any more, as when the browser scrolls.
      if (!ours) ours = true, start -= caught(), e.target.dispatchEvent(new PointerEvent('pointercancel', { bubbles: true, composed: true, pointerId: pointer, pointerType: 'touch' }));
    }
    beyond = y - start;
    // Once the browser has left it to this, it doesn't scroll any more.
    if (ours && beyond < 0) el.scrollTop = -beyond;
    const view = el.clientHeight, to = beyond > 0 ? view * (1 - 1 / (beyond * GIVES / view + 1)) : 0;
    if (to !== by) show(to), say(to, false);
  }, { passive: false });
  el.addEventListener('touchend', e => { if (!e.touches.length) end(true) });
  el.addEventListener('touchcancel', () => end(false));
};
/** Calls `f` when an element that scrolls, or something directly in it, has another size. Where the content scrolls itself, there can be new children. Gives a function that ends it. */
export const onGrowth = (el, f) => {
  const sizes = new ResizeObserver(f), each = (nodes, how) => nodes.forEach(n => { if (n.nodeType === 1) sizes[how](n) });
  each([el, ...el.children], 'observe');
  const list = new MutationObserver(list => {
    list.forEach(r => (each(r.removedNodes, 'unobserve'), each(r.addedNodes, 'observe')));
    // What is gone has no new size. An element that is observed anew is told of in any case.
    if (list.some(r => r.removedNodes.length)) each([el], 'unobserve'), each([el], 'observe');
  });
  list.observe(el, { childList: true });
  return () => { sizes.disconnect(), list.disconnect() };
};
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
  const look = el._look = () => {
    const [x, y] = far();
    end = Math.abs(el.scrollLeft) >= x - 1 && el.scrollTop >= y - 1;
  };
  el.addEventListener('scroll', look, { passive: true });
  onGrowth(el, follow);
  return is => {
    sticks = is;
    follow();
  };
};
/** The offset closest to `now` at which something is visible: all of it, or where it starts if it is too large. */
export const leastMove = (now, view, from, size, mirrored) => {
  const to = from + size, start = mirrored ? to : from;
  if (size > view + 0.01) return start >= now && start <= now + view ? now : mirrored ? to - view : from;
  return from < now - 0.01 ? from : to > now + view + 0.01 ? to - view : now;
};
/** Where `el` has to be scrolled to, as `[scrollLeft, scrollTop]`, to show an element in it. `align` is the std's `ScrollAlign`. */
export const offsetFor = (el, item, align) => {
  const a = item.getBoundingClientRect(), b = el.getBoundingClientRect(), page = el === document.scrollingElement, mirrored = isMirrored(el);
  // What stays at the top while the item is scrolled to covers it. What comes later is below it.
  let covered = 0;
  for (let n = item; n && n !== el; n = n.parentElement) {
    for (const other of n.parentElement?.children || []) {
      if (other === n) break;
      const { position, top, height } = getComputedStyle(other);
      if (position === 'sticky' && top !== 'auto') covered = Math.max(covered, parseFloat(height) || 0);
    }
  }
  const to = (now, view, from, size, back) => align === 0 ? leastMove(now, view, from, size, back)
    : align === 2 && size <= view ? from + (size - view) / 2
    : align === 3 === !back ? from + size - view : from;
  return [
    to(el.scrollLeft, el.clientWidth, a.left - (page ? 0 : b.left + el.clientLeft) + el.scrollLeft, a.width, mirrored),
    to(el.scrollTop + covered, el.clientHeight - covered, a.top - (page ? 0 : b.top + el.clientTop) + el.scrollTop, a.height) - covered,
  ];
};
/** `focusin`, where something can stay at the top: browsers scroll until a view is in the window, but not until it is below what covers it. */
export const uncover = ({ target }) => {
  let el = target.matches(':focus-visible') && target.parentElement;
  while (el && el !== document.scrollingElement && !/auto|scroll/.test(getComputedStyle(el).overflowY)) el = el.parentElement;
  el && el.scrollTo({ top: offsetFor(el, target, 0)[1], behavior: 'instant' });
};
/**
 * The `position` of a `Scroll`. Gives a function for its values, `[goal, x, y, name, align]` as in the std's `ScrollPosition`. Only a new one does something, and
 * not one that the element has told. What isn't there yet is waited for, until it is there or somebody scrolls.
 */
export const placeScroll = el => {
  let given, wish, at, end, moved;
  const sideways = el.classList.contains('Sx'), upright = el.classList.contains('Sy');
  const stop = () => { wish = undefined, end?.(), end = undefined };
  const sizes = () => [el.scrollWidth, el.scrollHeight, el.clientWidth, el.clientHeight].join();
  // Where it leads, and whether that is there.
  const find = () => {
    const [goal, x, y, name, align] = wish, left = el.scrollLeft, top = el.scrollTop, sign = isMirrored(el) ? -1 : 1;
    const far = [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight], along = to => sideways ? [to * sign, top] : [left, to];
    if (goal === 1) return [along(0), true];
    // Something that fits has no end yet: what it is waiting for may still come.
    if (goal === 2) return [along(far[+!sideways]), far[+!sideways] > 1];
    const item = name && [...el.querySelectorAll('[id]')].find(n => n.id === name && layerOf(n) === layerOf(el));
    if (item) {
      const to = offsetFor(el, item, align);
      return [[upright ? left : to[0], sideways ? top : to[1]], true];
    }
    if (goal === 4) return;
    // A distance with a name is only for as long as there is no such view.
    return [[upright ? left : x * sign, sideways ? top : y], !name && (upright || x <= far[0] + 1) && (sideways || y <= far[1] + 1)];
  };
  const go = () => {
    if (!wish) return;
    const before = el.scrollLeft + ' ' + el.scrollTop;
    let found;
    // The items that a lazy column has there can be higher than it thought.
    for (let round = 0, old; round < 9 && (found = wish && find()) && old !== (old = sizes() + found[0]); round++) {
      el.scrollTo({ left: found[0][0], top: found[0][1], behavior: 'instant' });
      el._lazies?.forEach(r => r._lazy._scroller && fillLazy(r, 0));
    }
    at = [el.scrollLeft, el.scrollTop, sizes()];
    el._look?.();
    const now = at[0] + ' ' + at[1];
    if (now !== before) moved = true;
    // The program knows this place, which another `Scroll` has told, but not the sizes.
    if (wish && !wish[0] && el._told) el._told = { ...el._told, $offset: scrollPosition(el).$offset };
    if (found?.[1]) stop();
    else end ||= onGrowth(el, () => turnInFrame(go));
  };
  el.addEventListener('scroll', () => {
    moved = false;
    if (wish && at && at[2] === sizes() && Math.abs(el.scrollLeft - at[0]) + Math.abs(el.scrollTop - at[1]) > 2) stop();
  }, { passive: true });
  // Tests don't wait for the browser to tell about sizes, nor that something was scrolled.
  const before = el._follow;
  el._follow = () => {
    before?.();
    if (wish) turn(go);
    return moved;
  };
  return value => {
    if (String(value) === String(given)) return;
    const isFirst = !given;
    given = value;
    if (isFirst && (el.scrollTop || el.scrollLeft)) {
      // It came with the page, and somebody has scrolled it, or the browser to the part of the address, before the script ran.
      queueMicrotask(() => el.dispatchEvent(new Event('scroll')));
      return;
    }
    // Only what is known without a layout, so that the first screen of a page can be made before there is one.
    const told = el._told?.$offset ?? { $x: Math.abs(el.scrollLeft), $y: el.scrollTop };
    if (!value[0] && Math.abs(value[1] - told.$x) <= 1 && Math.abs(value[2] - told.$y) <= 1) return;
    stop(), wish = value;
    // After lazy columns that are new too have found out what scrolls them.
    now._first.push([0, () => { now._first.push([0, go]) }]);
  };
};

/**
 * For several elements that scroll sideways together, and nothing else that knows where they are. Gives a function that adds one: whichever is scrolled moves the
 * others, and one that comes later goes to where they are.
 */
export const inStep = () => {
  const all = new Set;
  let at = 0;
  const go = el => el.scrollTo({ left: at, behavior: 'instant' });
  return el => {
    const tell = el._tell = () => {
      // Those that were moved tell of it, too, and maybe when the one that moved them is further on.
      if (Math.abs(el.scrollLeft - at) < 1) return;
      at = el.scrollLeft;
      all.forEach(n => n !== el && go(n));
    };
    el.addEventListener('scroll', tell, { passive: true });
    // Once it is laid out. Somebody can have scrolled it in the page before the script ran.
    now._later.push([() => {
      all.forEach(n => n.isConnected || all.delete(n));
      all.add(el);
      el.scrollLeft ? tell() : go(el);
    }]);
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
  const has = at !== document.body && !at._layer;
  let front = document.body;
  front = frontLayer() || front;                                                    //?DISMISS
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

/**
 * `keydown` and `readystatechange`: lets Tab get to what only goes sideways, as long as there is more to see and nothing in it takes the focus. Chrome and Firefox
 * do that by themselves, but Safari doesn't. Looking when Tab is pressed takes no observers, and once more when the page is loaded is for tools that press nothing.
 * Tests of programs have no such stops.
 */
export const stopSideways = e => {
  if (e.key && e.key !== 'Tab') return;
  document.querySelectorAll('.Sx').forEach(el => {
    // A table in it, or the rows of one around it.
    const inner = el.querySelector('[role=table],[role=grid],[role=row]');
    // Another `tabindex` is one that the program wants. Between a table and its rows, what has one is a part of the table.
    if (!el._goesSideways && el.hasAttribute('tabindex')) return void (inner?.role === 'row' && (el.role ||= 'rowgroup'));
    el._goesSideways = el.scrollWidth > el.clientWidth && !el.querySelector(FOCUSABLE);
    if (!el._goesSideways) return el.removeAttribute('tabindex');
    el.tabIndex = 0;
    // What is around it often cuts off a ring that is outside.
    el.style.outlineOffset = '-2px';
    const up = el.parentNode, named = up.matches('.scroll') ? up : el;
    // With a meaning of its own, such as that of a `<section>`, the view around it says its name already.
    const name = !named.role && (named.ariaLabel ? named.tagName === 'DIV' && named.ariaLabel : inner?.closest('[role=table],[role=grid]')?.ariaLabel);
    if (name) el.role = inner?.role === 'row' ? 'rowgroup' : 'group', el.ariaLabel = name;
  });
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
      _isKeyed: !!key,      //?CARRY
      _added: undefined,    // keys that weren't in the list before it changed last
      _heights: new Map,    // by key, with the gap behind
      _usual: 0,            // their average, rounded
      _tops: undefined,     // where each item begins, and where the last one ends
      _scroller: undefined,
      _gap: 0,
      _bottom: 0,           // the element's own padding
    };
    now._first.push([0, () => {
      const l = r._lazy, style = getComputedStyle(el), scroller = l._scroller = scrollerOf(el), all = scroller === document.scrollingElement ? globalThis : scroller, again = e => {
        if (el.isConnected) return (e.type ? turn : turnInFrame)(fillLazy, r, 0);
        observer.disconnect();
        scroller._lazies.delete(r);
        all.removeEventListener('scroll', again);
        all.removeEventListener('resize', again);
      }, observer = new ResizeObserver(again);
      l._bottom = parseFloat(style.paddingBottom);
      l._gap = parseFloat(style.rowGap) || 0;
      l._usual = 40 + l._gap;
      (scroller._lazies ||= new Set).add(r);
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
export const rowsOf = b => elementsOf(b).filter(el => !el._layer)
  .flatMap(standsFor)                                          //?CARRY
;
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
    // In whole pixels, because browsers scroll by those: what is left of one would put the items beside their places.
    if (!d && heights.size) l._usual = Math.max(Math.round([...heights.values()].reduce((sum, h) => sum + h) / heights.size), 1);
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
  // Tab goes to those next to one that stays.
  old.forEach((b, i) => { if (i !== undefined && isHeld(b)) for (const j of [i - 1, i, i + 1]) if (items[j] !== undefined) wanted.add(j) });
  stepsIn(r).forEach(i => wanted.add(i));                      //?CARRY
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
  // Until what shows was measured. A `layout` in a new item has no height before it has run, and then more and more items would seem to have room.
  if ((fresh || d) && again) {
    const next = () => fillLazy(r, 0, again - 1);
    now._first.length ? now._first.push([0, () => { if (el.isConnected) next() }]) : next();
  }
};
/** Whether something in a block has the focus, or holds a press, which can belong to a gesture or a drag. */
export const isHeld = b => elementsOf(b).some(el => [document.activeElement, ...[...press._of.values()].flatMap(p => p._nodes)].some(n => el.contains(n))
  || el.contains(carrying._now?._item)                         //?CARRY
);
