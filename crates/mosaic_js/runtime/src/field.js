// `TextInput`: an <input> or <textarea> whose value belongs to the program.
import { turn } from './tree.js';
import { count, graphemes } from './text.js';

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
/** `max_length`, in characters: what is too much is taken from the end of what was added. */
export const limitField = el => {
  const text = el.value, old = el._value, end = el.selectionEnd ?? text.length, latest = end - Math.max(text.length - old.length, 0);
  let over = count(text) - el._limit, from = 0;
  if (over <= 0) return;
  while (from < latest && text[from] === old[from]) from++;
  // Not between the two halves of a character.
  if (/[\udc00-\udfff]/.test(text[from])) from--;
  const added = graphemes(text.slice(from, end));
  while (over > 0 && added.length) over -= count(added.pop());
  const start = text.slice(0, from) + added.join('');
  el.value = start + text.slice(end);
  if (el.selectionEnd !== null) el.setSelectionRange(start.length, start.length);
};
/** Makes a multi-line field as high as its text, where `field-sizing` doesn't exist. */
export const growField = el => {
  if (CSS.supports('field-sizing', 'content')) return;
  el.style.height = 'auto';
  el.style.height = el.scrollHeight + 'px';
};
