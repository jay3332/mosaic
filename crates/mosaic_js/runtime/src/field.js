// `TextInput`: an <input> or <textarea> whose value belongs to the program.
import { turn } from './tree.js';
import { count, graphemes } from './text.js';
import { nearest } from './event.js';
import { focusables } from './focus.js';
import { layerOf } from './layer.js';

/** Sets the value. While an input method is composing, the text on the screen is left alone. */
export const setField = (el, value) => {
  el._value = value;
  syncField(el);
};
export const syncField = el => {
  const old = el.value;
  if (el._range && !el._composing) return showRange(el);        //?SELECTION
  if (el._composing || old === el._value) return;
  // The caret stays where it is, seen from the end, so that it is behind what was typed when the program changed that.
  const fromEnd = old.length - (el.selectionEnd ?? 0), active = document.activeElement === el;
  el.value = el._value;
  el._set = true;                                               //?HISTORY
  // The field may show it with other line breaks, or without.
  if (active && el.value !== old && el.selectionEnd !== null) {
    const at = Math.max(el.value.length - fromEnd, 0);
    el.setSelectionRange(at, at);
  }
};
/** `selection`, or without a `start` none: the field keeps it itself then. */
export const setSelection = (el, start, end, first) => {
  el._range = start == null ? undefined : { $start: start, $end: end, $caret_first: first };
  syncField(el);
};
/** A password has as many places as it has dots. */
const sizeIn = (el, text) => el.type === 'password' ? graphemes(text).length : count(text);
/** What is selected in a field, as the program counts. */
export const rangeOf = el => {
  const { value, selectionStart: from, selectionEnd: to } = el, start = sizeIn(el, value.slice(0, from));
  return { $start: start, $end: start + sizeIn(el, value.slice(from, to)), $caret_first: from < to && el.selectionDirection === 'backward' };
};
export const isSameRange = (a, b) => a.$start === b.$start && a.$end === b.$end && a.$caret_first === b.$caret_first;
/** Where a place of the program is in the text on the screen: never behind its end, nor inside of what people see as one character. The end of a range is behind that. */
export const offsetIn = (el, place, isEnd) => {
  let at = 0;
  for (const g of graphemes(el.value)) {
    const size = sizeIn(el, g);
    if (isEnd ? place <= 0 : place < size) break;
    place -= size;
    at += g.length;
  }
  return at;
};
export const selectIn = (el, start, end, first) => {
  const from = offsetIn(el, start), to = end > start ? offsetIn(el, end, true) : from;
  el.setSelectionRange(from, to, first && from < to ? 'backward' : 'forward');
};
/** Shows the text and the selection of the program. */
export const showRange = el => {
  if (el.value !== el._value) {
    el.value = el._value;
    el._set = true;                                             //?HISTORY
  }
  const { $start: start, $end: end, $caret_first: first } = el._range;
  // `setSelectionRange` scrolls in some browsers.
  if (!isSameRange(el._range, rangeOf(el))) selectIn(el, start, end, first);
  // The browser tells later that this is selected, which the program knows.
  el._is = rangeOf(el);
};
/** Tells the program what is selected now, and in the same turn the text if that is new. */
const tellRange = (el, text) => {
  const range = el._is = rangeOf(el);
  turn(() => {
    el._select?.(range, el);
    if (text !== undefined) el._change?.(text, el);
  });
};
/** `onInput` for a field with a `selection`. */
export const onEdited = el => {
  const text = el.value, isNew = text !== el._value && text !== el._told, [old, was] = el._before;
  if (isNew) tellRange(el, el._told = text);
  else if (!isSameRange(el._is, rangeOf(el))) tellRange(el);
  // The program has taken the place, but not the text: it hears of the place before.
  if (!el._composing && el._select && (el._told ?? old) !== old && el._value === old && isSameRange(el._range, el._is) && !isSameRange(was, el._is)) turn(el._select, was, el);
  syncField(el);
};
/** `selectionchange` of the document, which also comes for what the program has selected. */
export const onSelect = () => {
  const el = document.activeElement;
  // What is typed comes with `input`, which may be on its way.
  if (!el?._range || el._composing || el.value !== el._value || isSameRange(el._is, rangeOf(el))) return;
  tellRange(el);
  syncField(el);
};
/** Whether the browser has something to undo in a field, or to do again. What the program writes ends that, but the browser doesn't say so. */
export const hasStep = (el, again) => !el._set && document.queryCommandEnabled(again ? 'redo' : 'undo');
/** `inputmode` and `autocomplete` for each kind of `input`, in the order of the std's `InputKind`. */
export const INPUT_KINDS = ['', 'email,email', 'url,url', 'tel,tel', 'numeric', 'decimal', 'search', ',current-password', ',new-password', 'numeric,one-time-code', ',name',
  ',username', ',given-name', ',family-name', ',organization', ',address-line1', ',address-level2', ',address-level1', ',postal-code', ',country-name', ',cc-name', 'numeric,cc-number', ',cc-exp', 'numeric,cc-csc'];
