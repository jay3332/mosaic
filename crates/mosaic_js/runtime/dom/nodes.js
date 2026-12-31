// A small DOM for Node, so that the test blocks of a program run without a browser: nodes, events, focus and text fields, as far as the runtime uses them.
// What it doesn't have is `undefined`, and the runtime does without it where it can.
import { matches, parse, select } from './select.js';

/**
 * For what is remembered about the page: `version` counts what changes in it, and `looks` what selectors may ask for, so neither texts nor inline styles.
 * `scrolls` counts how often something was scrolled.
 * `focus`: what has the keyboard. `over`, `down`: what the mouse is on, and what it was pressed on. `problems`: what listeners have thrown.
 */
export const state = { version: 0, looks: 0, scrolls: 0, focus: null, over: null, down: null, problems: [], window: null };
const changed = () => { state.version++, state.looks++ }, changedPlaces = () => { state.version++ };

export class Target {
  addEventListener(type, f, options) {
    if (!f) return;
    const capture = options === true || !!options?.capture, all = this.listeners ||= new Map, list = all.get(type) || all.set(type, []).get(type);
    if (!list.some(l => l.f === f && l.capture === capture)) list.push({ f, capture, once: !!options?.once });
    options?.signal?.addEventListener('abort', () => this.removeEventListener(type, f, options));
  }
  removeEventListener(type, f, options) {
    const capture = options === true || !!options?.capture, list = this.listeners?.get(type), i = list ? list.findIndex(l => l.f === f && l.capture === capture) : -1;
    if (i >= 0) list.splice(i, 1);
  }
  dispatchEvent(e) {
    const path = [];
    for (let n = this; n; n = n.parentNode || (n.nodeType === 9 ? state.window : null)) path.push(n);
    e.target = this;
    e.path = path;
    const run = (n, capture) => {
      if (e.isStopped) return;
      e.currentTarget = n;
      for (const l of [...n.listeners?.get(e.type) || []]) {
        if (l.capture !== capture || e.isOver) continue;
        if (l.once) n.removeEventListener(e.type, l.f, capture);
        call(l.f, n, e);
      }
      if (!capture && typeof n['on' + e.type] === 'function') call(n['on' + e.type], n, e);
    };
    if (e.type === 'pointerover') state.over = this, changed();
    if (e.type === 'pointerdown') state.down = this, changed();
    if (e.type === 'pointerup' || e.type === 'pointercancel') state.down = null, changed();
    for (let i = path.length; i-- > 0;) run(path[i], true);
    path.slice(0, e.bubbles ? path.length : 1).forEach(n => run(n, false));
    return !e.defaultPrevented;
  }
}
/** What a listener throws doesn't reach whoever sent the event. */
const call = (f, n, e) => {
  try { typeof f === 'function' ? f.call(n, e) : f.handleEvent(e) } catch (error) { state.problems.push(error) }
};

export class Event {
  constructor(type, init = {}) {
    Object.assign(this, {
      bubbles: false, cancelable: false, composed: false, defaultPrevented: false, isTrusted: false, target: null, detail: 0,
      isStopped: false, isOver: false, timeStamp: performance.now(),
    }, init, { type });
  }
  preventDefault() { if (this.cancelable) this.defaultPrevented = true }
  stopPropagation() { this.isStopped = true }
  stopImmediatePropagation() { this.isStopped = this.isOver = true }
  composedPath() { return this.path }
}
const kind = (Base, defaults) => class extends Base { constructor(type, init) { super(type, { ...defaults, ...init }) } };
const MouseEvent = kind(Event, { clientX: 0, clientY: 0, button: 0, buttons: 0, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, relatedTarget: null });
const PointerEvent = kind(MouseEvent, { pointerId: 0, pointerType: '', pressure: 0, isPrimary: false });
class KeyboardEvent extends kind(Event, { key: '', code: '', repeat: false, isComposing: false, keyCode: 0, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false }) {
  getModifierState(name) { return !!{ Shift: this.shiftKey, Control: this.ctrlKey, Alt: this.altKey, Meta: this.metaKey, AltGraph: this.modifierAltGraph }[name] }
}
export const events = {
  Event, MouseEvent, PointerEvent,
  WheelEvent: kind(MouseEvent, { deltaX: 0, deltaY: 0, deltaMode: 0 }),
  KeyboardEvent,
  InputEvent: kind(Event, { data: null, inputType: '', isComposing: false }), CompositionEvent: kind(Event, { data: '' }),
  FocusEvent: kind(Event, { relatedTarget: null }), CustomEvent: kind(Event, {}), DragEvent: kind(MouseEvent, { dataTransfer: null }), ClipboardEvent: kind(Event, {}),
};

