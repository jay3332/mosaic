// `Layer`: an element with `popover=manual`, or a `<dialog>` for modal ones, where it is written. The browser shows both above everything else.
import { now, turn, gone } from './tree.js';
import { spot, choose } from './block.js';
import { after } from './task.js';
import { nearest, isHere, isMirrored, press } from './event.js';
import { play } from './motion.js';
import { sizeOf } from './scroll.js';

/** The layers that are shown, the last in front. */
export const layers = [];
/** What makes layers follow their own size, and views that they are beside, however those move. */
export const placing = { _sizes: undefined, _runs: false };
/** Whether a layer is beside its parent, and not in the window or where the pointer was. */
export const isBeside = ({ _anchor: anchor }) => anchor > 6 && anchor < 14;
export const placeAll = () => {
  if (placing._runs = layers.some(el => isBeside(el._layer))) placeLayers(), requestAnimationFrame(placeAll);
};
/**
 * Shows a new layer. `at` is `{ _anchor, _gap, _dismiss }`: a number of the std's `Anchor`, px, and a handler or nothing. The program changes it when they change.
 * `o` is the owner that is removed together with it.
 */
export const openLayer = (o, el, at, show, hide) => {
  let back;
  el._layer = at;
  at._point = pointed._at;
  now._first.push([0, () => {
    if (!el.isConnected) return;
    back = document.activeElement;
    show ? show(el, at) : el.showPopover();
    layers.push(el);
    placeLayer(el);
    (placing._sizes ||= new ResizeObserver(placeLayers)).observe(el);
    if (!placing._runs) placeAll();
  }]);
  gone(o, () => {
    const i = layers.indexOf(el), focus = document.activeElement;
    if (i < 0) return;
    layers.splice(i, 1);
    placing._sizes.unobserve(el);
    hide?.(el);
    if (back?.isConnected && (el.contains(focus) || focus === document.body)) back.focus({ preventScroll: true });
  });
};
/** The same for one with `modal: true`, which is a `<dialog>`. */
export const openModal = (o, el, at) => {
  at._modal = true;
  openLayer(o, el, at, showModal, hideModal);
};
export const showModal = (el, at) => {
  el.showModal();
  el.addEventListener('cancel', e => {
    if (e.target !== el) return;
    e.preventDefault();
    if (layers.at(-1) === el) dismissTop();
  });
  // A browser that is asked to go back twice doesn't ask any more, but the program still decides.
  el.addEventListener('close', () => {
    if (layers.includes(el) && at._dismiss) turn(at._dismiss);
    if (layers.includes(el)) el.showModal();
  });
  if (el._enter) play(el, { opacity: 0 }, {}, el._enter._motion, { pseudoElement: '::backdrop' });
};
export const hideModal = el => {
  el.close();
  if (!el._exit) return;
  // While it goes away it is shown without blocking the page.
  el.popover = 'manual';
  el.showPopover();
  play(el, {}, { opacity: 0 }, el._exit._motion, { pseudoElement: '::backdrop', fill: 'forwards' });
};
/** The layer in front that takes keys. A tooltip doesn't. */
export const frontLayer = () => layers.findLast(el => el._layer._dismiss || el._layer._modal);
/** Asks it to close. True when there is one. */
export const dismissTop = () => {
  const el = frontLayer();
  if (el?._layer._dismiss) turn(el._layer._dismiss);
  return !!el;
};
/** Where the pointer went down last. */
export const pointed = { _target: undefined, _at: { x: 0, y: 0 } };
export const onPointed = e => {
  pointed._target = e.target;
  pointed._at = { x: e.clientX, y: e.clientY };
};
/** For `click` on the document, in the capture phase: closes layers that the press and the click were outside of. What a layer is beside counts as inside, unless that is modal. */
export const onClickOutside = e => {
  if (!e.detail) return;
  if (press._over) return;                                      //?PRESS
  let closed = false;
  for (const el of layers.slice().reverse()) {
    const { _dismiss: dismiss, _modal: modal } = el._layer, home = !modal && isBeside(el._layer) ? el.parentNode : el;
    if (within(home, e.target, e.clientX, e.clientY) || within(home, pointed._target, pointed._at.x, pointed._at.y) || modal && closed) break;
    if (dismiss) turn(dismiss), closed = true;
    if (modal) break;
  }
};
/** A click on the scrim has the dialog itself as its target. */
export const within = (el, target, x, y) => {
  const r = el.getBoundingClientRect();
  return el.contains(target) && (target !== el || el.localName !== 'dialog' || x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
};

/** Puts layers where they belong: at the end of a turn, when the window or their size changes, and before each frame if they are beside something. */
export const placeLayers = () => layers.forEach(placeLayer);
export const placeLayer = el => {
  const { _anchor: anchor, _gap: gap, _point: point } = el._layer, { clientWidth: w, clientHeight: h } = document.documentElement, set = (name, value) => {
    if (el.style.getPropertyValue(name) !== value) el.style.setProperty(name, value);
  };
  let { left, right, top, bottom, width, height } = el.parentNode.getBoundingClientRect(), flipped = false;
  // Percentages are of the parent, or else of what the style sheet says.
  const beside = isBeside(el._layer);
  set('--aw', beside ? width + 'px' : '');
  set('--ah', beside ? height + 'px' : '');
  const [wide, tall] = sizeOf(el);
  if (anchor === 14) left = right = point.x, top = bottom = point.y;
  if (isMirrored()) [left, right] = [w - right, w - left];
  // Along an axis, `from` and `to` are the edges of the parent. In the window: middle, start, end. With the parent: start, end, center. Beside it: after, before.
  const place = (how, from, to, length, limit) => {
    let at = { m: (limit - length) / 2, s: gap, e: limit - length - gap, S: from, E: to - length, C: (from + to - length) / 2 }[how];
    if (at === undefined) {
      const rooms = [from - gap, limit - to - gap], after = +(how === 'a');
      flipped = length > rooms[after] && rooms[1 - after] > rooms[after];
      at = after ^ flipped ? to + gap : from - gap - length;
    }
    return Math.max(Math.min(at, limit - length), 0) + 'px';
  }, [x, y] = 'mmmsmesmemeeesSaEaCaSbCbaSbSaS'.slice(anchor * 2);
  set('inset-inline-start', place(x, left, right, wide, w));
  set('top', place(y, top, bottom, tall, h));
  el.toggleAttribute('data-flipped', flipped);
};

// `hover_only`: a block that is there only while the pointer rests on what it is attached to, or that has the keyboard focus.
export const hints = { _on: null, _stop: undefined };
/** `make` makes the layer, the last child of `anchor`. Gives the place, for updates with `choose(r, r._v, d)`. */
export const hint = (up, anchor, make) => anchor._hint = spot(up, undefined, anchor, [make]);
/** For `pointerover`, `pointerout`, `focusin`, `focusout` and `pointerdown` on the document. */
export const onHint = e => {
  const inside = e.type === 'pointerover' && e.pointerType !== 'touch' || e.type === 'focusin' && e.target.matches(':focus-visible'),
    node = inside ? nearest(e.target, n => n._hint) : e.type === 'pointerout' && e.relatedTarget ? hints._on : null;
  if (node === hints._on) return;
  hints._stop?.();
  const old = hints._on;
  hints._on = node;
  if (old && isHere(old) && !old._hint._v) turn(choose, old._hint, 1, 0);
  if (node) hints._stop = after(e.type === 'focusin' ? 0 : 400, () => { if (isHere(node)) choose(node._hint, 0, 0) });
};
