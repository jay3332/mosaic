// Views that are carried to another place: `carry`, `grip`, and `drop` with what it takes. The rules are in chapter 13 of the specification.
//
// What is carried is lifted: it stays where it is in the document, and is shown as a popover at the pointer, or at the place that keys have chosen. The list
// where it would go gets a box of its size, its room.
//
// What is shown on the way never decides where something can go. `findPlaces` finds that out in the resting layout, in which it is in its old place and nothing
// makes room. The places between items are the corners that these would have without it. Nothing is painted before all is back.
import { inOrder, turn } from './tree.js';
import { standStill } from './video.js';   //?LIVE
import { parentOf } from './block.js';
import { waits } from './task.js';
import { announce } from './env.js';
import { chain, claimPress, first, isDisabled, isFar, isHere, isLink, isMirrored, keyNumber, mayClaim, nearest, press, tell, turned } from './event.js';
import { focusing } from './focus.js';
import { isBehind, layerOf, layersHere, placing } from './layer.js';
import { fillLazy, sizeOf } from './scroll.js';
import { elementsOf, entering, goOn, isNear, lessMotion, play, seen } from './motion.js';
import { sameList } from './value.js';

export const carrying = {
  _now: undefined,      // what is carried: see `beginCarry`
  _landing: undefined,  // `{ _el, _room, _play }`: what is on its way to its place after that
  _stale: false,        // something has changed since `findPlaces`
  _at: [],              // where the pointer was last
  _motion: undefined,   // how things make room that have no `animate`
  _warned: new Set,     //?DEV
  _said: [],            //?WINDOWS
};

// What generated code says.

/** A view with `carry`. Gives a function for its value. `type` is a number that is the same for equal types, and `stops` that keys pick it up, because there is no grip in it: 1, 2 if it only has the focus for that, or 3 if only some uses of its component let it have the focus. */
export const carries = (el, type, stops, motion) => {
  const own = { _type: type, _value: undefined }, tab = el.getAttribute('tabindex') || 0;
  (el._carries ||= []).push(own);
  carrying._motion = motion;
  el.classList.add('carry');
  mayClaim(el);
  if (stops) el.setAttribute('aria-keyshortcuts', 'Alt+ArrowUp Alt+ArrowDown');
  return value => {
    own._value = value;
    letPick(el, stops, !!carriedBy(el), tab);
  };
};
/** Lets it have the focus or not, because keys pick something up there or don't any more. */
const letPick = (el, stops, is, tab) => {
  if (stops < 2 || stops > 2 && (is ? el.hasAttribute('tabindex') : !el._picks || el._click)) return;
  el._picks = is;
  is ? el.tabIndex = tab : el.removeAttribute('tabindex');
};
/** What a view carries now, `{ _type, _value }`. What a call gives to a component counts before what that says itself. */
export const carriedBy = el => el._carries?.findLast(own => own._value !== undefined);
/** A handler for `drop`: `f(value, before, asks)`, where `before` is only there if its type isn't 0, and `asks` if it has a condition. With `true` for that it only answers. */
export const takes = (el, what, before, f, asks) => {
  (el._takes ||= []).push({ _what: what, _before: before, _f: f, _asks: asks });
  el.dataset.takes = '';
};
/** `stops` is as in `carries`. */
export const setGrip = (el, is, stops) => {
  el._grip = is;
  el.classList.toggle('grip', is);
  letPick(el, stops, is, 0);
};
/** A `for` whose items may carry something. `sure` has `[what, before, whether they do]` for the types that targets of the program take. */
export const noteItems = (r, sure) => {
  r._sure = sure;
  // The node behind one list can be all that another one is in.
  r._at ? r._at._forBefore = r : r._parent._forIn = r;
};

// Finding things in the document.

