// Commands: `command` and `commands` of views. Their keys are heard in the whole window, once everything else has left a key alone.
import { turn } from './tree.js';
import { baseOf, isApple, isDisabled, isHere, isLink, keyData, keyNumber, nearest, outOf, tell } from './event.js';
import { FOCUSABLE, focusing } from './focus.js';
import { hasStep, isAtCaret } from './field.js';
import { frontLayer, isBehind } from './layer.js';

/** `el` asks `hears(key)` whether a command of its has a key, which does it. `data-keys` finds these elements in the order of the page. */
export const hearKeys = (el, hears) => {
  const first = el._hears;
  el._hears = first ? k => first(k) || hears(k) : hears;
  el.setAttribute('data-keys', '');
};
/** The same for `asks(key)`, which only says whether there is one. */
export const askKeys = (el, asks) => {
  const first = el._asks;
  el._asks = first ? k => first(k) || asks(k) : asks;
};
/** The keys of the `command` that an element has now, such as `Mod+Alt+S`. Without a command there are none. */
export const setKeys = (el, keys) => {
  el._command = keys != null;
  if (keys) el.setAttribute('aria-keyshortcuts', keys.replace('Mod+', isApple() ? 'Meta+' : 'Control+'));
  else el.removeAttribute('aria-keyshortcuts');
};

/** Whether the command of an element can't be done now, which also disables the element. */
export const setCommandOff = (el, off) => { el._commandOff = off };

/** What has the focus, also in an element of somebody else that hides what is in it. */
export const deepFocus = () => {
  let el = document.activeElement || document.body;
  while (el.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
  return el;
};
export const isWriting = el => el.matches('input,textarea,select') || el.isContentEditable;
/** Whether a key writes another character than it does alone. One of another alphabet is what is on the key, and `base` a guess. */
const isSign = (e, base) => {
  const own = e.key.toLowerCase();
  return own !== base && own !== keyNumber._keys?.get(e.code) && !/^(?!\p{Script=Latin})\p{L}/u.test(own);
};
/** Whether the browser does something with a key itself, though the event doesn't say so: it goes to the next view, clicks, or writes, edits and copies a text. */
export const isUsed = (e, el) => {
  const key = keyNumber(e.key), { ctrlKey: ctrl, metaKey: meta, altKey: alt, shiftKey: shift } = e, apple = isApple(), command = apple ? meta : ctrl;
  const plain = !ctrl && !meta && !alt, writes = isWriting(el), base = key ? '' : baseOf(e);
  if (plain && (key === 2 || key === 1 && isLink(el) || (key === 1 || key === 3) && el.localName === 'button')) return true;
  // With nothing to copy, the key is free.
  if (base === 'c' && command && !shift && !alt) return !!(writes ? el.selectionEnd > el.selectionStart : getSelection()?.toString());
  if (!writes) return false;
  // With nothing to undo it is, too.
  if (/^[yz]$/.test(base) && command && !alt && !hasStep(el, base === 'y' || shift)) return false;                    //?HISTORY
  if (key === 1) return el.localName !== 'input' && !command;
  if (!key || key === 3) {
    // Option writes signs, and Alt writes nothing on other systems. Some have Control and Alt for AltGr.
    if (e.getModifierState('AltGraph') || !meta && (apple ? !ctrl : !alt && !ctrl || ctrl && alt && !key && isSign(e, base))) return true;
    if (apple && ctrl && !meta && !alt) return 'aebfpnhdk'.includes(base);
    return command && !alt && !(apple && ctrl) && !key && (shift ? 'vz' : apple ? 'axvz' : 'axvzy').includes(base);
  }
  if (key === 15) return !apple && !alt && !meta && ctrl !== shift;
  return key > 4 && key < 15 && (apple ? !ctrl : !alt && !meta);
};
/** Whether keys get to the commands of an element, wherever the focus is. */
const isHeard = n => {
  // What a `layout` doesn't show is only invisible.
  if (!n._hears || !isHere(n) || !n.checkVisibility({ visibilityProperty: true })) return false;
  if (isBehind(n)) return false;                                                                                      //?MODAL
  // An element is disabled while its command is, and that one keeps its keys from others.
  return !isDisabled(n._commandOff ? n.parentNode : n);
};
/**
 * The elements whose commands are heard now: those inside of the view with the focus come first, then those inside of the one around it, and so on. One inside
 * of another view that can have the focus, such as a row, belongs to that, and is only heard while the focus is in there.
 */
export const heardNow = () => {
  const el = document.activeElement || document.body;
  let from = el;
  if (el === document.body) from = frontLayer() || el;                                                                //?DISMISS
  const around = [], place = n => around.findIndex(at => at.contains(n));
  for (; from; from = from.parentNode) around.push(from);
  return Array.from(document.querySelectorAll('[data-keys]')).filter(n => {
    // Another part has commands of its own.
    if (place(n) < 0) return false;                                                                                     //?GUEST
    if (!isHeard(n)) return false;
    const owner = nearest(outOf(n), at => at.matches?.(FOCUSABLE));
    return !owner || owner.contains(el);
  }).map(n => [place(n), n]).sort((a, b) => a[0] - b[0]).map(([, n]) => n);
};
/**
 * `keydown`, after the handlers of the program and what keys usually do. A browser that fills in a field sends one without a key, and no command has a key such
 * as Control alone.
 */
export const onCommandKey = e => {
  if (!e.key || keyNumber(e.key) === 29 || e.defaultPrevented || e.isComposing || e.keyCode === 229 || isUsed(e, deepFocus())) return;
  const key = keyData(e), el = document.activeElement;
  let views = heardNow();
  if (el && isWriting(el) && focusing._nodes.some(n => n._blur)) {
    const owner = views.find(n => n._asks && turn(n._asks, key));
    if (!owner) return;
    // Also if no command has the key after that.
    e.preventDefault();
    commit(owner);
    // Without the field, nothing says any longer which ones are near.
    views = isHere(el) && document.activeElement === el ? heardNow() : views.filter(isHeard);
  }
  if (views.some(n => isHere(n) && turn(n._hears, key))) e.preventDefault();
};
/**
 * Before a command of `owner` runs, a field takes over what was typed, as if the focus had gone to `owner` and had come back. It stays where it is. What is around
 * `owner` too hears nothing, because the focus wouldn't have left it.
 */
const commit = owner => {
  const left = focusing._nodes.filter(n => n === owner || !n.contains(owner));
  tell(left, n => n._blur), tell(left, n => n._focus);
};
/** `mousedown`: a press on a view with a `command` leaves the focus in the field where somebody writes, which takes over what was typed. So does one in a layer at its caret. */
export const onCommandPress = e => {
  const el = document.activeElement;
  if (!el || !isWriting(el)) return;
  const owner = nearest(e.target, n => n._command || n.matches?.(FOCUSABLE));
  if (!owner?._command
    && !isAtCaret(e.target, el)                                                                                       //?CARET
  ) return;
  e.preventDefault();
  if (el._composing) {
    // That ends what an input method composes. The program doesn't hear that the focus was away.
    const types = ['focusin', 'focusout'], hide = e => e.stopImmediatePropagation();
    types.forEach(type => addEventListener(type, hide, true));
    el.blur(), el.focus();
    types.forEach(type => removeEventListener(type, hide, true));
  }
  // It has only been in the layer, and the focus hasn't left what is around that.
  if (!owner?._command) return;                                                                                       //?CARET
  commit(owner);
};
