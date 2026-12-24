// Facts about the surroundings, as cells that components follow, and the theme.
import { child, notify, top, turn } from './tree.js';

/** Follows cells of a service, a context or the surroundings: when those in `mask` change, `bit` of `o` is marked. */
export const follow = (o, from, mask, bit) => {
  const f = { _o: o, _from: from, _mask: mask, _bit: bit };
  (from._subs ||= new Set).add(f);
  (o._follows ||= []).push(f);
  return from;
};
/** `provide context = value { … }`: `at` is the owner of the block. Consumers find `{ _v }` under the name of the context. */
export const provide = (at, name, value) => {
  const holder = { _v: value, _subs: undefined };
  at._scope = { __proto__: at._scope, [name]: holder };
  return holder;
};
export const setContext = (holder, value) => {
  if (holder._v !== value) {
    holder._v = value;
    notify(holder, 1);
  }
};
/**
 * `provide s = Impl(…) { … }`, and with `top` what `app` gives. `makes` has a function for each service, which gets the owner. An implementation is made when it
 * is first needed, in the owner of the block, before its views. It sees the others in `makes`, and for the service that it implements the one outside.
 */
export const serve = (at, makes) => {
  const level = at._scope = { __proto__: at._scope };
  Object.keys(makes).forEach(name => {
    const up = child(at);
    let made;
    up._scope = { __proto__: level, [name]: level[name] };
    level[name] = () => made ||= makes[name](up);
  });
};
/** A service in the scope of `o`, or the default one. Those come first in the tree, in the order in which they are made. */
export const service = (o, name, make) => (o._scope[name] || (top._made[name] ||= keepService(make)))();
export const keepService = make => {
  const made = make(top);
  top._in.splice(top._services++, 0, top._in.pop());
  return () => made;
};

/** Bits of the cells: 1 `window.width`, 2 `window.height`, 4 `dark`, 8 `reduced_motion`, 16 `direction`. */
export const around = { _on: false, _subs: undefined, _width: 0, _height: 0, _dark: false, _less: false, _mirrored: false };
/** Gives the cells, and starts to look after them. */
export const surroundings = () => {
  if (!around._on) {
    around._on = true;
    lookAround();
    const again = () => turn(lookAround);
    addEventListener('resize', again);
    ['(prefers-color-scheme:dark)', '(prefers-reduced-motion:reduce)'].forEach(q => matchMedia(q).addEventListener('change', again));
    new MutationObserver(again).observe(document.documentElement, { attributeFilter: ['dir', 'data-dark'] });
  }
  return around;
};
export const lookAround = () => {
  let changed = 0;
  Object.entries({
    _width: innerWidth,
    _height: innerHeight,
    _dark: isDark(),
    _less: matchMedia('(prefers-reduced-motion:reduce)').matches,
    _mirrored: document.dir === 'rtl',
  }).forEach(([name, value], i) => {
    if (around[name] !== value) around[name] = value, changed |= 1 << i;
  });
  notify(around, changed);
};
export const isDark = () => document.documentElement.dataset.dark ? document.documentElement.dataset.dark === '1' : matchMedia('(prefers-color-scheme:dark)').matches;
/** True or false for a dark or light theme, `undefined` for the choice of the device. */
export const setDark = dark => {
  const { dataset } = document.documentElement;
  if (dark === undefined) delete dataset.dark;
  else dataset.dark = dark ? '1' : '0';
};
/** For programs with several themes, whose tokens are under `[data-theme=…]`. */
export const setTheme = name => { document.documentElement.dataset.theme = name };

/** Says the text of a `live` view that has just appeared: assistive technology only notices changes in places that it knows already. */
export const announce = (el, urgent) => {
  const id = urgent ? 'say-now' : 'say';
  let place = document.getElementById(id);
  if (!place) {
    place = document.body.appendChild(document.createElement('div'));
    place.id = id;
    place.ariaLive = urgent ? 'assertive' : 'polite';
    place.className = 'away';
  }
  const line = place.appendChild(document.createElement('p'));
  setTimeout(() => line.textContent = el.textContent, 50);
  setTimeout(() => line.remove(), 5000);
};