/** The view that a press on this one picks up: itself, or what it is a grip for. */
export const pickedBy = (el, needsGrip) => {
  let from = el;
  if (el._grip) while (from && !carriedBy(from)) from = from.parentNode;
  return from && (el._grip || !needsGrip) && carriedBy(from) && !isDisabled(from) ? from : null;
};
export const takesSame = (el, what, before) => el._takes?.some(t => t._what === what && t._before === before);
/** The outermost view among these nodes and in them that carries something of a type. What another `for` or target has in it belongs to that one. */
export const carrierIn = (nodes, what, type) => {
  const others = new Set(nodes.flatMap(n => n._forBefore?._in.flatMap(elementsOf) || []));
  for (const n of nodes) {
    if (n.nodeType !== 1 || others.has(n)) continue;
    if (carriedBy(n)?._type === type) return n;
    const inner = !n._forIn && !takesSame(n, what, type) && carrierIn([...n.childNodes], what, type);
    if (inner) return inner;
  }
};
export const keyOf = (r, b) => r._key && r._lazy?._isKeyed !== false ? r._key(b._v) : undefined;
/** The lists in a target whose items carry something of the type `before`, each with its items. */
export const listsIn = (el, what, before) => {
  const found = new Map, add = r => {
    const sure = r?._sure.find(s => s[0] === what && s[1] === before);
    if (!sure || found.has(r)) return;
    const items = [];
    let problem;
    for (const b of r._in) {
      const els = elementsOf(b).filter(el => !el._fills), from = carrierIn(nodesOf(b), what, before);
      if (!from) continue;
      if (els[1]) problem = 'the places are between views, and this `for` makes several for an item';
      items.push({ _el: els[0], _from: from, _b: b });
    }
    // Views from somewhere else only count if they do carry something.
    if (items[0] || sure[2] || !r._in[0]) found.set(r, { _r: r, _list: parentOf(r), _next: r._at || null, _items: items, _sure: !!items[0] || sure[2], _problem: problem });
  }, look = n => {
    add(n._forIn);
    for (let child = n.firstChild; child; child = child.nextSibling) {
      add(child._forBefore);
      if (!takesSame(child, what, before)) look(child);
    }
  };
  look(el);
  return [...found.values()];
};
export const nodesOf = b => {
  const nodes = [b._n];
  while (b._e && nodes.at(-1) !== b._e) nodes.push(nodes.at(-1).nextSibling);
  return nodes;
};
/** Where a handler puts things, or null if it has no such place. */
export const placesIn = (el, what, before) => {
  let lists = listsIn(el, what, before);
  if (lists.some(l => l._sure)) lists = lists.filter(l => l._sure);
  else if (lists[1]) lists = [];
  const [list] = lists;
  // Something else is there while it is empty.
  if (!list) return { _r: undefined, _list: el, _next: null, _items: [] };
  const problem = lists[1] ? 'two lists in this view carry the same type, and only one can have the places'
    : ['C', 'R', 'grid'].some(name => list._list.classList.contains(name)) ? list._problem : 'the places are between views: put this `for` into a `Column` or `Row`';
  if (problem && !carrying._warned.has(problem)) carrying._warned.add(problem), console.warn('view.places: ' + problem);   //?DEV
  return problem ? null : list;
};
/** The views that take what is carried, `{ _el, _fits }` with a `{ _take, _places }` for each handler. */
export const targetsOf = c => Array.from((placing._window || document).querySelectorAll('[data-takes]')).flatMap(el => {
  if (c._item.contains(el) || !isHere(el)) return [];
  const fits = el._takes.filter(t => t._what === c._type).map(t => ({ _take: t, _places: t._before ? placesIn(el, c._type, t._before) : undefined })).filter(fit => fit._places !== null);
  return fits[0] ? [{ _el: el, _fits: fits }] : [];
});
/** The key of the innermost item around a view. */
export const keyAround = el => {
  for (let up; up = el.parentNode; el = up) for (const r of [up._forIn, ...Array.from(up.childNodes, n => n._forBefore)]) {
    const b = r?._in.find(b => elementsOf(b).includes(el));
    if (b) return keyOf(r, b);
  }
};
/** Whether two values are the same, for items without keys. */
export const alike = (a, b) => a === b || !!a && !!b && typeof a === 'object' && typeof b === 'object'
  && (a[Symbol.iterator] ? !!b[Symbol.iterator] && sameList([...a], [...b], alike) : Object.keys(a).every(name => alike(a[name], b[name])));
/** What can be seen of an element that is moved by `x` and `y`. */
export const seenOf = (el, x = 0, y = 0) => {
  let { left, top, right, bottom } = el.getBoundingClientRect();
  left += x, right += x, top += y, bottom += y;
  for (let n = el; n && n !== document.documentElement; n = n._layer ? null : n.parentElement) if (n !== el && getComputedStyle(n).overflow !== 'visible') {
    const r = n.getBoundingClientRect();
    left = Math.max(left, r.left), right = Math.min(right, r.right), top = Math.max(top, r.top), bottom = Math.min(bottom, r.bottom);
  }
  return { left: Math.max(left, 0), top: Math.max(top, 0), right: Math.min(right, innerWidth), bottom: Math.min(bottom, innerHeight) };
};
/** For sorting: what is in front comes last. */
export const byPaint = (a, b) => {
  const [one, other] = [a, b].map(n => chain(n).reverse()), z = n => parseInt(getComputedStyle(n).zIndex) || 0;
  let i = 0;
  while (one[i] && one[i] === other[i]) i++;
  return !one[i] || !other[i] ? one.length - other.length : z(one[i]) - z(other[i]) || inOrder(one[i], other[i]);
};

// Lifting.

/** What says how large a view is in its list, for a room there. */
export const lookInList = el => {
  const { alignSelf, justifySelf, flexGrow, flexShrink, flexBasis, gridColumnStart, gridColumnEnd, gridRowStart, gridRowEnd } = getComputedStyle(el);
  return { alignSelf, justifySelf, flexGrow, flexShrink, flexBasis, gridColumnStart, gridColumnEnd, gridRowStart, gridRowEnd };
};
/** An empty box as large as something that would be in this list. `_fills`: it isn't a part of the program. */
export const newRoom = (list, [width, height], look) => {
  const room = document.createElement('div'), { display, flexDirection, flexWrap, alignItems } = getComputedStyle(list), isRow = display === 'flex' && flexDirection === 'row',
    stretches = flexWrap !== 'wrap' && /normal|stretch/.test(look.alignSelf === 'auto' ? alignItems : look.alignSelf);
  room.className = 'm';
  room._fills = true;
  Object.assign(room.style, look);
  if (isRow ? look.flexGrow === '0' : display === 'flex' && !stretches) room.style.minWidth = width + 'px';
  if (!isRow || !stretches) room.style.minHeight = height + 'px';
  return room;
};
/** Stays in the place of something that is carried away and still belongs there. */
export const pictureOf = el => {
  const picture = el.cloneNode(true), drawn = el.querySelectorAll('canvas');
  picture.classList.add('picture');
  picture.inert = picture._fills = true;
  picture.setAttribute('aria-hidden', true);
  [picture, ...picture.querySelectorAll('[id]')].forEach(n => n.removeAttribute('id'));
  picture.querySelectorAll('canvas').forEach((n, i) => { if (n.width && n.height) n.getContext('2d').drawImage(drawn[i], 0, 0) });
  standStill(el, picture);   //?LIVE
  return picture;
};
/** Changes something that may take the focus away for a moment. */
export const keepFocus = change => {
  const el = document.activeElement;
  placing._moves = true;
  change();
  if (el !== document.activeElement && el?.isConnected) el.focus({ preventScroll: true });
  placing._moves = false;
};
/** Takes an element out of its place, and shows it where it was, in front of everything. Gives what `moveLift` needs. */
export const liftOut = el => {
  el._gliding && el._gliding._animation.cancel();
  const { x, y, width } = el.getBoundingClientRect(), [w, h] = sizeOf(el), around = turned(el.parentNode), set = (name, value) => el.style.setProperty(name, value), l = { _el: el, _base: [0, 0], _where: [0, 0], _width: width };
  // It leaves what turns or scales it.
  if (!around.isIdentity) set('--ct', turned(el).toString()), el.classList.add('turned');
  set('--cw', w + 'px'), set('--ch', h + 'px');
  el._lifted = true;
  moveLift(l, 0, 0);
  keepFocus(() => {
    el.classList.add('lifted');
    if (!el._layer) el.popover = 'manual', el.showPopover();
  });
  const r = el.getBoundingClientRect();
  l._base = [r.x, r.y];
  moveLift(l, x, y);
  return l;
};
export const moveLift = (l, x, y) => {
  l._where = [x, y];
  l._el.style.setProperty('--cx', x - l._base[0] + 'px');
  l._el.style.setProperty('--cy', y - l._base[1] + 'px');
};
/** Out of the front, but not yet in its place. Without that, a browser would close it when it is moved in the document. */
export const unfront = el => { if (!el._layer) keepFocus(() => el.removeAttribute('popover')) };
export const putHome = el => {
  unfront(el);
  el.classList.remove('lifted', 'turned');
  ['--cx', '--cy', '--cw', '--ch', '--ct'].forEach(name => el.style.removeProperty(name));
  el._stand?.remove();
  el._lifted = el._stand = undefined;
};
/** For lazy lists: what takes space in the place of an element. */
export const standsFor = el => el._fills ? [] : !el._lifted ? [el] : el._stand ? [el._stand] : [];