/** Sets the kind of a field, where it isn't always the same. */
export const setInputKind = (el, kind) => {
  const [mode, fill = ''] = INPUT_KINDS[kind].split(',');
  el.inputMode = mode;
  el.autocomplete = fill;
  // Any other role is one that the program has given it.
  if (mode === 'search') el.role = 'searchbox';
  else if (el.role === 'searchbox') el.role = null;
};
/** For `input` on the document. The handler gets the text, and what it doesn't take is undone. */
export const onInput = e => {
  const el = e.target;
  if (el._value === undefined) return;
  // What an input method composes is one edit, of which the program hears each text once.
  if (!el._composing) el._told = undefined;
  if (!el._composing) el._old = el._value;                      //?LIMIT
  if (!el._composing) el._before = [el._value, el._is];         //?SELECTION
  el._set = false;                                              //?HISTORY
  el._composing = e.isComposing;
  if (el._limit && !el._composing) limitField(el);              //?LIMIT
  if (el._range) return onEdited(el);                           //?SELECTION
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
  el._set = true;                                               //?HISTORY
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

// `Layer(anchor: .caret)`

/** What a copy of a field needs to break its lines at the same places. */
const LOOKS = ['font', 'fontKerning', 'fontFeatureSettings', 'fontVariationSettings', 'letterSpacing', 'wordSpacing', 'textIndent', 'textAlign', 'textTransform', 'direction', 'tabSize',
  'wordBreak', 'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft'];
/** The line with the caret of the text field in `up` that has the focus, in the window, or nothing. No browser says it, so a copy of the field that nobody sees is asked. */
export const caretBox = up => {
  const el = document.activeElement;
  if (el?._value === undefined || !up.contains(el)) return;
  const look = getComputedStyle(el), at = el.selectionDirection === 'backward' ? el.selectionStart : el.selectionEnd, isLine = el.localName === 'input', box = el.getBoundingClientRect();
  const text = el.type === 'password' ? '\u2022'.repeat(el.value.length) : el.value, key = [at, el.clientWidth, text, ...LOOKS.map(name => look[name])].join('\n');
  // Layers ask before each frame.
  if (el._caret?.[0] !== key) {
    const copy = document.createElement('div'), mark = document.createElement('span');
    for (const name of LOOKS) copy.style[name] = look[name];
    copy.style.cssText += `;position:fixed;top:0;left:0;visibility:hidden;box-sizing:border-box;width:${el.clientWidth}px;white-space:${isLine ? 'pre' : 'pre-wrap'};overflow-wrap:break-word`;
    // The last line isn't lost if it is empty.
    copy.append(text.slice(0, at), mark, text.slice(at) + '\u200b');
    document.body.append(copy);
    const all = copy.getBoundingClientRect(), found = mark.getBoundingClientRect();
    copy.remove();
    el._caret = [key, found.left - all.left, (found.top + found.bottom) / 2 - all.top, parseFloat(look.lineHeight) || found.height];
  }
  const [, x, y, height] = el._caret, left = box.left + el.clientLeft + x - el.scrollLeft;
  // A field with one line has it in its middle.
  const top = (isLine ? (box.top + box.bottom) / 2 : box.top + el.clientTop + y - el.scrollTop) - height / 2;
  return { left, right: left, top, bottom: top + height };
};
/** Whether a press is in a layer at the caret of a field, which then keeps the focus, but not on another field. */
export const isAtCaret = (node, el) => {
  const layer = layerOf(node);
  return !!layer?._layer._caret && layer.parentNode.contains(el) && !node.closest('input,textarea,select');
};

// What a field chooses in a list elsewhere, such as its suggestions

const LISTS = '[role=listbox],[role=menu],[role=tree],[role=table],[role=grid]';
const naming = { _last: 0 };
const nameOfNode = el => el.id ||= 'mos-' + ++naming._last;
/** Whether keys pressed in a field, which `owner` hears of, are likely to choose something in a list: `is_for` in `access/around.rs` of the scene says the same. */
const isListFor = (el, owner, list) => {
  const layer = layerOf(list);
  if (layer?._layer._caret && layer.parentNode.contains(el)) return true;                                             //?CARET
  if (!owner?.contains(list)) return false;
  if (layer !== layerOf(el)) return true;
  const others = focusables([owner]).filter(n => n !== el && !list.contains(n));
  return others.length < 3 && others.every(n => n.localName === 'button' || n.role === 'button');
};
/** At the end of a turn, and when the focus moves: assistive technology reads the option that is chosen while the focus stays in the field. */
export const sayChosen = () => {
  const el = document.activeElement;
  if (el?._value === undefined) return;
  const owner = nearest(el, n => n._key), lists = [...document.querySelectorAll(LISTS)].filter(n => n.querySelector('[aria-selected=true]') && isListFor(el, owner, n));
  const list = lists[0], option = list?.querySelector('[aria-selected=true]');
  const set = (name, value) => { if (value) el.setAttribute(name, value); else el.removeAttribute(name) };
  set('aria-controls', list && nameOfNode(list));
  set('aria-activedescendant', option && nameOfNode(option));
};