export class Node extends Target {
  parentNode = null;
  previousSibling = null;
  nextSibling = null;
  firstChild = null;
  lastChild = null;
  constructor(type) { super(), this.nodeType = type }
  get ownerDocument() { return this.nodeType === 9 ? null : state.window.document }
  get parentElement() { return this.parentNode?.nodeType === 1 ? this.parentNode : null }
  get isConnected() {
    let n = this;
    while (n.parentNode) n = n.parentNode;
    return n.nodeType === 9;
  }
  get childNodes() {
    const list = [];
    for (let n = this.firstChild; n; n = n.nextSibling) list.push(n);
    return list;
  }
  hasChildNodes() { return !!this.firstChild }
  contains(other) {
    while (other && other !== this) other = other.parentNode;
    return !!other;
  }
  /** Bits as in the DOM: 1 nothing in common, 2 before, 4 behind, 8 around, 16 inside. */
  compareDocumentPosition(other) {
    if (other === this) return 0;
    const up = n => { const all = []; for (; n; n = n.parentNode) all.unshift(n); return all }, a = up(this), b = up(other);
    if (a[0] !== b[0]) return 1 | 4;
    let i = 0;
    while (a[i] && a[i] === b[i]) i++;
    if (!a[i]) return 4 | 16;
    if (!b[i]) return 2 | 8;
    for (let n = a[i]; n; n = n.nextSibling) if (n === b[i]) return 4;
    return 2;
  }
  insertBefore(node, before) {
    if (node === before) return node;
    if (node.contains(this)) throw Error('HierarchyRequestError: a node cannot be in itself');
    if (before && before.parentNode !== this) throw Error('NotFoundError: the node to insert before is not a child');
    if (node.nodeType === 11) {
      node.childNodes.forEach(n => this.insertBefore(n, before));
      return node;
    }
    node.remove();
    const last = before ? before.previousSibling : this.lastChild;
    Object.assign(node, { parentNode: this, previousSibling: last, nextSibling: before || null });
    if (last) last.nextSibling = node;
    else this.firstChild = node;
    if (before) before.previousSibling = node;
    else this.lastChild = node;
    changed();
    return node;
  }
  appendChild(node) { return this.insertBefore(node, null) }
  removeChild(node) { return node.remove(), node }
  replaceChild(node, old) { return this.insertBefore(node, old), this.removeChild(old) }
  remove() {
    const { parentNode: up, previousSibling: a, nextSibling: b } = this;
    if (!up) return;
    if (a) a.nextSibling = b;
    else up.firstChild = b;
    if (b) b.previousSibling = a;
    else up.lastChild = a;
    this.parentNode = this.previousSibling = this.nextSibling = null;
    changed();
  }
  append(...nodes) { nodes.forEach(n => this.appendChild(asNode(n))) }
  prepend(...nodes) { const first = this.firstChild; nodes.forEach(n => this.insertBefore(asNode(n), first)) }
  before(...nodes) { nodes.forEach(n => this.parentNode?.insertBefore(asNode(n), this)) }
  after(...nodes) { const next = this.nextSibling; nodes.forEach(n => this.parentNode?.insertBefore(asNode(n), next)) }
  replaceWith(...nodes) { this.before(...nodes), this.remove() }
  replaceChildren(...nodes) { this.childNodes.forEach(n => n.remove()), this.append(...nodes) }
  get textContent() { return this.childNodes.map(n => n.nodeType === 8 ? '' : n.textContent).join('') }
  set textContent(text) { this.replaceChildren(...text == null || text === '' ? [] : [String(text)]) }
  cloneNode(deep) {
    const copy = this.copy();
    if (deep) for (let n = this.firstChild; n; n = n.nextSibling) copy.appendChild(n.cloneNode(true));
    return copy;
  }
  copy() { return new Node(this.nodeType) }
  get children() { return this.childNodes.filter(n => n.nodeType === 1) }
  get firstElementChild() { return this.children[0] || null }
  get lastElementChild() { return this.children.at(-1) || null }
  querySelectorAll(text) { return select(this, parse(text), false) }
  querySelector(text) { return select(this, parse(text), true)[0] || null }
}
const asNode = n => n instanceof Node ? n : new Text(3, String(n));