/** Runs `change`, and what is somewhere else in some lists after that goes there. */
export const glideIn = (c, lists, change) => {
  const els = document.hidden || lessMotion() ? [] : [...new Set(lists)].flatMap(list => list ? [...list.children] : []).filter(el => !el._lifted && !el._fills && !el._layer && !el._leaves);
  // What is under the pointer is there already.
  if (els[0] && c._chosen) els.push(c._item);
  const was = els.map(el => el.getBoundingClientRect());
  els.forEach(el => el._gliding && el._gliding._animation.cancel());
  change();
  els.map(el => el.getBoundingClientRect()).forEach((r, i) => {
    const el = els[i], way = [r.x - was[i].x, r.y - was[i].y], m = el._motion || carrying._motion;
    el._gliding = el.isConnected && way.some(x => Math.abs(x) > .01) && (isNear(r) || isNear(was[i]))
      && goOn(play(el, { transform: `translate(${-way[0]}px,${-way[1]}px)` }, {}, m, { composite: 'add' }), m, way, el._gliding);
  });
};

// Where it can go.

export const roomOf = (c, list) => {
  if (!c._rooms.has(list)) c._rooms.set(list, newRoom(list, c._size, c._look));
  return c._rooms.get(list);
};
/** Notes in `_rest` where something can go: what can be seen of the targets, those in front last, and the corners of their places. Leaves no room anywhere. `before` says how far something was scrolled when it was still as long. */
export const findPlaces = (c, before) => {
  const targets = targetsOf(c), lists = new Map, scrolls = new Map, item = c._item;
  const clear = () => c._rooms.forEach(room => room.remove());
  targets.forEach(t => t._fits.forEach(({ _places: places }) => { if (places) lists.set(places._list, places._next) }));
  c._rooms.forEach((_, list) => { if (!list.isConnected) c._rooms.delete(list) });
  for (let n of [...targets.map(t => t._el), ...lists.keys()]) for (; n && !scrolls.has(n); n = n.parentElement) scrolls.set(n, before?.get(n) || [n.scrollLeft, n.scrollTop]);
  // With less in it, something may not be scrolled as far for the moment.
  const off = el => {
    let x = 0, y = 0;
    for (let n = el.parentElement; n; n = n._layer ? null : n.parentElement) if (scrolls.has(n)) x += n.scrollLeft - scrolls.get(n)[0], y += n.scrollTop - scrolls.get(n)[1];
    return [x, y];
  };
  const place = el => {
    const { left, top, right, bottom } = el.getBoundingClientRect(), [x, y] = off(el);
    return { left: left + x, top: top + y, right: right + x, bottom: bottom + y };
  };
  c._over?._el.removeAttribute('data-targeted');
  clear();
  if (!c._home) item.before(roomOf(c, item.parentNode));
  targets.forEach(t => { t._whole = place(t._el), t._seen = seenOf(t._el, ...off(t._el)), t._layer = layerOf(t._el) });
  const layers = layersHere().filter(el => isHere(el) && !item.contains(el)).map(el => ({ _el: el, _seen: seenOf(el) })), around = new Map(Array.from(lists.keys(), list => [list, place(list)]));
  clear();
  lists.forEach((next, list) => list.insertBefore(roomOf(c, list), next));
  targets.forEach(t => t._fits.forEach(({ _places: places }) => {
    if (!places) return;
    const { _list: list, _r: r } = places, now = list.getBoundingClientRect(), then = around.get(list), all = places._items, isBack = isMirrored(list);
    places._home = all.findIndex(i => i._el === item);
    places._items = all.filter(i => i._el !== item);
    places._corners = [...places._items.map(i => i._el), c._rooms.get(list)].map(el => {
      const own = el.getBoundingClientRect();
      return [(isBack ? own.right : own.left) - now.left + then.left, own.top - now.top + then.top];
    });
    // Behind the last item that exists are others.
    const last = r?._lazy && r._in.findLast(b => !elementsOf(b).includes(item));
    if (last) places._corners.at(-1)[1] += r._lazy._tops.at(-1) - r._lazy._tops[numberIn(r, last) + 1];
  }));
  clear();
  c._rest = { _targets: targets.sort((a, b) => byPaint(a._el, b._el)), _layers: layers, _scrolls: scrolls };
  carrying._stale = false;
};
/** The number of a block of a lazy list among all items. */
export const numberIn = (r, b) => r._lazy._index.get(r._key(b._v));
/** Asks a handler whether it takes what is carried now. */
export const wouldTake = (c, { _f: f, _before: before, _asks: asks }) => {
  const value = carriedBy(c._from)?._value;
  return !asks || (before ? f(value, undefined, true) : f(value, true));
};
export const fitOf = (c, t) => t._fits.find(fit => wouldTake(c, fit._take));
export const nearestTo = (corners, [x, y]) => {
  const away = corners.map(at => Math.hypot(at[0] - x, at[1] - y));
  return away.indexOf(Math.min(...away));
};
/** The start corner of what is carried. */
export const cornerOf = (c, list) => {
  const { _where: [x, y], _width: width } = c._lift;
  return [list && isMirrored(list) ? x + width : x, y];
};
/** The place number `at` of a target, or all of the target if it has none: `_next` is the node after it, and `_before` the view that carries the item after it. */
export const overOf = (c, t, fit, at) => {
  const { _places: places, _take: take } = fit, next = places?._items[at];
  return { _el: t._el, _target: t, _fit: fit, _take: take, _at: at, _list: places?._list, _next: next ? next._el : places?._next, _before: next?._from, _isHome: places ? places._home === at : t._el.contains(c._item) };
};
export const overNear = (c, t, fit, corner) => overOf(c, t, fit, fit._places ? nearestTo(fit._places._corners, corner) : 0);
/** Where the pointer has it. */
export const overAt = c => {
  const [x, y] = c._pointer, isIn = r => x >= r.left && x < r.right && y >= r.top && y < r.bottom, front = c._rest._layers.findLast(l => l._el._layer._modal || isIn(l._seen))?._el || null;
  let inner;
  for (const t of c._rest._targets.toReversed()) {
    if (t._layer !== front || !(inner ? t._el.contains(inner) : isIn(t._seen))) continue;
    // Those around the first one get it if that doesn't take it.
    inner ||= t._el;
    const fit = !isDisabled(t._el) && fitOf(c, t);
    if (fit) return overNear(c, t, fit, cornerOf(c, fit._places?._list));
  }
};

