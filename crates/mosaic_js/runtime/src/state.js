// `self.hovered`, `self.pressed` and `self.focused`: whether the pointer, a press or the focus is somewhere in the root view of a component. The browser knows it
// only for style sheets, so it is followed here.
import { chain } from './event.js';
import { gone, mark, turn } from './tree.js';

/** Who asks, and the elements that it is about: under the pointer, pressed by each pointer, and with the focus. */
export const asking = { _all: new Set, _over: null, _down: new Map, _focus: null };

/** The cells of an instance. All of them have the bit `bit`. */
export const statesOf = (o, bit) => {
  if (!asking._on) {
    asking._on = true;
    // Before the program hears of these events.
    const follow = (type, change) => document.addEventListener(type, e => { change(e), lookForStates() }, true), end = e => { asking._down.delete(e.pointerId) };
    follow('pointerover', e => { if (e.pointerType !== 'touch') asking._over = e.target });
    follow('pointerout', e => { if (!e.relatedTarget) asking._over = null });
    follow('pointerdown', e => { if (!e.button) asking._down.set(e.pointerId, e.target) });
    follow('pointerup', end);
    follow('pointercancel', end);
    follow('focusin', e => { asking._focus = e.target });
    // A window that isn't in front keeps the focus for later.
    follow('focusout', e => { if (e.relatedTarget || document.hasFocus()) asking._focus = e.relatedTarget });
  }
  const is = o._is = { _bit: bit, _hovered: false, _pressed: false, _focused: false };
  asking._all.add(o);
  gone(o, () => asking._all.delete(o));
  return is;
};

/** Tells those for which something is different now, all in one turn. */
export const lookForStates = () => {
  const found = [];
  for (const o of asking._all) {
    const el = rootNodeOf(o), is = o._is, isIn = target => !!el && chain(target).includes(el);
    const next = {
      _hovered: isIn(asking._over) || !!el?.hasAttribute('data-over'),
      // Once a view has claimed a press, only that view is pressed.
      _pressed: [...asking._down.values()].some(isIn) && !el.parentNode.closest?.('[data-held]') && !el.querySelector('[data-held]'),
      _focused: isIn(asking._focus),
    };
    if (Object.keys(next).some(name => is[name] !== next[name])) found.push([o, next]);
  }
  if (found.length) turn(() => found.forEach(([o, next]) => { Object.assign(o._is, next), mark(o, o._is._bit) }));
};
/** The element of the root view, if there is one now. What can change begins with a comment. */
export const rootNodeOf = o => {
  for (let n = o._n; n; n = n === o._e || !o._e ? null : n.nextSibling) if (n.nodeType === 1) return n;
};
