// Components as elements for pages that somebody else has written: `<books-review stars="4">`. An element has a shadow root, and in there an `<m-body>`, which is
// for its component what `<body>` is for a program. All elements of a script are one program: they have the same turns, services, focus and presses.
//
// Only a program with GUEST has this module. In all others, some words are different then: `names.js` has the table.
import { placeNodes } from './block.js';
import { around, lookAround, sayText } from './env.js';
import { press } from './event.js';
import { looks, refused } from './extern.js';
import { focusables, focusing, giveFocus, stopsIn } from './focus.js';
import { frontLayer, frontLayers, hints, layerOf, layers, onHint, pointed, showMoved } from './layer.js';
import { freshNodes } from './motion.js';
import { stopped } from './stop.js';
import { kill, now, top, turn } from './tree.js';

/**
 * What the elements have together. `_all`: those that are shown now, as `partBy` has them. `_hears`: what every root listens to, `[type, f, whether before others]`. `_page`:
 * what the window listens to, as long as there is one, in the same way. `_about`: the package with its version. `_css` becomes `_sheet`, and `_begin` is what the program does before its first
 * component is made. `_end` is its `on stop`, and `_failed` what has stopped it. `_language` and `_way` are those of its texts. `_dark`: whether the page is. `_looks` and `_system` are what tells of another `color-scheme`. `_watch` is given each root, if somebody wants to know what changes there.
 * `_still`: the sheet that keeps the page from scrolling. `_pulls`: the focus is taken from the page. `_escapes`: a layer has used Escape, which is still down. `_ruler`: the element in which texts are measured. `_hintKey`: `onHintKey`, once
 * there was a hint. `_focuses`: the page gives an element the focus, and nobody has moved it there. `_opens`: a component is
 * made for an element. `_goes`: the focus is on its way out of a root to another view, and nothing has it.
 */
export const guests = {
  _all: new Set, _hears: [], _page: [], _about: '', _css: '', _sheet: undefined, _begin: undefined, _end: undefined, _failed: undefined, _language: 'en', _way: 'ltr', _dark: false, _looks: undefined, _system: undefined, _watch: undefined, _still: undefined, _pulls: false, _escapes: false, _ruler: undefined, _hintKey: undefined, _focuses: false, _opens: false, _goes: false,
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
  if (guests._hears.some(one => one[0] === type && one[1] === f && one[2] === isFirst)) return;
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
  if (isOutside(e)) giveHeard(e);
};
/** What each root would do with an event of its own. */
const giveHeard = e => { for (const isFirst of [true, false]) guests._hears.forEach(([type, f, first]) => { if (type === e.type && first === isFirst) f(e) }) };
/** Text that is typed stays in here: a page may have shortcuts of one letter, and look at the element of an event, which is no field out there. In a layer, all keys do: arrows in a menu mean nothing outside. */
export const onTyped = e => {
  if (!e.ctrlKey && !e.metaKey && (e.target.matches?.('input,textarea') && !/^(Tab|Escape|F\d+|Shift|Control|Alt|AltGraph|Meta)$/.test(e.key)
    || layerOf(e.target)                                        //?LAYER
  )) e.stopPropagation();
};

/** `announce`, for a `live` view that comes later. What is there when the element opens is read with everything else. */
export const sayNew = (el, urgent) => { guests._opens || sayText(el, urgent) };
/** `<body>` for what is said: that of the element with the view that it is about, or else with the focus, or of one that is seen. In one that is hidden, nobody hears it. */
export const voiceHome = words => {
  const all = [...guests._all], about = words.nodeType ? words : activeHere();
  return (all.find(p => p._root.contains(about)) ?? all.find(p => p._el.checkVisibility()) ?? all[0])._body;
};

/** `parentElement`, on through the edge of a root: what an element is laid out in. */
export const outerOf = el => el.assignedSlot ?? el.parentElement ?? el.getRootNode().host;
/**
 * `scrollerOf` for a lazy list, also out in the page. There, many a view could scroll and never does, because it is as high as what is in it. So the list is very high for a moment.
 * shortcut: it is looked for once, look again in `vanish` when an element is moved into another view that scrolls.
 */
export const scrollerAround = el => {
  const { style } = el, old = style.paddingBottom;
  // The window has what `<body>` says of scrolling, unless `<html>` says something itself.
  const isPage = n => n === document.documentElement || n === document.body && getComputedStyle(document.documentElement).overflowY === 'visible';
  style.paddingBottom = '1000000px';
  let at = outerOf(el);
  while (at && !isPage(at) && !(/auto|scroll/.test(getComputedStyle(at).overflowY) && at.scrollHeight > at.clientHeight + 1)) at = outerOf(at);
  style.paddingBottom = old;
  return at && !isPage(at) ? at : document.scrollingElement ?? document.documentElement;
};