// What is shown on the way.

/** Makes room at a place, and nowhere else. */
export const showPlace = (c, over) => {
  const old = c._over?._el, room = over?._list && roomOf(c, over._list);
  c._over = over;
  if (old !== over?._el) old?.removeAttribute('data-targeted');
  over?._el.setAttribute('data-targeted', '');
  c._rooms.forEach(other => { if (other !== room) other.remove() });
  if (room && (room.parentNode !== over._list || room.nextSibling !== over._next)) over._list.insertBefore(room, over._next);
  if (!c._chosen || !over) return;
  // Keys have chosen it.
  const { _width: width } = c._lift, r = (room || over._isHome && c._item._stand || over._el).getBoundingClientRect(), isWhole = !room && !(over._isHome && c._item._stand), height = c._item.getBoundingClientRect().height;
  if (isWhole) moveLift(c._lift, r.x + (r.width - width) / 2, r.y + (r.height - height) / 2);
  else moveLift(c._lift, room && isMirrored(over._list) ? r.right - width : r.x, r.y);
};
/** Brings it to where the pointer is, or to the place that keys have chosen. `isStill`: nothing glides. */
export const followCarry = (c, isStill) => {
  let over;
  if (c._chosen) {
    over = chosenIn(c);
    if (over) c._chosen = over;
  } else {
    moveLift(c._lift, c._pointer[0] + c._grab[0], c._pointer[1] + c._grab[1]);
    over = overAt(c);
  }
  const old = c._over, show = () => showPlace(c, over);
  isStill || old?._list === over?._list && old?._next === over?._next && old?._el === over?._el ? show() : glideIn(c, [old?._list, over?._list], show);
};
/** After something has changed: finds the places again. */
export const lookAgain = c => glideIn(c, c._rooms.keys(), () => {
  findPlaces(c);
  stayScrolled(c);
});
/** Shows it where it is, with everything scrolled as far as before `findPlaces`. */
export const stayScrolled = c => {
  followCarry(c, true);
  c._rest._scrolls.forEach(([x, y], el) => { if (el.scrollLeft !== x || el.scrollTop !== y) el.scrollLeft = x, el.scrollTop = y });
  if (c._chosen) showPlace(c, c._over);
};
/** Lazy lists make the items that `stepsIn` asks for, and leave no space for what is lifted. */
export const fillLists = c => {
  const all = new Set(c._rest._targets.flatMap(t => t._fits.map(fit => fit._places?._r)).filter(r => r?._lazy));
  all.forEach(r => fillLazy(r, 0));
  if (all.size) lookAgain(c);
};
/** The numbers of the items of a lazy list that have to exist because keys go through its places: the first, the last, and those around the place where it is. */
export const stepsIn = r => {
  const c = carrying._now, n = r._lazy._items.length;
  if (!c || c._press || c._ends || !c._rooms.has(r._parent)) return [];
  const over = c._over?._list === r._parent ? c._over : undefined, next = over?._fit._places._items[over._at], at = next ? numberIn(r, next._b) : n;
  return [0, 1, n - 2, n - 1, ...over ? [at - 2, at - 1, at, at + 1, at + 2] : []].filter(i => i >= 0 && i < n);
};

