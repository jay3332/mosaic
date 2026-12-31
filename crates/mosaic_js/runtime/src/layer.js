// `Layer`: an element with `popover=manual`, where it is written. The browser shows it above everything else. A modal one is a `<dialog>`, but `showModal` doesn't open
// it, because then nothing in front of it could be used. A wall behind it catches what a pointer does, and the focus is kept inside from here.
import { now, turn, undo } from './tree.js';
import { spot, choose } from './block.js';
import { waits } from './task.js';
import { nearest, isHere, isMirrored, mouseNow, noteMouse, on, press } from './event.js';
import { focusNear, setFocused, stopsIn } from './focus.js';
import { caretBox } from './field.js';
import { play } from './motion.js';
import { sizeOf } from './scroll.js';
import { appendWall, focusOfPage, guests, holdPage, isOnTop, isOutside } from './part.js';

/** The layers that are shown, the last in front. */
export const layers = [];
/**
 * `_sizes` and `_runs`: what makes layers follow their own size, and views that they are beside, however those move. `_made`: how many there were. `_moves`: they are
 * put into another order, in which the focus moves without a reason.
 */
export const placing = { _sizes: undefined, _runs: false, _made: 0, _moves: false, _window: undefined };
/** Whether a layer is beside its parent, and not in the window or where the pointer was. */
export const isBeside = ({ _anchor: anchor }) => anchor > 6 && anchor < 14;
export const placeAll = () => {
  if (placing._runs = layers.some(el => isBeside(el._layer))) placeLayers(), requestAnimationFrame(placeAll);
};
/**
 * Shows a new layer. `at` is `{ _anchor, _gap, _dismiss, _z }`: a number of the std's `Anchor`, px, a handler or nothing, and an integer or nothing. The program
 * changes it when they change, and calls `orderLayers` for `_z`. For `.caret`, `_caret` is true, and `_anchor` is that of `.below`. `o` is the owner that is
 * removed together with it.
 */
export const openLayer = (o, el, at, shown, hidden) => {
  let back, isHint;                                                                               //?STACK
  el._layer = at;
  at._point = pointed._at;                                      //?POINTER
  now._first.push([0, () => {
    if (!el.isConnected) return;
    back = document.activeElement;                                                                //?STACK
    if (back === document.body) back = focusOfPage();             //?GUEST
    at._home = back;                                              //?GUEST
    isHint = el.parentNode._hint?._in[0]?._n === el;                                              //?STACK
    if (at._wall) appendWall(el, at._wall);                       //?GUEST
    // Layers inside of it were ready before it, and are in front of it.
    const inside = layers.filter(n => el.contains(n)).sort((a, b) => a._layer._nr - b._layer._nr), numbers = [...inside.map(n => n._layer._nr), ++placing._made];   //?STACK
    [el, ...inside].forEach((n, i) => { n._layer._nr = numbers[i] });                             //?STACK
    layers.push(el);
    orderLayers();                                                                                //?STACK
    if (!at._shown) el.showPopover();
    shown?.();
    placeLayer(el);
    (placing._sizes ||= new ResizeObserver(placeLayers)).observe(el);
    if (!placing._runs) placeAll();
  }]);
  undo(o, () => {
    const focus = document.activeElement;                                                         //?STACK
    const i = layers.indexOf(el);
    if (i < 0) return;
    layers.splice(i, 1);
    placing._sizes.unobserve(el);
    hidden?.();
    holdPage();                                                   //?GUEST
    back = at._home;                                              //?GUEST
    // The page can open one of another element from this one, and close this one first.   //?GUEST
    for (const { _layer: on } of layers) if (el.contains(on._home)) on._home = back;   //?GUEST
    if (guests._goes || focus === document.body && focusOfPage() !== focus) return;   //?GUEST
    // A hint closes while the focus is on its way to another view, and nothing has it.             //?STACK
    if (back?.isConnected && (el.contains(focus) || focus === document.body && !isHint)) back.focus({ preventScroll: true });   //?STACK
  });
};
/**
 * Sorts the layers by `z`, and those with the same one in the order in which they were made. One inside of another is never behind that. Browsers only know the order
 * in which they were shown, so what belongs in front of a new one, or of one that is `changed`, is shown again.
 */