// Layers. The browser shows those of a root above all of the page, whatever is around the element.
/** What has the focus, also in an element of somebody else that hides what is in it. */
export const focusOfPage = () => {
  let el = document.activeElement;
  while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
  return el;
};
export const isOfPage = el => ![...guests._all].some(({ _root: root }) => root.contains(el));
/** For `focusin` in a root: `focus.back` also goes to what had the focus in the page. If that is another part, what had it in there is known already, and hasn't lost it to nothing. */
export const notePage = e => {
  const { relatedTarget: from } = e, { _past: past } = focusing;
  if (!from || goesTo(e)) return;
  if (!partBy.has(from)) isOfPage(from) && past.push(from);
  else if (past.at(-1) === null) past.pop();
};
/** `document.documentElement`, for the size of the window. In a page without a `<!doctype>`, `<body>` has it. */
export const seenBox = () => document.compatMode === 'BackCompat' ? document.body : document.documentElement;
/** `document.body.append(wall)`. A new layer isn't in its root yet, and does this again when it is. */
export const appendWall = (el, wall) => {
  wall._isWall = true;
  if (el.isConnected) el.getRootNode().querySelector('m-body').append(wall);
};
/** The page doesn't scroll behind a modal layer, unless the element with it is hidden. That is in a sheet, because another package may want the same, and the page has styles of its own on `<html>`. */
export const holdPage = () => {
  const sheet = guests._still ||= new CSSStyleSheet, others = document.adoptedStyleSheets.filter(one => one !== sheet), holds = layers.some(el => el._layer._modal && el.checkVisibility());
  if (holds === others.length < document.adoptedStyleSheets.length) return;
  // Its scroll bar goes, and its place stays.
  if (holds) sheet.replaceSync(`html{overflow:hidden!important${innerWidth > document.documentElement.clientWidth ? ';scrollbar-gutter:stable!important' : ''}}`);
  document.adoptedStyleSheets = holds ? [...others, sheet] : others;
};
/** Whether nothing of the page is above a layer, such as a dialog of its own or of another package. */
export const isOnTop = el => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return !!atPoint(x + width / 2, y + height / 2);
};
/**
 * Keys for the layer in front, before the page hears of them: Escape wherever the focus is, and all of them if nothing has it. A page may close something on Escape too, and some look
 * when the key comes up.
 */
