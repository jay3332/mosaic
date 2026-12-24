// The keyboard: which view has it, and what keys do that no handler used.
import { now, top, turn } from './tree.js';
import { chain, reached, tell, isHere, isApple, isDisabled, keyNumber, isMirrored } from './event.js';
import { layers, dismissTop } from './layer.js';

/** `_nodes`: the element that has the focus and those around it. `_asked`: what the program gave the focus to since a pointer went down, or `null` for nothing. */
export const focusing = { _nodes: [], _asked: undefined };
/** Sends `blur` to views that the focus has left, then `focus` to those that it has entered, from the inside out. */
export const setFocused = target => {
  const old = focusing._nodes, nodes = focusing._nodes = chain(target);
  tell(old.filter(n => !nodes.includes(n)), n => n._blur);
  tell(nodes.filter(n => !old.includes(n)), n => n._focus);
};
/** Tab also goes to links in something that is disabled. */
export const onFocusIn = e => isDisabled(e.target) ? e.target.blur() : setFocused(e.target);
/** When the window loses the keyboard, the view keeps it. */
export const onFocusOut = e => { if (!e.relatedTarget && document.activeElement !== e.target) setFocused() };
/** At the end of a turn: a view that is gone or disabled has no focus, though not every browser tells. */
export const checkFocus = () => {
  const [el] = focusing._nodes;
  if (el && (!isHere(el) || isDisabled(el))) el.blur(), setFocused();
};

export const FOCUSABLE = 'button,input,textarea,a[href],[tabindex]';
/** What can have the focus in some elements, in order. */
export const focusables = list => list.flatMap(el => [...el.matches(FOCUSABLE) ? [el] : [], ...el.querySelectorAll(FOCUSABLE)]).filter(el => !el.closest(':disabled,[aria-disabled=true],[inert]') && el.checkVisibility({ visibilityProperty: true }));
export const giveFocus = el => {
  if (!el) return;
  focusing._asked = el;
  el.focus();
};
/** `focus.to(id)` in the component `o`, once the turn has updated the views. The nodes with an `id` that it makes have `o` as `_by`. */
export const focusTo = (o, id) => {
  now._focus = () => {
    const el = Array.from(document.querySelectorAll('#' + CSS.escape(id))).find(el => el._by === o && isHere(el));
    if (el) giveFocus(focusables([el])[0]);
  };
};
/** The same where the generator can see which node it is. */
export const focusOn = el => { now._focus = () => giveFocus(focusables([el])[0]) };
/** `focus.clear()` */
export const clearFocus = () => {
  now._focus = () => {
    focusing._asked = null;
    document.activeElement.blur();
  };
};
/** For a new view with `autofocus`. The first one wins, and `focus.to` wins over it. */
export const autofocus = el => { now._focus ||= () => { if (el.isConnected) giveFocus(focusables([el])[0]) } };

/** `keydown`. Views get the key from the inside out until one uses it, then it does what it usually does. */
export const onKeyDown = e => {
  // An input method is still at work.
  if (e.isComposing || e.keyCode === 229) return;
  let at = document.activeElement;
  // Without a focus it is for the layer on top, or the root of the program.
  if (!at || at === document.body) for (at = layers.at(-1) || top._in.find(o => o._n)?._n; at && at.nodeType !== 1;) at = at.nextSibling;
  const nodes = reached(at);
  if (nodes.some(n => n._key && isHere(n) && turn(n._key, e, n) === true) || defaultKey(e, nodes)) e.preventDefault();
};
/** True when the key did something. */
export const defaultKey = (e, nodes) => {
  const [el] = nodes, key = keyNumber(e.key), plain = !e.ctrlKey && !e.metaKey && !e.altKey;
  if (!el) return false;
  // In a field with several lines, Enter alone begins a new one.
  if (key === 1 && el._submit && (el.localName === 'input' ? plain : isApple() ? e.metaKey : e.ctrlKey)) return turn(el._submit, e, el), true;   //?FIELD
  if (!plain) return false;
  if (key === 1 || key === 3) {
    const name = el.localName;
    // The browser clicks these itself, and goes on while the key is held.
    if (name === 'button' || name === 'a' && key === 1) return e.repeat;
    if (name === 'a' || el._click && !/^(input|textarea)$/.test(name)) return e.repeat || el.click(), true;
  }
  if (key === 4) return dismissTop();                                                                               //?LAYER
  if (key === 2) prepareTab();                                                                                      //?GROUP
  if (moveInGroup(el, key)) return true;                                                                            //?GROUP
  if ((el._more || el._less) && key > 6 && key < 11) return turn(key === 7 || key === 10 ? el._more : el._less), true;   //?STEPS
  return false;
};

// Focus groups: `_group` is 0 for up and down, 1 for left and right, 2 for all four.
export const groupOf = el => chain(el).slice(1).find(n => n._group !== undefined);
export const itemsOf = group => focusables([...group.children]).filter(el => (el._tab ??= el.tabIndex) >= 0 && groupOf(el) === group);
export const moveInGroup = (el, key) => {
  const group = groupOf(el), typing = el.localName === 'input' && el.type !== 'checkbox' && el.type !== 'radio';
  if (!group || el.localName === 'textarea') return false;
  const items = itemsOf(group), i = items.indexOf(el), axis = group._group, back = isMirrored() ? 10 : 9,
    to = axis !== 1 && key === 7 || axis && !typing && key === back ? i - 1
      : axis !== 1 && key === 8 || axis && !typing && key === 19 - back ? i + 1
      : key === 11 && !typing ? 0
      : key === 12 && !typing ? -1
      : undefined;
  if (to === undefined || !items.length) return false;
  giveFocus(items.at(to % items.length));
  return true;
};
/** Before Tab moves the focus: only one view of each group can get it, the one that had it, is chosen, or is the first. */
export const prepareTab = () => new Set(Array.from(document.querySelectorAll(FOCUSABLE), groupOf)).forEach(group => {
  if (!group) return;
  const items = itemsOf(group), has = el => items.includes(el),
    stop = [document.activeElement, items.find(el => el.matches(':checked,[aria-checked=true],[aria-selected=true]')), group._stop].find(has) || items[0];
  if (has(document.activeElement)) group._stop = stop;
  items.forEach(el => el.tabIndex = el === stop ? el._tab : -1);
});