/** Picks up a view, at the end of the turn. `start` is where the pointer went down, or nothing for the middle, and `p` is the press if a button is held. Otherwise it is kept until the next press or key. */
export const pickUp = (from, start, p, step) => turn(beginCarry, from, start, p, step);
export const beginCarry = (from, start, p, step) => {
  const own = carriedBy(from), box = from.getBoundingClientRect();
  if (carrying._now || !own || !isHere(from) || isDisabled(from) || !box.width && !box.height) return;
  endLanding();
  start ||= [box.x + box.width / 2, box.y + box.height / 2];
  const c = {
    _from: from, _type: own._type, _press: p, _far: !!p && isFar(p, p._event, 10),
    // What is lifted: the view, or the whole item of a list that it is in. `_home` says what is in its old place: 0 is nothing, 1 an empty box, 2 a picture, because it stays there.
    _item: from, _home: 2,
    _pointer: p ? [p._event.clientX, p._event.clientY] : start,
    _grab: [0, 0],
    // Where keys have moved it to. The pointer says it otherwise.
    _chosen: undefined,
    // Where it would go now.
    _over: undefined,
    _focus: document.activeElement,
    _rooms: new Map,
    _ends: false,
    // Parts of a pixel that have still to be scrolled.
    _left: [0, 0],
  };
  let isInTarget = false;
  for (const { _el: el, _fits: fits } of targetsOf(c)) {
    isInTarget ||= el.contains(from);
    for (const { _el: item } of fits.flatMap(fit => fit._places?._items || [])) if (item.contains(from) && (c._home || c._item.contains(item))) c._item = item, c._home = 0;
  }
  if (c._home && isInTarget) c._home = 1;
  const item = c._item, list = item.parentNode, { x, y } = item.getBoundingClientRect();
  c._size = sizeOf(item), c._look = lookInList(item), c._grab = [x - start[0], y - start[1]];
  const scrolls = new Map;
  for (let n = list; n; n = n.parentElement) scrolls.set(n, [n.scrollLeft, n.scrollTop]);
  glideIn(c, [list], () => {
    const stand = c._home && (c._home > 1 ? pictureOf(item) : newRoom(list, c._size, c._look));
    c._lift = liftOut(item);
    if (stand) item.before(item._stand = stand);
    from.setAttribute('data-carried', '');
    document.documentElement.classList.add('carrying');
    findPlaces(c, scrolls);
    if (!p) c._chosen = homeIn(c);
    stayScrolled(c);
    carrying._now = c;
    fillLists(c);
  });
  onWay('addEventListener');
  if (!p && !(step && takeStep(c, step))) sayPlace(c);
  // Tests say how much time has passed.
  if (!placing._window) requestAnimationFrame(time => scrollOn(c, time));
};

/** At the end of each turn. */
export const checkCarry = () => {
  const c = carrying._now;
  if (!c) {
    const l = carrying._landing, room = l?._el._stand;
    // Its place can go on, or be somewhere else in the list.
    if (l && isHere(l._el) && room.nextSibling === l._el) {
      const { x, y } = room.getBoundingClientRect();
      moveLift(l._lift, x, y);
    } else endLanding();
    return;
  }
  if (c._ends) return;
  const { _from: from, _item: item, _focus: focus } = c, el = document.activeElement;
  // It is no longer moved among the others.
  seen.delete(item);
  if (!isHere(from) || !isHere(item) || carriedBy(from)?._type !== c._type || isDisabled(from) || isBehind(from) || el && el !== document.body && el !== focus) return endCarry(false);
  // Some browsers close it when the program gives its list another order.
  if (!item._layer && !item.matches(':popover-open')) {
    item.showPopover();
    if (item.contains(focus)) focus.focus({ preventScroll: true });
  }
  if (carrying._stale) lookAgain(c);
};

// The end.