export const orderLayers = changed => {
  const old = layers.slice(), z = el => {
    let z = -Infinity;
    for (; el; el = el.parentNode) if (el._layer) z = Math.max(z, el._layer._z || 0);
    return z;
  }, nodes = el => el._layer._wall ? [el._layer._wall, el] : [el];
  layers.sort((a, b) => z(a) - z(b) || a._layer._nr - b._layer._nr);
  const from = layers.findIndex((el, i) => el !== old[i] || !el._layer._shown || el === changed), late = from < 0 ? [] : layers.slice(from), again = late.filter(el => el._layer._shown);
  let focus = document.activeElement;
  placing._moves = !!again[0];
  again.forEach(el => nodes(el).forEach(n => n.hidePopover()));
  late.forEach(el => {
    nodes(el).forEach(n => n.showPopover());
    // The browser moves the focus into a dialog each time. Only the first time is meant, and not behind another one.
    let isMeant = !el._layer._shown;
    isMeant &&= !isBehind(document.activeElement);                                                //?MODAL
    if (isMeant) focus = document.activeElement;
    el._layer._shown = true;
  });
  if (!placing._moves) return;
  if (document.activeElement !== focus) focus === document.body ? document.activeElement.blur() : focus.focus({ preventScroll: true });
  placing._moves = false;
  setFocused(focus === document.body ? undefined : focus);      //?FOCUS
};
/** Makes a layer modal, before or after it is shown. */
export const addWall = (el, at) => {
  const wall = at._wall = document.createElement('div');
  at._modal = true;
  wall.popover = 'manual';
  wall.style.cssText = 'inset:0;width:auto;height:auto;margin:0;border:0;padding:0;background:none';
  el.setAttribute('aria-modal', true);
  document.body.append(wall);
};
/** An element was moved in the page, and the browser has closed its layers. It shows them again, as if they were new. */
export const showMoved = root => {
  const moved = layers.filter(el => root.contains(el) && !el.matches(':popover-open'));
  moved.forEach(el => { el._layer._shown = false });
  if (moved[0]) orderLayers();
};
/** What a modal layer needs while it is shown. */
export const guard = el => {
  on('focusin', keepInside);
  holdPage();                                                     //?GUEST
  watchBack(el);
};
/** The same for one with `modal: true`, which is a `<dialog>`. */
export const openModal = (o, el, at) => {
  const scrim = { pseudoElement: '::backdrop' };
  el.popover = 'manual';
  addWall(el, at);
  openLayer(o, el, at, () => {
    guard(el);
    if (el._enter) play(el, { opacity: 0 }, {}, el._enter._motion, scrim);
  }, () => {
    at._back?.destroy();
    // While it goes away, it doesn't block the page.
    if (el._exit) play(el, {}, { opacity: 0 }, el._exit._motion, { ...scrim, fill: 'forwards' });
  });
  undo(o, () => at._wall.remove());
};
/** For a `modal` that changes. The program calls `setModal` before this, and each time it has changed. */
export const openEither = (o, el, at) => {
  openLayer(o, el, at, () => at._modal && guard(el), () => at._back?.destroy());
  undo(o, () => at._wall?.remove());
};
export const setModal = (el, at, is) => {
  if (!at._modal === !is) return;
  if (is) {
    addWall(el, at);
    if (at._shown) guard(el), orderLayers(el);
    return;
  }
  at._modal = false;
  holdPage();                                                     //?GUEST
  at._wall.remove();
  at._wall = undefined;
  at._back?.destroy();
  el.removeAttribute('aria-modal');
};
/** Phones have a button to go back, which closes something first, and the program decides what. Where the browser doesn't tell, there is only the key. */
export const watchBack = el => {
  if (!globalThis.CloseWatcher) return;
  const watcher = el._layer._back = new CloseWatcher();
  watcher.onclose = () => {
    if (!layers.includes(el)) return;
    if (!isOnTop(el)) return watchBack(el);                       //?GUEST
    dismissTop();
    if (layers.includes(el)) watchBack(el);
  };
};
/** The layers of the window that is in front. Only a test has several. */
export const layersHere = () => {
  let all = layers;
  if (placing._window) all = all.filter(el => placing._window.contains(el));    //?WINDOWS
  return all;
};
/** The modal layer in front and those that lie in front of it, or nothing without one. */
export const frontLayers = () => {
  const all = layersHere(), i = all.findLastIndex(el => el._layer._modal);
  return i < 0 ? [] : all.slice(i);
};
/** The layer that an element is in, which can be the element, or null. */
export const layerOf = el => nearest(el, n => n._layer) || null;
/** Whether an element is behind a modal layer, where nothing can be used. */
export const isBehind = el => {
  const front = frontLayers();
  return !!front[0] && !front.includes(layerOf(el));
};
/** For `focusin`: something behind a modal layer got the focus from the browser's own controls, or from assistive technology. */
export const keepInside = e => {
  if (placing._moves || !isBehind(e.target)) return;
  e.target.blur();
  stopsIn(frontLayers())[0]?.focus();
};
/** Tab goes around in the modal layer in front and what lies in front of it. True when it did. Where the browser goes to the same view, it does: it knows more, such as frames. */
export const tabAround = back => {
  const front = frontLayers(), list = stopsIn(front), from = document.activeElement, i = list.indexOf(from), to = back ? list.at(i < 0 ? -1 : i - 1) : list[(i + 1) % list.length];
  if (!front[0] || i >= 0 && front.find(el => el.contains(from)).contains(to) && from.compareDocumentPosition(to) & (back ? 2 : 4)) return false;
  // The text of a field is selected, as after any Tab.
  if (to) focusNear(to), to.select?.();
  return true;
};
/** The layer in front that takes keys. A tooltip doesn't. */
export const frontLayer = () => layersHere().findLast(el => el._layer._dismiss || el._layer._modal);
/** Asks it to close. True when there is one. */
export const dismissTop = () => {
  const el = frontLayer();
  // An `inert` one can't be used, and keeps everybody from what is behind it all the same.
  if (el?._layer._dismiss && isHere(el)) turn(el._layer._dismiss);
  return !!el;
};
/** Where the pointer went down last, and the layers that were there then: the same press doesn't close one that it opens. */
export const pointed = { _target: undefined, _at: { x: 0, y: 0 }, _layers: [] };
export const onPointed = e => {
  pointed._target = e.target;
  pointed._layers = layers.slice();
  pointed._at = { x: e.clientX, y: e.clientY };
};
/** For `click` on the document, in the capture phase: closes layers that a press began and ended outside of. What a layer is beside counts as inside, unless that is modal. */
export const onClickOutside = e => {
  if (!e.detail) return;
  if (press._over) return;                                      //?PRESS
  // Nothing of the page is beside the wall, so this is in front of it.   //?GUEST
  if (frontLayers()[0] && isOutside(e)) return;                 //?GUEST
  // The browser gives the click to what is around both ends of the press, so that doesn't say where it ended.
  const end = document.elementFromPoint?.(e.clientX, e.clientY) || e.target;
  let closed = false;
  for (const el of layersHere().filter(el => pointed._layers.includes(el)).reverse()) {
    const { _dismiss: dismiss, _modal: modal } = el._layer, home = !modal && isBeside(el._layer) ? el.parentNode : el;
    if (home.contains(end) || home.contains(pointed._target) || modal && closed) break;
    if (dismiss && isHere(el)) turn(dismiss), closed = true;
    if (modal) break;
  }
};