/** A text or a comment. */
export class Text extends Node {
  constructor(type, data) { super(type), this.text = data }
  get data() { return this.text }
  set data(data) {
    data = String(data ?? '');
    if (this.text !== data) this.text = data, changedPlaces();
  }
  get nodeValue() { return this.text }
  set nodeValue(data) { this.data = data }
  get textContent() { return this.text }
  set textContent(data) { this.data = data }
  copy() { return new Text(this.nodeType, this.text) }
}

const dashed = name => name.startsWith('--') ? name : name.replace(/[A-Z]/g, c => '-' + c.toLowerCase()).replace(/^webkit-/, '-webkit-');
class Style {
  values = new Map;
  setProperty(name, value, priority) {
    value = String(value ?? '').trim();
    if (value && priority) value += ' !' + priority;
    if ((this.values.get(name) || '') === value) return;
    this.values.delete(name);
    if (value) this.values.set(name, value);
    changedPlaces();
  }
  getPropertyValue(name) { return (this.values.get(name) || '').replace(/ *! *important$/, '') }
  getPropertyPriority(name) { return /! *important$/.test(this.values.get(name)) ? 'important' : '' }
  removeProperty(name) { this.setProperty(name, '') }
  get cssText() { return [...this.values].map(([name, value]) => `${name}: ${value};`).join(' ') }
  set cssText(text) {
    if (!text && !this.values.size) return;
    this.values.clear();
    for (const part of String(text).match(/(?:[^;"'(]|"[^"]*"|'[^']*'|\((?:[^()]|\([^()]*\))*\))+/g) || []) {
      const i = part.indexOf(':');
      if (i > 0) this.values.set(part.slice(0, i).trim(), part.slice(i + 1).trim());
    }
    changedPlaces();
  }
}
const styleOf = () => new Proxy(new Style, {
  get: (style, name) => {
    if (typeof name === 'string' && !(name in style)) return style.getPropertyValue(dashed(name));
    return typeof style[name] === 'function' ? style[name].bind(style) : style[name];
  },
  set: (style, name, value) => {
    if (name === 'cssText') style.cssText = value;
    else style.setProperty(dashed(name), value);
    return true;
  },
});

const beside = (n, way) => {
  do n = n[way]; while (n && n.nodeType !== 1);
  return n;
};
/** How often something was shown over the page. */
let opened = 0;
const HTML = 'http://www.w3.org/1999/xhtml', FOCUSABLE = parse('button,input,textarea,select,a[href],[tabindex]'), NATIVE = parse('button,input,textarea,select,a[href]');
export class Element extends Node {
  attributes = new Map;
  #top = 0;
  #left = 0;
  classText = '';
  names = [];
  constructor(name) { super(1), this.localName = name }
  get tagName() { return this.localName.toUpperCase() }
  get previousElementSibling() { return beside(this, 'previousSibling') }
  get nextElementSibling() { return beside(this, 'nextSibling') }
  get nodeName() { return this.tagName }
  get namespaceURI() { return HTML }
  get style() { return this.ownStyle ||= styleOf() }
  set style(text) { this.style.cssText = text }
  getAttribute(name) { return name === 'style' ? this.ownStyle?.cssText ?? null : this.attributes.get(name) ?? null }
  setAttribute(name, value) {
    if (name === 'style') this.style.cssText = value;
    else if (this.attributes.get(name) !== String(value)) this.attributes.set(name, String(value)), changed();
  }
  hasAttribute(name) { return this.getAttribute(name) !== null }
  removeAttribute(name) {
    if (name === 'style') this.ownStyle = undefined, changedPlaces();
    if (this.attributes.delete(name)) changed();
    // What can't have the focus any more loses it at once.
    if (state.focus === this && !matches(this, FOCUSABLE)) leave(this, null);
  }
  toggleAttribute(name, on = !this.hasAttribute(name)) { return on ? this.setAttribute(name, '') : this.removeAttribute(name), on }
  getAttributeNames() { return [...this.attributes.keys()] }
  get classes() {
    const text = this.attributes.get('class') || '';
    if (this.classText !== text) this.classText = text, this.names = text.split(/\s+/).filter(name => name);
    return this.names;
  }
  get classList() {
    const el = this, set = list => el.setAttribute('class', list.join(' '));
    return {
      add: (...names) => set([...new Set([...el.classes, ...names])]),
      remove: (...names) => set(el.classes.filter(name => !names.includes(name))),
      contains: name => el.classes.includes(name),
      toggle(name, on = !this.contains(name)) { return on ? this.add(name) : this.remove(name), on },
    };
  }
  get dataset() {
    const name = key => 'data-' + key.replace(/[A-Z]/g, c => '-' + c.toLowerCase());
    return new Proxy({}, {
      get: (_, key) => this.getAttribute(name(key)) ?? undefined, set: (_, key, value) => (this.setAttribute(name(key), value), true),
      deleteProperty: (_, key) => (this.removeAttribute(name(key)), true), has: (_, key) => this.hasAttribute(name(key)),
    });
  }
  get tabIndex() { return parseInt(this.getAttribute('tabindex')) || (this.hasAttribute('tabindex') || matches(this, NATIVE) ? 0 : -1) }
  set tabIndex(value) { this.setAttribute('tabindex', value) }
  get innerHTML() { return this.childNodes.map(written).join('') }
  set innerHTML(html) { this.replaceChildren(read(html)) }
  get outerHTML() { return written(this) }
  /** What a `<template>` has. */
  get content() { const all = new Fragment(11); return all.append(...this.childNodes), all }
  insertAdjacentHTML(where, html) { this[{ beforebegin: 'before', afterbegin: 'prepend', beforeend: 'append', afterend: 'after' }[where]](read(html)) }
  matches(text) { return matches(this, parse(text)) }
  closest(text) {
    const parsed = parse(text);
    for (let n = this; n?.nodeType === 1; n = n.parentNode) if (matches(n, parsed)) return n;
    return null;
  }
  copy() {
    const copy = create(this.localName);
    this.attributes.forEach((value, name) => copy.attributes.set(name, value));
    if (this.ownStyle) copy.style.cssText = this.ownStyle.cssText;
    return copy;
  }
  click() { if (!this.matches(':disabled')) this.dispatchEvent(new PointerEvent('click', { bubbles: true, cancelable: true, composed: true })) }
  focus(options) {
    const old = state.window.document.activeElement;
    if (old === this || !this.isConnected || !matches(this, FOCUSABLE) || this.closest(':disabled,[inert]') || !this.checkVisibility()) return;
    leave(old, this);
    state.focus = this;
    changed();
    this.dispatchEvent(new events.FocusEvent('focus', { relatedTarget: old, composed: true }));
    this.dispatchEvent(new events.FocusEvent('focusin', { bubbles: true, relatedTarget: old, composed: true }));
    if (state.focus === this && !options?.preventScroll) this.scrollIntoView();
  }
  blur() { if (state.focus === this) leave(this, null) }
  getAnimations() { return [] }
  /** At its end at once. */
  animate() {
    const effect = { target: this, updateTiming() {}, getKeyframes: () => [], getTiming: () => ({}), getComputedTiming: () => ({ endTime: 0 }) };
    return { effect, finished: Promise.resolve(), playState: 'finished', currentTime: 0, startTime: 0, cancel() {}, finish() {}, pause() {} };
  }
  /** A dialog takes the focus with it, as in a browser. */
  showPopover() {
    // Later ones lie in front.
    this.isOpen = ++opened;
    changed();
    if (this.localName !== 'dialog') return;
    const all = select(this, FOCUSABLE).filter(el => el.checkVisibility() && !el.closest(':disabled,[inert]')), first = all.find(el => el.autofocus) || all[0];
    if (first) first.focus();
    else leave(state.focus, null);
  }
  hidePopover() {
    this.isOpen = 0;
    changed();
    if (state.focus && this.contains(state.focus)) leave(state.focus, null);
  }
  setPointerCapture() {}
  // What gets shorter moves it.
  get scrollTop() { return this.#top &&= Math.min(this.#top, Math.max(this.scrollHeight - this.clientHeight, 0)) }
  set scrollTop(y) { if (this.#top !== y) this.#top = y, state.scrolls++ }
  get scrollLeft() { return this.#left &&= Math.min(this.#left, Math.max(this.scrollWidth - this.clientWidth, 0)) }
  set scrollLeft(x) { if (this.#left !== x) this.#left = x, state.scrolls++ }
  scrollTo(to, y) {
    const { left = this.scrollLeft, top = this.scrollTop } = typeof to === 'object' ? to : { left: to, top: y };
    this.scrollBy({ left: left - this.scrollLeft, top: top - this.scrollTop });
  }
  scrollBy({ left = 0, top = 0 }) {
    const most = (whole, part) => Math.max(whole - part, 0);
    this.scrollLeft = Math.min(Math.max(this.scrollLeft + left, 0), most(this.scrollWidth, this.clientWidth));
    this.scrollTop = Math.min(Math.max(this.scrollTop + top, 0), most(this.scrollHeight, this.clientHeight));
  }
}
const leave = (el, next) => {
  if (!el || el !== state.focus) return;
  state.focus = null;
  changed();
  el.dispatchEvent(new events.FocusEvent('blur', { relatedTarget: next, composed: true }));
  el.dispatchEvent(new events.FocusEvent('focusout', { bubbles: true, relatedTarget: next, composed: true }));
};
class Fragment extends Node { copy() { return new Fragment(11) } }
export const fragment = () => new Fragment(11);

// Attributes that are properties too.
const reflect = (name, html, get, set) => Object.defineProperty(Element.prototype, name, {
  configurable: true, get() { return get(this.getAttribute(html), this) }, set(value) { set(this, html, value) },
});
const put = (el, name, value) => el.setAttribute(name, value), orNothing = (el, name, value) => value == null ? el.removeAttribute(name) : el.setAttribute(name, value);
for (const name of 'id title lang dir href src alt placeholder name rel target autocomplete enterKeyHint inputMode htmlFor crossOrigin'.split(' '))
  reflect(name, name === 'htmlFor' ? 'for' : name.toLowerCase(), value => value ?? '', put);
reflect('className', 'class', value => value ?? '', put);
reflect('type', 'type', (value, el) => value ?? (el.localName === 'input' ? 'text' : ''), put);
for (const name of 'disabled hidden inert readOnly required autofocus multiple'.split(' '))
  reflect(name, name.toLowerCase(), value => value !== null, (el, name, on) => el.toggleAttribute(name, !!on));
reflect('popover', 'popover', value => value, orNothing);
reflect('role', 'role', value => value, orNothing);
for (const name of ('Label Checked Selected Expanded Pressed Disabled Current Level Live Hidden ValueNow ValueMin ValueMax ValueText Description Modal Orientation HasPopup AutoComplete '
  + 'RowCount ColCount RowIndex ColIndex PosInSet SetSize Sort MultiSelectable MultiLine RoleDescription Busy Invalid Required ReadOnly KeyShortcuts Atomic').split(' '))
  reflect('aria' + name, 'aria-' + name.toLowerCase(), value => value, orNothing);

/** `<input>` and `<textarea>`. */
class Field extends Element {
  get value() { return this.typed ?? (this.localName === 'textarea' ? this.textContent : this.getAttribute('value') ?? '') }
  set value(value) {
    const old = this.value;
    this.typed = String(value ?? '');
    if (this.localName === 'input') this.typed = this.typed.replace(/[\r\n]/g, '');
    if (this.typed !== old) this.range = [this.typed.length, this.typed.length];
    changed();
  }
  get hasRange() { return this.localName === 'textarea' || /^(text|search|url|tel|password)$/.test(this.type) }
  get selectionStart() { return this.hasRange ? this.range?.[0] ?? this.value.length : null }
  get selectionEnd() { return this.hasRange ? this.range?.[1] ?? this.value.length : null }
  get selectionDirection() { return this.hasRange ? this.range?.[2] || 'forward' : null }
  setSelectionRange(a, b, direction) { this.range = [...[a, b].map(i => Math.min(Math.max(i, 0), this.value.length)), direction] }
  select() { this.setSelectionRange(0, this.value.length) }
}
/** Drawings go nowhere. */
class Canvas extends Element {
  width = 300;
  height = 150;
  toDataURL() { return 'data:image/png;base64,' }
  getContext(kind) {
    if (kind !== '2d') return null;
    const nothing = { width: 0, addColorStop() {}, setTransform() {} }, sizeOf = text => ({
      width: text.length * 8, fontBoundingBoxAscent: 15, fontBoundingBoxDescent: 5, actualBoundingBoxLeft: 0, actualBoundingBoxRight: text.length * 8,
    });
    return this.drawing ||= new Proxy({ canvas: this }, {
      get: (own, name) => name in own ? own[name]
        : name === 'measureText' ? sizeOf
        : name === 'getImageData' ? (x, y, width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) })
        : name === 'getTransform' ? () => new state.window.DOMMatrix : () => nothing,
      set: (own, name, value) => (own[name] = value, true),
    });
  }
}
/** Pictures are never loaded. */
class Picture extends Element {
  complete = false;
  naturalWidth = 0;
  naturalHeight = 0;
  decode() { return Promise.reject(Error('there are no pictures here')) }
}
const KINDS = { input: Field, textarea: Field, canvas: Canvas, img: Picture };
export const create = name => new (KINDS[name] || Element)(name);

// HTML

const VOID = /^(area|base|br|col|embed|hr|img|input|link|meta|source|track|wbr)$/, RAW = /^(script|style|title|textarea)$/;
const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
const plain = text => text.replace(/&(?:#x([\da-f]+)|#(\d+)|(\w+));/gi, (all, hex, number, name) =>
  name ? ENTITIES[name] ?? all : String.fromCodePoint(hex ? parseInt(hex, 16) : +number));
/** A comment, a closing tag, an opening tag with attributes and perhaps `/`, a text, or a lone `<`. */
const TOKEN = /<!--([^]*?)-->|<!doctype[^>]*>|<\/([\w-]+)\s*>|<([a-zA-Z][\w-]*)((?:\s+[^\s=>\/]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]*))?)*)\s*(\/?)>|[^<]+|</gi;
/** The nodes in a piece of HTML that a program has written. */
export const read = html => {
  const out = fragment(), rest = new RegExp(TOKEN);
  let at = out;
  for (let found; found = rest.exec(html);) {
    const [all, comment, end, name, attributes, closed] = found;
    if (comment !== undefined) at.appendChild(new Text(8, comment));
    else if (/^<!d/i.test(all)) continue;
    else if (end) {
      for (let n = at; n !== out; n = n.parentNode) if (n.localName === end) { at = n.parentNode; break }
    } else if (name) {
      // The end of these is left out where the next one begins.
      const same = { p: /^(p|div|ul|ol|li|h\d|section|button)$/, li: /^li$/ }[at.localName];
      if (same?.test(name)) at = at.parentNode;
      const el = create(name);
      for (const [, key, , a, b, c] of attributes.matchAll(/([^\s=]+)(\s*=\s*(?:"([^"]*)"|'([^']*)'|(\S*)))?/g)) el.setAttribute(key, plain(a ?? b ?? c ?? ''));
      at.appendChild(el);
      if (RAW.test(name)) {
        const stop = html.toLowerCase().indexOf('</' + name, rest.lastIndex), text = html.slice(rest.lastIndex, stop < 0 ? undefined : stop);
        if (text) el.append(/^(title|textarea)$/.test(name) ? plain(text) : text);
        rest.lastIndex = stop < 0 ? html.length : html.indexOf('>', stop) + 1;
      } else if (!closed && !VOID.test(name)) at = el;
    } else at.appendChild(new Text(3, plain(all)));
  }
  return out;
};
const safe = text => text.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const written = n => {
  if (n.nodeType === 3) return safe(n.data);
  if (n.nodeType === 8) return `<!--${n.data}-->`;
  const style = n.ownStyle?.cssText, attributes = [...n.attributes, ...style ? [['style', style]] : []].map(([name, value]) => ` ${name}="${safe(value)}"`).join('');
  return `<${n.localName}${attributes}>` + (VOID.test(n.localName) ? '' : n.innerHTML + `</${n.localName}>`);
};