/** Puts it down where it would go now, or lets it go back. */
export const endCarry = drops => {
  const c = carrying._now;
  if (!c || c._ends) return;
  c._ends = true;
  turn(dropCarried, c, drops);
  turn(landCarried, c);
};
export const dropCarried = (c, drops) => {
  const { _item: item, _from: from } = c, own = carriedBy(from);
  if (drops && own && isHere(item)) {
    if (carrying._stale) lookAgain(c);
    followCarry(c, true);
    if (c._over && !c._over._isHome) c._took = c._over;
  }
  // Where the focus is in it.
  if (item.contains(document.activeElement)) {
    c._way = [];
    for (let n = document.activeElement; n !== item; n = n.parentNode) c._way.unshift([...n.parentNode.children].indexOf(n));
  }
  c._key = keyAround(from), c._value = own?._value;
  unfront(item);
  if (!c._took) return;
  const { _f: f, _before: hasBefore } = c._took._take, before = c._took._before;
  hasBefore ? f(c._value, before && carriedBy(before)?._value, false) : f(c._value, false);
};
/** The views are up to date: it goes to its place, or whatever shows it now does. */
export const landCarried = c => {
  const { _item: item, _took: over, _lift: { _where: at } } = c, same = i => {
    const key = keyOf(i._r, i._b);
    return key === undefined || c._key === undefined ? alike(carriedBy(i._from)._value, c._value) : key === c._key;
  };
  const el = over && listsIn(over._el, c._type, c._type).flatMap(l => l._items.map(i => ({ ...i, _r: l._r }))).find(same)?._el || item;
  const lazies = new Set(c._rest._targets.flatMap(t => t._fits.map(fit => fit._places?._r)).filter(r => r?._lazy && r._parent.isConnected));
  carrying._now = c._chosen = undefined;
  glideIn(c, [...c._rooms.keys(), item.parentNode], () => {
    c._over?._el.removeAttribute('data-targeted');
    c._from.removeAttribute('data-carried');
    // One that the program has removed goes away from where it was let go, unless something else shows it.
    if (el !== item || !item._leaves) putHome(item);
    if (el !== item && item._leaves) item.remove();
    item._stand?.remove();
    // Now, so that nothing is less high for a moment, and is scrolled back.
    c._rooms.forEach(room => room.remove());
    lazies.forEach(r => fillLazy(r, 0));
    if (el.isConnected && !el._leaves) land(el, at);
  });
  // Now that all is measured. Until then, a room that comes or goes scrolls nothing.
  document.documentElement.classList.remove('carrying');
  onWay('removeEventListener');
  [item, el].forEach(n => seen.delete(n));
  const now = document.activeElement;
  if (c._way && el !== item && (!now || now === document.body || item.contains(now))) c._way.reduce((n, i) => n?.children[i], el)?.focus({ preventScroll: true });
  carrying._stale = false;
};
/** Lets an element that is in its place go there from where something was let go. */
export const land = (el, [x, y]) => {
  entering.delete(el);
  const to = el.getBoundingClientRect();
  if (document.hidden || lessMotion() || Math.abs(to.x - x) + Math.abs(to.y - y) < 1) return;
  const room = newRoom(el.parentNode, sizeOf(el), lookInList(el));
  // A lazy list has given it one.
  room.style.marginBlockStart = el.style.marginBlockStart;
  const lift = liftOut(el);
  el.before(room);
  const l = carrying._landing = { _el: el, _lift: lift, _play: play(el, { transform: `translate(${x - to.x}px,${y - to.y}px)` }, {}, carrying._motion, { composite: 'add' }) };
  el._stand = room;
  l._play.finished.then(() => { if (carrying._landing === l) endLanding() }, () => {});
};
/** What is still on its way is in its place at once. */
export const endLanding = () => {
  const l = carrying._landing;
  if (!l) return;
  carrying._landing = undefined;
  l._play.cancel();
  l._el.style.marginBlockStart = l._el._stand.style.marginBlockStart;
  putHome(l._el);
};

// Presses. A `p` is one of `press._of`.

/** What a press on this node picks up. In a text field it moves the caret, and what has a `drag` of its own comes before what is around it. */
export const pressedIn = (p, needsGrip) => {
  for (const n of p._nodes) {
    if (n === p._drag?._el || /^(input|textarea)$/.test(n.localName)) return;
    const from = pickedBy(n, needsGrip);
    if (from) return from;
  }
};
export const takePress = (p, from) => {
  claimPress(p, { _el: from });
  pickUp(from, [p._from.clientX, p._from.clientY], p);
};
/** `pointerdown` while something is carried: true if it is for nothing else. A finger may scroll, and a tap puts down what is kept. */
export const pressCarried = e => {
  const c = carrying._now;
  if (!c || !c._press && e.pointerType === 'touch') return false;
  // There is no click, and the focus stays.
  press._over = focusing._asked = true;
  if (!c._press) endCarry(true);
  return true;
};
/** A finger that rests on something picks it up. */
export const holdCarry = (p, e) => {
  const from = e.pointerType === 'touch' && e.isPrimary && !p._owner && !carrying._now && pressedIn(p);
  if (!from) return;
  p._hold?.();
  p._hold = waits._after(500, () => { if (!p._owner) takePress(p, from) });
};
/** `pointermove`. A finger needs a grip to pick up something by moving, because it scrolls otherwise. */
export const moveCarry = (p, e) => {
  const c = carrying._now, old = carrying._at, isTouch = e.pointerType === 'touch';
  carrying._at = [e.clientX, e.clientY];
  if (c) {
    // Browsers also tell of a pointer that stays where it is when something under it has changed.
    if (c._ends || (c._press ? c._press !== p : isTouch || old[0] === e.clientX && old[1] === e.clientY)) return;
    c._far ||= !!c._press && isFar(p, e, 10);
    c._pointer = carrying._at, c._chosen = undefined;
    return turn(followCarry, c);
  }
  if (!p._from || p._from.button || p._owner || !e.isPrimary || !isFar(p, e, e.pointerType === 'mouse' ? 3 : 10)) return;
  const from = pressedIn(p, isTouch);
  if (from) takePress(p, from);
};
/** The end of a press: 2 is up, and 3 that it was taken away. */
export const endCarryPress = (p, phase) => {
  const c = carrying._now;
  if (!c || c._press !== p) return;
  const isHeld = phase === 2 && p._from.pointerType === 'touch' && !c._far, listens = n => n._hold || n._menu;
  endCarry(phase === 2 && !isHeld);
  // A finger that has only rested on it.
  if (isHeld) tell(p._nodes.some(n => n._hold) ? first(p._nodes, n => n._hold) : first(p._nodes, listens), listens, p._from);
};
/** `click` while something is kept. */
export const clickCarried = e => {
  if (!carrying._now) return false;
  e.preventDefault();
  if (!carrying._now._press) endCarry(true);
  return true;
};
/** What a click picks up: that of a grip. One without a pointer, which comes from assistive technology, also does without a grip. */
export const pickedByClick = e => {
  const n = nearest(isDisabled(e.target) ? null : e.target, n => n._click || isLink(n) || n._grip || !e.detail && n._carries);
  return n && (n._grip || !n._click && !isLink(n)) && pickedBy(n);
};
export const pickByClick = (from, e) => pickUp(from, e.detail && layerOf(from) === layerOf(e.target) ? [e.clientX, e.clientY] : undefined);
/** For `dragstart`: the browser would carry a link, a picture or a selection itself. */
export const onDragStart = e => { if (chain(e.target.nodeType === 1 ? e.target : e.target.parentNode).some(n => n._carries || n._drag)) e.preventDefault() };