/** Puts layers where they belong: at the end of a turn, when the window or their size changes, and before each frame if they are beside something. */
export const placeLayers = () => layers.forEach(placeLayer);
export const placeLayer = el => {
  const { _anchor: anchor, _gap: gap } = el._layer, { clientWidth: w, clientHeight: h } = document.documentElement, set = (name, value) => {
    if (el.style.getPropertyValue(name) !== value) el.style.setProperty(name, value);
  };
  let { left, right, top, bottom, width, height } = el.parentNode.getBoundingClientRect(), flipped = false;
  if (el._layer._caret) ({ left, right, top, bottom } = caretBox(el.parentNode) || { left, right, top, bottom });      //?CARET
  // Percentages are of the parent, or else of what the style sheet says.
  const beside = isBeside(el._layer);
  set('--aw', beside ? width + 'px' : '');
  set('--ah', beside ? height + 'px' : '');
  const [wide, tall] = sizeOf(el), mirrored = isMirrored(el.parentNode);
  if (anchor === 14) left = right = el._layer._point.x, top = bottom = el._layer._point.y;                              //?POINTER
  if (mirrored) [left, right] = [w - right, w - left];
  // Along an axis, `from` and `to` are the edges of the parent. In the window: middle, start, end. With the parent: start, end, center. Beside it: after, before.
  const place = (how, from, to, length, limit) => {
    let at = { m: (limit - length) / 2, s: gap, e: limit - length - gap, S: from, E: to - length, C: (from + to - length) / 2 }[how];
    if (at === undefined) {
      const rooms = [from - gap, limit - to - gap], after = +(how === 'a');
      flipped = length > rooms[after] && rooms[1 - after] > rooms[after];
      at = after ^ flipped ? to + gap : from - gap - length;
    }
    return Math.max(Math.min(at, limit - length), 0);
  }, [x, y] = 'mmmsmesmemeeesSaEaCaSbCbaSbSaSssse'.slice(anchor * 2);
  const start = place(x, left, right, wide, w);
  set('left', (mirrored ? w - wide - start : start) + 'px');
  set('top', place(y, top, bottom, tall, h) + 'px');
  el.toggleAttribute('data-flipped', flipped);
  if (el._layer._modal) holdPage();                             //?GUEST
};

