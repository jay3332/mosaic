// `TextInput`: an <input> or <textarea> whose value belongs to the program.
import { turn } from './tree.js';
import { count, graphemes } from './text.js';

/** Sets the value. While an input method is composing, the text on the screen is left alone. */
export const setField = (el, value) => {
  el._value = value;
  syncField(el);
};
export const syncField = el => {
  const old = el.value;
  if (el._composing || old === el._value) return;
  // The caret stays where it is, seen from the end, so that it is behind what was typed when the program changed that.
  const fromEnd = old.length - (el.selectionEnd ?? 0), active = document.activeElement === el;
  el.value = el._value;
  // The field may show it with other line breaks, or without.
  if (active && el.value !== old && el.selectionEnd !== null) {
    const at = Math.max(el.value.length - fromEnd, 0);
    el.setSelectionRange(at, at);
  }
};
/** `inputmode` and `autocomplete` for each kind of `input`, in the order of the std's `InputKind`. */
export const INPUT_KINDS = ['', 'email,email', 'url,url', 'tel,tel', 'numeric', 'decimal', 'search', ',current-password', ',new-password', 'numeric,one-time-code', ',name',
  ',username', ',given-name', ',family-name', ',organization', ',address-line1', ',address-level2', ',address-level1', ',postal-code', ',country-name', ',cc-name', 'numeric,cc-number', 'numeric,cc-exp', 'numeric,cc-csc'];
/** Sets the kind of a field, where it isn't always the same. */
export const setInputKind = (el, kind) => {
  const [mode, fill = ''] = INPUT_KINDS[kind].split(',');
  el.inputMode = mode;
  el.autocomplete = fill;
  el.role = mode === 'search' ? 'searchbox' : null;
};
/** For `input` on the document. The handler gets the text, and what it doesn't take is undone. */
export const onInput = e => {
  const el = e.target;
  if (el._value === undefined) return;
  // What an input method composes is one edit, of which the program hears each text once.
  if (!el._composing) el._told = undefined;
  if (!el._composing) el._old = el._value;                      //?LIMIT
  el._composing = e.isComposing;
  if (el._limit && !el._composing) limitField(el);              //?LIMIT
  if (el.value !== el._value && el.value !== el._told) turn(el._change, el._told = el.value, el);
  syncField(el);
};
/** For `compositionend` on the document: what was put off is done now. */
export const onComposed = e => onInput({ target: e.target, isComposing: false });
/** `max_length`, in characters: what is too much is taken from the end of what was added. */
export const limitField = el => {
  const text = el.value, old = el._old, end = el.selectionEnd ?? text.length, latest = end - Math.max(text.length - old.length, 0);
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
  const { paddingTop, paddingBottom } = getComputedStyle(el);
  el.style.height = 'auto';
  // Its height is that of the content, without the padding.
  el.style.height = el.scrollHeight - parseFloat(paddingTop) - parseFloat(paddingBottom) + 'px';
};