export const onWayScroll = e => {
  const el = e.target === document ? document.scrollingElement : e.target, at = carrying._now?._rest._scrolls.get(el);
  if (!at || at[0] === el.scrollLeft && at[1] === el.scrollTop) return;
  carrying._stale = true;
  // Lazy lists hear of it too, and have a turn then.
  if (!el._lazies?.size) lookOnWay();
};
export const onWayResize = e => { if (e.target === globalThis) carrying._stale = true, lookOnWay() };
export const onWayHidden = () => { if (document.hidden) endCarry(false) };
/** What is listened to while something is carried. */
export const onWay = how => {
  globalThis[how]('resize', onWayResize, true);
  document[how]('scroll', onWayScroll, true);
  document[how]('visibilitychange', onWayHidden, true);
  document[how]('focusin', lookOnWay, true);
};
/** `checkCarry` runs at the end of it. */
export const lookOnWay = () => turn(() => {});

// Scrolling at the edges.

/** How fast something scrolls whose visible part goes `from` one place `to` another, in px per ms. */
export const speedAt = (at, from, to) => {
  const edge = Math.min(48, (to - from) / 5), part = distance => Math.max(Math.min((edge - distance) / edge, 1), 0);
  return edge > 0 ? 1.2 * (part(to - at) - part(at - from)) : 0;
};
/** Time passes. Gives what was scrolled: the innermost that can go on where the pointer is at an edge. */
export const carryAlong = ms => {
  const c = carrying._now;
  if (!c || c._chosen || c._ends) return;
  const x = Math.max(Math.min(c._pointer[0], innerWidth - .5), 0), y = Math.max(Math.min(c._pointer[1], innerHeight - .5), 0);
  for (const el of chain(document.elementFromPoint(x, y))) {
    const isPage = el === document.scrollingElement, { overflowX, overflowY } = getComputedStyle(el);
    if (!isPage && !/auto|scroll/.test(overflowX + overflowY)) continue;
    const r = isPage ? { left: 0, top: 0, right: innerWidth, bottom: innerHeight } : seenOf(el), speeds = [speedAt(x, r.left, r.right), speedAt(y, r.top, r.bottom)];
    if (!speeds[0] && !speeds[1]) continue;
    const by = speeds.map((speed, i) => c._left[i] + speed * Math.min(ms, 100)), whole = by.map(Math.trunc), old = [el.scrollLeft, el.scrollTop];
    el.scrollBy({ left: whole[0], top: whole[1], behavior: 'instant' });
    const isMoved = el.scrollLeft !== old[0] || el.scrollTop !== old[1];
    // One at its end leaves it to what is around it.
    if (!isMoved && (whole[0] || whole[1])) continue;
    c._left = by.map((x, i) => x - whole[i]);
    return isMoved ? el : undefined;
  }
  c._left = [0, 0];
};
export const scrollOn = (c, before) => requestAnimationFrame(time => {
  if (carrying._now !== c) return;
  carryAlong(time - before);
  scrollOn(c, time);
});

// Keys. Steps are the numbers of keys: 7 up, 8 down, 9 left, 10 right, 11 the first, 12 the last, 2 the next target, and 1 the one before.