// `hover_only`: a block that is there only while the pointer rests on what it is attached to, or while that has the focus because somebody has brought it there.
/** `_kept`: whether the pointer is on the hint. `_left`: what had the focus when the window lost the keyboard. `_rests`: the last event of the mouse, if the focus has brought the hint. */
export const hints = { _on: null, _stop: undefined, _kept: false, _left: undefined, _rests: undefined };
/** `make` makes the layer, the last child of `anchor`. Gives the place, for updates with `choose(r, r._v, d)`. */
export const hint = (up, anchor, make) => anchor._hint = spot(up, undefined, anchor, [make]);
/** The same for the outermost view of a block, whose parent is known when the block is in the page. `at` is a node that stays in its place. */
export const hintNear = (up, at, make) => {
  const r = spot(up, at, undefined, [make]);
  now._first.push([0, () => { if (at.isConnected) at.parentNode._hint = r }]);
  return r;
};
/**
 * Whether the pointer is on the hint, or in the gap between it and what it is attached to: the other sides lead nowhere. What is behind the hint gets the
 * events, because nobody can press it. One that comes may still be a little smaller, and so 2px further away.
 */
export const isOnHint = e => {
  const at = hints._on, el = at?._hint._v === 0 && isHere(at) && at._hint._in[0]?._n;
  if (!el?._layer) return false;
  const a = at.getBoundingClientRect(), b = el.getBoundingClientRect(), near = by => by >= 0 && by <= (el._layer._gap || 0) + 2,
    reached = (p, start, end, before, after) => p >= (near(start - before) ? before : start) && p <= (near(after - end) ? after : end);
  return reached(e.clientX, b.left, b.right, a.right, a.left) && reached(e.clientY, b.top, b.bottom, a.bottom, a.top);
};
/** For `keydown`, before anything else hears of it: Escape closes the hint alone. */
export const onHintKey = e => {
  if (e.key !== 'Escape' || e.isComposing || hints._on?._hint._v !== 0 || !isHere(hints._on)) return;
  e.preventDefault(), e.stopImmediatePropagation(), onHint(e);
};
/** For `pointerover`, `pointerout`, `focusin`, `focusout` and `pointerdown` on the document, and `pointermove` once the pointer was on a hint. */
export const onHint = e => {
  const { type } = e, moves = type === 'pointermove', points = (moves || type === 'pointerover') && e.pointerType !== 'touch';
  if (type === 'pointerover') noteMouse(e);
  if (moves && !hints._kept) return;
  // Views can come under a mouse that rests, as when Tab scrolls or a dialog opens. That closes nothing for somebody who uses the keys. Where it is may only be known now.
  const { _rests: rests } = hints;
  if (points && rests && !(Math.hypot(rests.clientX - e.clientX, rests.clientY - e.clientY) >= 1)) {
    hints._rests = e, hints._kept = false;
    return;
  }
  hints._kept = points && isOnHint(e);
  if (hints._kept) return on('pointermove', onHint);
  if (guests._focuses && type === 'focusin') hints._left = e.target;                                                //?GUEST
  // In a turn it is the program that moves the focus, or a layer that comes or goes. And nobody has moved it when the window gets the keyboard back.
  const inside = points || type === 'focusin' && !now._busy && e.target !== hints._left && e.target.matches(':focus-visible'),
    node = inside ? nearest(e.target, n => n._hint) : type === 'pointerout' && e.relatedTarget ? hints._on : null;
  if (type === 'focusin') hints._left = undefined;
  if (type === 'focusout' && document.activeElement === e.target) hints._left = e.target;
  if (node === hints._on) return;
  hints._stop?.();
  const old = hints._on;
  hints._on = node;
  hints._rests = node && type === 'focusin' ? mouseNow._last || e : undefined;
  if (old && isHere(old) && !old._hint._v) turn(choose, old._hint, 1, 0);
  if (node) hints._stop = waits._after(type === 'focusin' ? 0 : 400, () => {
    if (isHere(node)) document.addEventListener('keydown', onHintKey, true), choose(node._hint, 0, 0);
  });
};
