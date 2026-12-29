// Commands: `command` and `commands` of views. Their keys are heard in the whole window, once everything else has left a key alone.
import { turn } from './tree.js';
import { baseOf, isApple, isDisabled, isHere, isLink, keyData, keyNumber, nearest, outOf } from './event.js';
import { FOCUSABLE } from './focus.js';
import { frontLayer, isBehind } from './layer.js';

/** `el` asks `hears(key)` whether a command of its has a key, which does it. `data-keys` finds these elements in the order of the page. */
export const hearKeys = (el, hears) => {
  const first = el._hears;
  el._hears = first ? k => first(k) || hears(k) : hears;
  el.setAttribute('data-keys', '');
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
/** Whether the browser does something with a key itself, though the event doesn't say so: it goes to the next view, clicks, or writes, edits and copies a text. */
export const isUsed = (e, el) => {
  const key = keyNumber(e.key), { ctrlKey: ctrl, metaKey: meta, altKey: alt, shiftKey: shift } = e, apple = isApple(), command = apple ? meta : ctrl;
  const plain = !ctrl && !meta && !alt, writes = isWriting(el), base = key ? '' : baseOf(e);
  if (plain && (key === 2 || key === 1 && isLink(el) || (key === 1 || key === 3) && el.localName === 'button')) return true;
  // With nothing to copy, the key is free.
  if (base === 'c' && command && !shift && !alt) return !!(writes ? el.selectionEnd > el.selectionStart : getSelection()?.toString());
  if (!writes) return false;
  if (key === 1) return el.localName !== 'input' && !command;
  if (!key || key === 3) {
    // On some systems AltGr is Control and Alt, and Option writes signs, too.
    if (alt && !meta && e.key.toLowerCase() !== base && key !== 3 || !ctrl && !meta && !alt) return true;
    if (apple && ctrl && !meta && !alt) return 'aebfpnhdk'.includes(base);
    return command && !alt && !(apple && ctrl) && !key && (shift ? 'vz' : apple ? 'axvz' : 'axvzy').includes(base);
  }
  if (key === 15) return !apple && !alt && !meta && ctrl !== shift;
  return key > 4 && key < 15 && (apple ? !ctrl : !alt && !meta);
};
/**
 * The elements whose commands are heard now: those inside of the view with the focus come first, then those inside of the one around it, and so on. One inside
 * of another view that can have the focus, such as a row, belongs to that, and is only heard while the focus is in there.
 */
export const heardNow = () => {
  const el = document.activeElement || document.body;
  let from = el;
  if (el === document.body) from = frontLayer() || el;                                                                //?LAYER
  const around = [], place = n => around.findIndex(at => at.contains(n));
  for (; from; from = from.parentNode) around.push(from);
  return Array.from(document.querySelectorAll('[data-keys]')).filter(n => {
    if (!n._hears || !isHere(n)) return false;
    if (isBehind(n)) return false;                                                                                    //?LAYER
    // An element is disabled while its command is, and that one keeps its keys from others.
    if (isDisabled(n._commandOff ? n.parentNode : n)) return false;
    const owner = nearest(outOf(n), at => at.matches?.(FOCUSABLE));
    return !owner || owner.contains(el);
  }).map(n => [place(n), n]).sort((a, b) => a[0] - b[0]).map(([, n]) => n);
};
/** `keydown`, after the handlers of the program and what keys usually do. */
export const onCommandKey = e => {
  if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || isUsed(e, deepFocus())) return;
  const key = keyData(e);
  if (heardNow().some(n => isHere(n) && turn(n._hears, key))) e.preventDefault();
};
/** `mousedown`: a press on a view with a `command` leaves the focus in the field where somebody writes. */
export const onCommandPress = e => {
  const el = document.activeElement;
  if (!el || !isWriting(el) || !nearest(e.target, n => n._command || n.matches?.(FOCUSABLE))?._command) return;
  e.preventDefault();
  if (!el._composing) return;
  // That ends what an input method composes. The program doesn't hear that the focus was away.
  const types = ['focusin', 'focusout'], hide = e => e.stopImmediatePropagation();
  types.forEach(type => addEventListener(type, hide, true));
  el.blur(), el.focus();
  types.forEach(type => removeEventListener(type, hide, true));
};
