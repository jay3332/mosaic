// Components as elements for pages that somebody else has written: `<books-review stars="4">`. An element has a shadow root, and in there an `<m-body>`, which is
// for its component what `<body>` is for a program. All elements of a script are one program: they have the same turns, services, focus and presses.
//
// Only a program with GUEST has this module. In all others, some words are different then: `names.js` has the table.
import { placeNodes } from './block.js';
import { around, lookAround } from './env.js';
import { press } from './event.js';
import { looks, refused } from './extern.js';
import { focusables, giveFocus } from './focus.js';
import { freshNodes } from './motion.js';
import { stopped } from './stop.js';
import { kill, now, top, turn } from './tree.js';

/**
 * What the elements have together. `_all`: those that are shown now, as `partBy` has them. `_hears`: what every root listens to, `[type, f, whether before others]`. `_page`:
 * what the window listens to, as long as there is one. `_about`: the package with its version. `_css` becomes `_sheet`, and `_begin` is what the program does before its first
 * component is made. `_end` is its `on stop`, and `_failed` what has stopped it. `_language` and `_way` are those of its texts. `_dark`: whether the page is. `_looks` and `_system` are what tells of another `color-scheme`. `_watch` is given each root, if somebody wants to know what changes there.
 */
export const guests = {
  _all: new Set, _hears: [], _page: [], _about: '', _css: '', _sheet: undefined, _begin: undefined, _end: undefined, _failed: undefined, _language: 'en', _way: 'ltr', _dark: false, _looks: undefined, _system: undefined, _watch: undefined,
};
/**
 * What an element is, by the element, because a page sees every property of it. `_of`: what `define` was given. `_values`: what the page has given, by number of the property.
 * `_usual`: the values of the others. `_args`: what the component has now. `_o`: the instance, while there is one. `_isOld`: these aren't the newest. `_waits`: it will be brought up to date.
 */
export const partBy = new WeakMap;

// Words that a part has in place of others.
/** `document.activeElement`: the view of the program that has the focus, or `<body>` if none has it. */
export const activeHere = () => {
  for (const { _root: root } of guests._all) if (root.activeElement) return root.activeElement;
  return document.body;
};
/** `document.querySelectorAll` */
export const everywhere = selector => [...guests._all].flatMap(({ _root: root }) => [...root.querySelectorAll(selector)]);
/** `document.elementFromPoint`: nothing if it isn't in a part. The page has its own views, which nobody here tells anything. */
export const atPoint = (x, y) => {
  for (const { _root: root } of guests._all) {
    const el = root.elementFromPoint(x, y);
    if (el && root.contains(el)) return el;
  }
};
/** A `MutationObserver` for all of the document, which sees nothing in roots. */
export const watchRoots = (f, how) => {
  const seen = new MutationObserver(f);
  guests._watch = root => seen.observe(root, how);
  guests._all.forEach(p => guests._watch(p._root));
};
/** `e.relatedTarget`: nothing if the pointer or the focus goes out of the root, or comes from there. */
export const goesTo = e => {
  const { relatedTarget: to } = e;
  return to && e.currentTarget.contains(to) ? to : null;
};
/** `document.addEventListener` for events of views. */
export const hear = (type, f, isFirst = false) => {
  guests._hears.push([type, f, isFirst]);
  guests._all.forEach(({ _root: root }) => root.addEventListener(type, f, isFirst));
};

/** Whether an event is in none of the parts. */
export const isOutside = e => {
  const path = e.composedPath();
  return ![...guests._all].some(p => path.includes(p._root));
};
/** The end of a press that began in a part, and what happens to it before, if the pointer is in none of them. Older browsers tell only the document what is selected in a field. */
export const onOutside = e => {
  if (e.type === 'pointermove' && !press._of.has(e.pointerId)) return;
  if (!isOutside(e)) return;
  for (const isFirst of [true, false]) guests._hears.forEach(([type, f, first]) => { if (type === e.type && first === isFirst) f(e) });
};
/** Text that is typed stays in here: a page may have shortcuts of one letter, and look at the element of an event, which is no field out there. */
export const onTyped = e => {
  if (e.target.matches?.('input,textarea') && !e.ctrlKey && !e.metaKey && !/^(Tab|Escape|F\d+|Shift|Control|Alt|AltGraph|Meta)$/.test(e.key)) e.stopPropagation();
};
/** What is heard outside of the roots, while something is shown. `how` is `addEventListener` or `removeEventListener`. */
export const listenToPage = how => {
  for (const type of ['pointermove', 'pointerup', 'pointercancel', 'selectionchange']) document[how](type, onOutside, true);
  for (const [type, f] of guests._page) globalThis[how](type, f);
  globalThis[how]('load', lookAtPage);
  (guests._system ||= matchMedia('(prefers-color-scheme:dark)'))[how]('change', lookAtPage);
  if (how === 'removeEventListener') guests._looks.disconnect();
  else {
    guests._looks ||= new MutationObserver(lookAtPage);
    guests._looks.observe(document.documentElement, { attributes: true });
    guests._looks.observe(document.head, { childList: true, subtree: true, attributeFilter: ['content'] });
  }
};
/**
 * Whether the page is dark, by its `color-scheme`, or by its `<meta name="color-scheme">`, of which `<html>` knows nothing. One that says nothing is light, whatever
 * somebody has chosen for the system: that is how browsers show it.
 */