export const onPageKey = e => {
  // A hint goes alone.
  if (e.type === 'keydown') guests._hintKey?.(e);
  if (e.cancelBubble) return guests._escapes = e.key === 'Escape';
  const { key, type, target } = e, front = frontLayer(), isEscape = key === 'Escape' && !e.ctrlKey && !e.altKey && !e.metaKey;
  if (type === 'keyup' ? !isEscape || !guests._escapes : !front || e.isComposing || !isEscape && target !== document.body || !isOnTop(front)) return;
  guests._escapes = isEscape && type === 'keydown';
  giveHeard(e);
  if (isEscape) e.preventDefault();
  if (e.defaultPrevented) e.stopImmediatePropagation();
};
/** For `focusin` in the page: what is behind a modal layer can't be used, and what is above it can. A page may insist on its own focus in the same way, and wins. */
export const onPageFocus = e => {
  const [front] = frontLayers(), { target } = e;
  if (!front || guests._pulls || !isOutside(e) || !isOnTop(front)) return;
  const { x, y, width, height } = target.getBoundingClientRect();
  if (target.contains(document.elementFromPoint(x + width / 2, y + height / 2))) return;
  guests._pulls = true;
  target.blur(), stopsIn(frontLayers())[0]?.focus();
  guests._pulls = false;
};
/** `e.relatedTarget`, also if it is one of the page: nothing if the pointer leaves the window. */
export const leavesTo = e => e.relatedTarget;
/** The pointer in the page: on its way to a hint, or away from one. Nobody can press a hint, so the page has what happens there. */
export const onPageHint = e => {
  const { type, pointerType, clientX, clientY, relatedTarget } = e;
  if (!hints._on || type === 'pointermove' && !hints._kept || type === 'pointerout' && relatedTarget || !isOutside(e)) return;
  // With `pointerover`, the element of the page would count as one that the mouse is on.
  if (type === 'pointerover') hints._kept = true;
  onHint({ type: type === 'pointerover' ? 'pointermove' : type, pointerType, clientX, clientY, target: null });
};
/** What is done in a layer isn't done to what is around the element, and neither is a press on the wall behind it, or one that goes from one to the other. */
export const stayInLayer = e => {
  const path = e.composedPath();
  if (path.slice(0, path.indexOf(e.currentTarget)).some(n => n._layer || n._isWall) || e.detail && pointed._layers.some(el => el._layer._modal)) e.stopPropagation();
};
/** What is heard outside of the roots, while something is shown. `how` is `addEventListener` or `removeEventListener`. */
export const listenToPage = how => {
  for (const type of ['pointermove', 'pointerup', 'pointercancel', 'selectionchange']) document[how](type, onOutside, true);
  for (const [type, f, isFirst] of guests._page) globalThis[how](type, f, isFirst);
  for (const type of ['keydown', 'keyup']) globalThis[how](type, onPageKey, true);   //?LAYER
  globalThis[how]('focusin', onPageFocus, true);                //?LAYER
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
/** A new root in an element, and in there what `<body>` is for a program. */
const bodyIn = el => {
  const root = el.attachShadow({ mode: 'open' }), body = document.createElement('m-body');
  guests._sheet || (guests._sheet = new CSSStyleSheet).replaceSync(guests._css);
  root.adoptedStyleSheets = [guests._sheet];
  body.className = 'root C';
  body.lang = guests._language;
  body.dir = guests._way;
  root.append(body);
  return body;
};
/** `document.body.append(box)`, for the box that measures texts. It has a root of its own beside `<body>`, because an element with a component can be hidden, and nothing has a size then. */
export const appendRuler = box => {
  const host = guests._ruler ||= document.createElement('m-ruler');
  if (!host.shadowRoot) bodyIn(host).append(box);
  host.style.cssText = 'all:initial!important;position:fixed!important';
  document.documentElement.append(host);
};
/** Shows the component, if it can be. */
export const appear = p => {
  if (p._o || !p._el.isConnected || missingIn(p) >= 0) return;
  if (!guests._all.size) listenToPage('addEventListener'), lookAtPage();
  guests._begin?.(), guests._begin = undefined;
  if (!p._root) {
    p._body = bodyIn(p._el);
    p._root = p._body.parentNode;
    for (const type of ['keydown', 'keypress', 'keyup']) p._root.addEventListener(type, onTyped);
    for (const type of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'dblclick', 'auxclick', 'contextmenu', 'touchstart', 'touchmove', 'touchend', 'wheel']) p._root.addEventListener(type, stayInLayer, { passive: true });   //?LAYER
    p._root.addEventListener('focusin', notePage);              //?BACK
    // The page hears its own `click` of the component, and not that of a button in it as well.
    for (const type of p._of._events) p._root.addEventListener(type, e => e.stopPropagation());
  }
  p._body.dataset.dark = +guests._dark;
  guests._all.add(p);
  p._of._rests.forEach(rest => rest(false));
  guests._watch?.(p._root);
  for (const [type, f, isFirst] of guests._hears) p._root.addEventListener(type, f, isFirst);
  freshNodes().add(p._body);                                   //?ENTER
  guests._opens = true;
  placeNodes(p._o = p._of._make(top, argsOf(p), (name, detail) => p._el.dispatchEvent(new CustomEvent(name, { detail }))), p._body, null);
  guests._opens = false;
};
/** Ends the component, whose nodes are out of the page already. */
export const vanish = p => {
  const o = p._o;
  if (o && p._el.isConnected) showMoved(p._root);               //?LAYER
  if (!o || p._el.isConnected) return;
  p._o = p._usual = undefined;
  kill(o);
  top._in.splice(top._in.indexOf(o), 1);
  p._body.textContent = '';
  guests._all.delete(p);
  // The services go on without it, and nobody could stop what is still heard.
  for (const rest of p._of._rests) if (![...guests._all].some(other => other._of._rests.includes(rest))) rest(true);
  if (!guests._all.size) listenToPage('removeEventListener'), guests._ruler?.remove();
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
  // Nobody can close them anymore, and the page is behind them.  //?LAYER
  layers.splice(0).forEach(el => { el._layer._wall?.remove(), el._layer._back?.destroy(), el.matches(':popover-open') && el.hidePopover() });   //?LAYER
  holdPage();                                                   //?LAYER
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
    focus(options) {
      guests._focuses = true;
      try {
        this.shadowRoot && focusables([partBy.get(this)._body])[0] ? giveFocus(partBy.get(this)._body) : HTMLElement.prototype.focus.call(this, options);
      } finally { guests._focuses = false }
    },
  });
  props.forEach(({ _name: name }, i) => Object.defineProperty(Part.prototype, name, {
    configurable: true, enumerable: true,
    get() { return givenValue(partBy.get(this), i) },
    set(v) { setValue(partBy.get(this), i, v) },
  }));
  customElements.define(tag, Part);
};
