// `TextInput`: an <input> or <textarea> whose value belongs to the program.
import { turn } from './tree.js';
import { chars, count } from './text.js';

/** Sets the value. While an input method is composing, the text on the screen is left alone. */
export const setField = (el, value) => {
  el._value = value;
  syncField(el);
};
export const syncField = el => {
  const value = el._value;
  if (el._composing || el.value === value) return;
  // The caret stays where it is, seen from the end, so that it is behind what was typed when the program changed that.
  const fromEnd = el.value.length - (el.selectionEnd ?? 0), active = document.activeElement === el;
  el.value = value;
  if (active && el.selectionEnd !== null) {
    const at = Math.max(value.length - fromEnd, 0);
    el.setSelectionRange(at, at);
  }
};
/** For `input` on the document. The handler gets the text, and what it doesn't take is undone. */
export const onInput = e => {
  const el = e.target;
  if (el._value === undefined) return;
  el._composing = e.isComposing;
  if (el._limit && !el._composing) limitField(el);
  if (el.value !== el._value) turn(el._change, el.value, el);
  syncField(el);
};
/** For `compositionend` on the document: what was put off is done now. */
export const onComposed = e => {
  const el = e.target;
  if (el._value === undefined) return;
  el._composing = false;
  onInput({ target: el, isComposing: false });
};
/** `max_length`, in characters: what is too much is taken from before the caret, where it was just added. */
export const limitField = el => {
  const over = count(el.value) - el._limit;
  if (over <= 0) return;
  const at = el.selectionEnd ?? el.value.length, before = chars(el.value.slice(0, at)), text = String.fromCodePoint(...before.slice(0, Math.max(before.length - over, 0)));
  el.value = text + el.value.slice(at);
  if (el.selectionEnd !== null) el.setSelectionRange(text.length, text.length);
};
/** Makes a multi-line field as high as its text, where `field-sizing` doesn't exist. */
export const growField = el => {
  if (CSS.supports('field-sizing', 'content')) return;
  el.style.height = 'auto';
  el.style.height = el.scrollHeight + 'px';
};