/** `keydown`, before anybody else gets it. True if it is for what is carried. */
export const carryKey = e => {
  const c = carrying._now, key = keyNumber(e.key), isEnd = key === 1 || key === 3;
  if (!c || c._press && key !== 4) return false;
  // Shortcuts of the browser go on.
  if (!isEnd && (e.ctrlKey || e.metaKey)) return true;
  e.preventDefault();
  if (key === 4) endCarry(false);
  // The key that has picked it up may still be down.
  else if (isEnd && !e.repeat) {
    endCarry(true);
    // Some browsers click a button when Space goes up.
    addEventListener('keyup', e => e.preventDefault(), { capture: true, once: true });
  } else if (key === 2 || key > 6 && key < 13) turn(takeStep, c, key === 2 && e.shiftKey ? 1 : key);
  return true;
};
/** What keys pick up that nobody has used: Alt with an arrow takes what is around the focus one step on, and a grip is clicked. */
export const pickByKey = (e, el, key) => {
  const isAlone = !e.ctrlKey && !e.metaKey && !e.shiftKey, from = nearest(el, n => n._carries && carriedBy(n));
  if (e.altKey && isAlone && (key === 7 || key === 8) && from && !/^(input|textarea)$/.test(el.localName)) return pickUp(from, undefined, undefined, key), true;
  if (e.altKey || !isAlone || key !== 1 && key !== 3 || !el._grip || el._click || el.localName === 'button' || !pickedBy(el)) return false;
  if (!e.repeat) el.click();
  return true;
};
/** The targets that keys can go to, each with the handler that would take it. */
export const openTargets = c => c._rest._targets.filter(t => isHere(t._el) && !isDisabled(t._el) && !isBehind(t._el)).map(t => [t, fitOf(c, t)]).filter(([, fit]) => fit);
/** The place where it is. */
export const homeIn = c => {
  const open = openTargets(c), own = open.findLast(([, fit]) => fit._places?._home >= 0) || open.findLast(([t, fit]) => !fit._places && t._el.contains(c._item));
  return own && overOf(c, ...own, own[1]._places ? own[1]._places._home : 0);
};
/** The same place after `findPlaces`, if its target still takes it. */
export const chosenIn = c => {
  const { _el: el, _take: take, _before: before, _next: next } = c._chosen, own = openTargets(c).find(([t, fit]) => t._el === el && fit._take === take);
  if (!own) return;
  const places = own[1]._places, at = before && places ? places._items.findIndex(i => i._el === next) : places?._items.length;
  // The item behind it may be gone.
  return at < 0 ? overNear(c, ...own, cornerOf(c, places._list)) : overOf(c, ...own, at || 0);
};
/** The places on each line, in their order. A line ends where the next corner isn't further along. */
export const cornerLines = (corners, isBack) => {
  const lines = [];
  corners.forEach(([x], i) => {
    const last = i && corners[i - 1][0];
    i && (isBack ? x < last - .5 : x > last + .5) ? lines.at(-1).push(i) : lines.push([i]);
  });
  return lines;
};
/** Where a step goes to in a list. Nothing at its edge. */
export const stepInList = (corners, from, step, isBack) => {
  const lines = cornerLines(corners, isBack), i = lines.findIndex(line => line.includes(from)), line = lines[i];
  if (step === 11) return 0;
  if (step === 12) return corners.length - 1;
  if (step === 9 || step === 10) return line[line.indexOf(from) + (step === 10 === !isBack ? 1 : -1)];
  const next = step === 7 || step === 8 ? lines[i + (step === 8 ? 1 : -1)] : undefined, away = next?.map(i => Math.abs(corners[i][0] - corners[from][0]));
  return next?.[away.indexOf(Math.min(...away))];
};
/** How far it is from one box to another in the direction of a step. Nothing if the other isn't there. */
export const wayTo = (from, to, step) => {
  const gap = (a, b, x, y) => Math.max(x - b, a - y, 0), ahead = [from.top - to.bottom, to.top - from.bottom, from.left - to.right, to.left - from.right][step - 7];
  // They may touch, and rounding is worth less than a pixel.
  return ahead >= -1 ? Math.max(ahead, 0) + 2 * (step < 9 ? gap(from.left, from.right, to.left, to.right) : gap(from.top, from.bottom, to.top, to.bottom)) : undefined;
};
/** Where a step goes to from the place where it is now. */
export const placeAfter = (c, step) => {
  const open = openTargets(c), now = c._chosen || c._over, i = open.findIndex(([t, fit]) => t._el === now?._el && fit._take === now._take), nearestOf = (list, way) => {
    const ways = list.map(way), least = Math.min(...ways.filter(way => way !== undefined));
    return list[ways.indexOf(least)];
  };
  let to, corner = cornerOf(c);
  // It isn't over any target, so each key goes to the nearest one.
  if (i < 0) to = nearestOf(open, ([{ _whole: r }]) => Math.hypot(corner[0] - Math.max(Math.min(corner[0], r.right), r.left), corner[1] - Math.max(Math.min(corner[1], r.bottom), r.top)));
  else {
    const [t, fit] = open[i], places = fit._places;
    if (places) {
      const at = stepInList(places._corners, now._at, step, isMirrored(places._list));
      if (at !== undefined) return at === now._at ? undefined : overOf(c, t, fit, at);
      corner = places._corners[now._at] || corner;
    }
    if (step < 3) to = open.at((i + (step === 2 ? 1 : -1)) % open.length);
    else if (step < 11) to = nearestOf(open.filter(([other]) => other !== t), ([other]) => wayTo(t._whole, other._whole, step));
    if (to?.[0] === t) return;
  }
  return to && overNear(c, ...to, corner);
};
/** True if there was one. */
export const takeStep = (c, step) => {
  if (c._ends) return false;
  if (carrying._stale) lookAgain(c);
  const to = placeAfter(c, step);
  if (!to) return false;
  c._chosen = to;
  followCarry(c);
  // What a lazy list makes on the way can be higher than it thought.
  for (let round = 0; round < 3; round++) {
    (c._rooms.get(c._over?._list) || c._over?._el)?.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
    lookAgain(c);
    const r = c._over?._fit._places?._r;
    if (!r?._lazy) break;
    fillLazy(r, 0);
    lookAgain(c);
  }
  sayPlace(c);
  return true;
};

// What is said.

/** What a view is called: its label, or the texts in it. */
export const wordsIn = el => {
  const all = [], look = (n, isInside) => {
    if (isInside && (n._layer || n.inert || n.getAttribute('aria-hidden') === 'true')) return;
    if ([...n.childNodes].some(t => t.nodeType === 3 && t.data.trim())) all.push(n.textContent);
    else if (/^(img|svg)$/.test(n.localName)) all.push(n.getAttribute(n.localName === 'img' ? 'alt' : 'aria-label'));
    else for (const child of n.children) look(child, true);
  };
  look(el);
  return el.getAttribute('aria-label') || all.filter(text => text).join(' ');
};
/** Tells assistive technology where it would go: "Offline maps, In progress, 3/5". */
export const sayPlace = c => {
  if (!c._chosen) return;
  const { _el: el, _fit: { _places: places }, _at: at } = c._chosen;
  let number = at + 1, count = places?._corners.length;
  if (places?._r?._lazy) {
    // Also between items that don't exist.
    const r = places._r, own = r._in.find(b => elementsOf(b).includes(c._item)), away = own ? numberIn(r, own) : Infinity, next = places._items[at], n = r._lazy._items.length;
    count = n + (own ? 0 : 1);
    number = next ? numberIn(r, next._b) + (away < numberIn(r, next._b) ? 0 : 1) : count;
  }
  const words = [wordsIn(c._from), el.getAttribute('aria-label'), places && `${number}/${count}`].filter(word => word).join(', ');
  carrying._said.push([placing._window, words]);                 //?WINDOWS
  announce({ textContent: words }, true);
};