export const isPageDark = () => {
  let scheme = getComputedStyle(document.documentElement).colorScheme;
  if (scheme === 'normal') scheme = document.querySelector('meta[name="color-scheme" i]')?.content ?? '';
  return /dark/.test(scheme) && (!/light/.test(scheme) || matchMedia('(prefers-color-scheme:dark)').matches);
};
export const lookAtPage = () => {
  if (guests._dark === (guests._dark = isPageDark())) return;
  guests._all.forEach(p => p._body.dataset.dark = +guests._dark);
  if (around._on) turn(lookAround);
};

/** At the start of the script, which can also be on a server. */
export const startParts = settings => { Object.assign(guests, settings) };
/** The number of the first property that has no value and needs one. */
export const missingIn = p => p._of._props.findIndex(({ _needed: needed }, i) => needed && !(i in p._values));
/** All values of the component. One that it needs and that was taken away stays what it was. */
export const argsOf = p => {
  p._usual ||= p._of._usual();
  p._isOld = false;
  return p._args = p._of._props.map(({ _needed: needed }, i) => i in p._values ? p._values[i] : needed ? p._args[i] : p._usual[i]);
};
/** Shows the component, if it can be. */
export const appear = p => {
  if (p._o || !p._el.isConnected || missingIn(p) >= 0) return;
  if (!guests._all.size) listenToPage('addEventListener'), lookAtPage();
  guests._begin?.(), guests._begin = undefined;
  if (!p._root) {
    p._root = p._el.attachShadow({ mode: 'open' });
    guests._sheet || (guests._sheet = new CSSStyleSheet).replaceSync(guests._css);
    p._root.adoptedStyleSheets = [guests._sheet];
    p._body = document.createElement('m-body');
    p._body.className = 'root C';
    p._body.lang = guests._language;
    p._body.dir = guests._way;
    p._root.append(p._body);
    for (const type of ['keydown', 'keypress', 'keyup']) p._root.addEventListener(type, onTyped);
    // The page hears its own `click` of the component, and not that of a button in it as well.
    for (const type of p._of._events) p._root.addEventListener(type, e => e.stopPropagation());
  }
  p._body.dataset.dark = +guests._dark;
  guests._all.add(p);
  p._of._rests.forEach(rest => rest(false));
  guests._watch?.(p._root);
  for (const [type, f, isFirst] of guests._hears) p._root.addEventListener(type, f, isFirst);
  freshNodes().add(p._body);                                   //?ENTER
  placeNodes(p._o = p._of._make(top, argsOf(p), (name, detail) => p._el.dispatchEvent(new CustomEvent(name, { detail }))), p._body, null);
};
/** Ends the component, whose nodes are out of the page already. */
export const vanish = p => {
  const o = p._o;
  if (!o || p._el.isConnected) return;
  p._o = p._usual = undefined;
  kill(o);
  top._in.splice(top._in.indexOf(o), 1);
  p._body.textContent = '';
  guests._all.delete(p);
  // The services go on without it, and nobody could stop what is still heard.
  for (const rest of p._of._rests) if (![...guests._all].some(other => other._of._rests.includes(rest))) rest(true);
  if (!guests._all.size) listenToPage('removeEventListener');
};
/** Gives the component what has changed: all at once when the code of the page has ended, or after the turn in which it runs. */
export const refill = p => {
  p._isOld = true;
  if (p._waits || guests._failed || !p._o && !p._el.isConnected) return;
  p._waits = true;
  const work = () => {
    p._waits = false;
    if (!p._o) appear(p);
    else if (p._isOld) p._o._p(...argsOf(p));
    if (!p._o && p._el.isConnected) console.warn(`<${p._el.localName}> is empty until \`${p._of._props[missingIn(p)]._name}\` has a value`);   //?DEV
  };
  now._busy ? turn(work) : queueMicrotask(() => turn(work));
};
/** The words for a value that a property can't have. */
export const wrongValue = (p, { _name: name, _type: type }, v) => `<${p._el.localName}>: \`${name}\` can't be ${looks(v)}, it is ${type}`;
/** Sets a property to what the page has given. `undefined` is as if it hadn't. */
export const setValue = (p, i, v) => {
  const prop = p._of._props[i];
  if (v === undefined) delete p._values[i];
  else {
    try { p._values[i] = prop._take(v) } catch (e) { throw e === refused ? TypeError(wrongValue(p, prop, v)) : e }
  }
  refill(p);
};
export const givenValue = (p, i) => {
  const { _give: give, _needed: needed } = p._of._props[i], v = i in p._values ? p._values[i] : needed ? undefined : (p._usual ||= p._of._usual())[i];
  // `none` was given, or the component has a value that nobody outside knows.
  return v === undefined ? i in p._values ? null : v : give ? give(v) : v;
};
/** What an attribute says, by the kind of its property: 0 a text, 1 yes or no, 2 a number, 3 a large whole one. Nobody means 0 by `""`, or 4 by `4px`. */
export const readAttribute = (kind, text) => kind === 1 ? text !== 'false'
  : kind === 2 && /^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(text) ? +text
  : kind === 3 && /^[-+]?\d+$/.test(text) ? BigInt(text.replace('+', '')) : text;

