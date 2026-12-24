// `Layer`: an element with `popover`, or a `<dialog popover>` for modal ones, where it is written. The browser shows both above everything else.
import { now, turn, gone } from './tree.js';
import { spot, choose } from './block.js';
import { after } from './task.js';
import { chain, isHere, isMirrored, press } from './event.js';
import { play } from './motion.js';

/** The layers that are shown, the last in front. */
export const layers = [];
/**
 * Shows a new layer. `at` is `{ _anchor, _gap, _modal, _dismiss }`: numbers of the std's `Anchor` and px. The program changes it when they change.
 * `o` is the owner that is removed together with it.
 */
export const openLayer = (o, el, at) => {
  let back;
  el._layer = at;
  at._point = pointed._at;
  now._first.push([0, () => {
    if (!el.isConnected) return;
    back = document.activeElement;
    at._modal ? el.showModal() : el.showPopover();
    el.addEventListener('cancel', e => {
      if (e.target !== el) return;
      e.preventDefault();
      if (layers.at(-1) === el) dismissTop();
    });
    layers.push(el);
    placeLayer(el);
    if (at._modal && el._enter) play(el, [{ opacity: 0 }, {}], el._enter._motion, { pseudoElement: '::backdrop' });
  }]);
  gone(o, () => {
    const i = layers.indexOf(el), focus = document.activeElement;
    if (i < 0) return;
    layers.splice(i, 1);
    if (at._modal) {
      el.close();
      if (el._exit) {
        // While it goes away it is shown without blocking the page.
        el.showPopover();
        play(el, [{}, { opacity: 0 }], el._exit._motion, { pseudoElement: '::backdrop', fill: 'forwards' });
      }
    }
    if (back?.isConnected && (el.contains(focus) || focus === document.body)) back.focus({ preventScroll: true });
  });
};
/** Asks the layer in front to close. True when there is one that can. */
export const dismissTop = () => {
  const el = layers.findLast(el => el._layer._dismiss || el._layer._modal);
  if (el?._layer._dismiss) turn(el._layer._dismiss);
  return !!el;
};
/** Where the pointer went down last. */
export const pointed = { _target: undefined, _at: { x: 0, y: 0 } };
export const onPointed = e => {
  pointed._target = e.target;
  pointed._at = { x: e.clientX, y: e.clientY };
};
/** For `click` on the document, in the capture phase: closes layers that the press and the click were outside of. What a layer is attached to counts as inside. */
export const onClickOutside = e => {
  if (!e.pointerType) return;
  if (press._over) return;                                      //?PRESS
  let closed = false;
  for (const el of layers.slice().reverse()) {
    const { _dismiss: dismiss, _modal: modal } = el._layer, inside = target => modal ? within(el, target, e) : el.parentNode.contains(target);
    if (inside(e.target) || inside(pointed._target) || modal && closed) break;
    if (dismiss) turn(dismiss), closed = true;
    if (modal) break;
  }
};
/** A click on the scrim has the dialog itself as its target. */
export const within = (el, target, { clientX, clientY }) => {
  const r = el.getBoundingClientRect();
  return el.contains(target) && (target !== el || clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom);
};

/** Puts layers where they belong: at the end of a turn, when something scrolls and when the window changes. */
export const placeLayers = () => layers.forEach(placeLayer);
export const placeLayer = el => {
  const { _anchor: anchor, _gap: gap, _point: point } = el._layer, { clientWidth: w, clientHeight: h } = document.documentElement, mirror = isMirrored(), set = (name, value) => {
    if (el.style.getPropertyValue(name) !== value) el.style.setProperty(name, value);
  };
  let { left, right, top, bottom, width, height } = el.parentNode.getBoundingClientRect(), x = point.x;
  set('--aw', (anchor < 7 ? w : width) + 'px');
  set('--ah', (anchor < 7 ? h : height) + 'px');
  if (mirror) [left, right, x] = [w - right, w - left, w - x];
  const wide = el.offsetWidth, tall = el.offsetHeight;
  let flipped = false;
  const beside = (after, from, to, length, limit) => {
    const before = from - gap, behind = limit - to - gap, room = after ? behind : before, other = after ? before : behind;
    flipped = length > room && other > room;
    return after !== flipped ? to + gap : before - length;
  };
  const middle = [(w - wide) / 2, (h - tall) / 2], end = [w - wide - gap, h - tall - gap], below = after => beside(after, top, bottom, tall, h), center = left + (width - wide) / 2;
  const [toX, toY] = [
    () => middle,
    () => [middle[0], gap],
    () => [middle[0], end[1]],
    () => [gap, middle[1]],
    () => [end[0], middle[1]],
    () => end,
    () => [end[0], gap],
    () => [left, below(true)],
    () => [right - wide, below(true)],
    () => [center, below(true)],
    () => [left, below(false)],
    () => [center, below(false)],
    () => [beside(true, left, right, wide, w), top],
    () => [beside(false, left, right, wide, w), top],
    () => [beside(true, x, x, wide, w), point.y],
  ][anchor]();
  set('inset-inline-start', Math.max(Math.min(toX, w - wide), 0) + 'px');
  set('top', Math.max(Math.min(toY, h - tall), 0) + 'px');
  el.toggleAttribute('data-flipped', flipped);
};

// `hover_only`: a block that is there only while the pointer rests on what it is attached to, or that has the keyboard focus.
export const hints = { _on: undefined, _stop: undefined };
/** `make` makes the layer, the last child of `anchor`. Gives the place, for updates with `choose(r, r._v, d)`. */
export const hint = (up, anchor, make) => anchor._hint = spot(up, undefined, anchor, [make]);
/** For `pointerover`, `pointerout`, `focusin`, `focusout` and `pointerdown` on the document. */
export const onHint = e => {
  const inside = e.type === 'pointerover' && e.pointerType !== 'touch' || e.type === 'focusin' && e.target.matches(':focus-visible'),
    node = inside ? chain(e.target).find(n => n._hint) : e.type === 'pointerout' && e.relatedTarget ? hints._on : undefined;
  if (node === hints._on) return;
  hints._stop?.();
  const old = hints._on;
  hints._on = node;
  if (old && isHere(old) && !old._hint._v) turn(choose, old._hint, 1, 0);
  if (node) hints._stop = after(e.type === 'focusin' ? 0 : 400, () => { if (isHere(node)) choose(node._hint, 0, 0) });
};