/** The program has stopped, and nothing of it runs anymore. What it has shown stays. Each element says so, for a page that wants to show something else there. */
export const partsFailed = e => {
  if (guests._failed) throw e;
  // For too many calls inside each other, and for lists that are too large, browsers have errors of their own.
  const isOwn = e === stopped._by, isDeep = /call stack|recursion/.test(e?.message), [, code, message] = isOwn ? /^([^:]*): ([^]*)$/.exec(e.message)
    : isDeep ? [, 'program.too_deep', 'too many calls inside each other'] : e instanceof RangeError ? [, 'program.out_of_memory', e.message] : [, 'program.failed', String(e?.message ?? e)];
  guests._failed = { code, message };
  try { guests._end?.({ $code: code, $message: message, $place: '' }) } catch {}
  guests._all.forEach(sayFailed);
  throw e;
};
export const sayFailed = p => p._el.dispatchEvent(new CustomEvent('error', { detail: guests._failed }));

/** The library that an element comes from is on its class, for others that want the same name. */
export const library = Symbol.for('mosaic.library');
/**
 * Makes an element of a component. `make(up, values, send)` makes an instance, `usual()` gives the values of properties without one, and `events` are the names of events that
 * browsers send too. A property is `{ _name, _attribute, _kind, _take, _give, _type, _needed }`: its field, its attribute if it has one and how that is read, what checks a value
 * and what makes one for the page, `an \`int\`` for people, and whether it has no default. `rests` are `restTapes` and the like, for what it or something in it uses.
 */
export const define = (tag, make, usual, props, events, rests = []) => {
  // On a server there are no elements.
  if (!globalThis.customElements) return;
  const other = customElements.get(tag);
  if (other) return console.warn(`<${tag}> is there already${other[library] ? `, from ${other[library]}` : ''}, so the one from ${guests._about} isn't used`);
  const of = { _make: make, _usual: usual, _props: props, _events: events, _rests: rests };
  // The class: browsers want to call it with `new`, and look at what it inherits.
  const Part = function () {
    const el = Reflect.construct(HTMLElement, [], Part);
    partBy.set(el, { _el: el, _of: of, _values: [], _usual: undefined, _args: undefined, _o: undefined, _isOld: false, _waits: false, _root: undefined, _body: undefined });
    // Those that don't bubble come here from inside all the same.
    for (const type of events) el.addEventListener(type, e => { if (e.composedPath()[0] !== el) e.stopImmediatePropagation() });
    return el;
  };
  Object.setPrototypeOf(Part, HTMLElement);
  Object.setPrototypeOf(Part.prototype, HTMLElement.prototype);
  Part[library] = guests._about;
  Part.observedAttributes = props.flatMap(prop => prop._attribute || []);
  Object.assign(Part.prototype, {
    connectedCallback() {
      const p = partBy.get(this);
      // Fields that were set before the class was there belong to the element, and hide those of the class.
      props.forEach(({ _name: name }) => {
        if (!Object.hasOwn(this, name)) return;
        const v = this[name];
        delete this[name];
        try { this[name] = v } catch (e) { console.error(e) }
      });
      if (guests._failed) return sayFailed(p);
      if (missingIn(p) < 0) turn(appear, p);
      else refill(p);
    },
    /** React and others take an element out to put it somewhere else. Then it is back before this looks. */
    disconnectedCallback() { guests._failed || queueMicrotask(() => turn(vanish, partBy.get(this))) },
    /** With this, browsers that know `moveBefore` leave everything as it is. */
    connectedMoveCallback() {},
    attributeChangedCallback(name, _, text) {
      const p = partBy.get(this), i = props.findIndex(prop => prop._attribute === name);
      try { setValue(p, i, text === null ? undefined : readAttribute(props[i]._kind, text)) } catch (e) { console.error(e) }
    },
    focus(options) { this.shadowRoot && focusables([partBy.get(this)._body])[0] ? giveFocus(partBy.get(this)._body) : HTMLElement.prototype.focus.call(this, options) },
  });
  props.forEach(({ _name: name }, i) => Object.defineProperty(Part.prototype, name, {
    configurable: true, enumerable: true,
    get() { return givenValue(partBy.get(this), i) },
    set(v) { setValue(partBy.get(this), i, v) },
  }));
  customElements.define(tag, Part);
};
