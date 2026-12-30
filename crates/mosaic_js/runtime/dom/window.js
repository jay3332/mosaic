// The window of the small DOM: `install()` gives this process everything that a program expects in a browser, and an empty page. Each call begins with a new one.
// `document.elementFromPoint` isn't there, because the places are not exact: a click goes to the view that is meant. `document.elementNearPoint` is for what is only
// known by its place: what the mouse is on when views have moved under it.
import { boxOf } from './boxes.js';
import { Element, Event, Node, Target, Text, create, events, fragment, state } from './nodes.js';
import { addSheet, forget, isShown, queryHolds, usual, valuesOf } from './styles.js';

class Rect {
  constructor(x, y, width, height) { Object.assign(this, { x, y, width, height, left: x, top: y, right: x + width, bottom: y + height }) }
}
const rectOf = el => {
  if (!isShown(el)) return new Rect(0, 0, 0, 0);
  let { x, y, w, h } = boxOf(el);
  for (let n = el.parentElement; n; n = n.parentElement) {
    if (valuesOf(el).position === 'fixed') break;
    x -= n.scrollLeft, y -= n.scrollTop;
  }
  return new Rect(x, y, w, h);
};
const edge = (el, side) => parseFloat(valuesOf(el)[`border-${side}-width`]) || 0;
const sizes = {
  offsetWidth: el => boxOf(el).w, offsetHeight: el => boxOf(el).h,
  clientWidth: el => boxOf(el).w - edge(el, 'left') - edge(el, 'right'), clientHeight: el => boxOf(el).h - edge(el, 'top') - edge(el, 'bottom'),
  clientLeft: el => edge(el, 'left'), clientTop: el => edge(el, 'top'),
  scrollWidth: el => Math.max(boxOf(el).w, boxOf(el).inside[0]), scrollHeight: el => Math.max(boxOf(el).h, boxOf(el).inside[1]),
};
for (const [name, read] of Object.entries(sizes)) Object.defineProperty(Element.prototype, name, {
  configurable: true, get() { return isShown(this) ? Math.round(read(this)) : 0 },
});
/** How far to scroll along one axis so that something that starts at `at` is in a part of the size `room`, or as much of it as fits. */
const nearest = (at, size, room) => {
  const end = at + size - room;
  return at < 0 && end < 0 ? Math.max(at, end) : at > 0 && end > 0 ? Math.min(at, end) : 0;
};
Object.assign(Element.prototype, {
  // Always as with `nearest`, and at once.
  scrollIntoView() {
    if (!isShown(this)) return;
    for (let n = this; valuesOf(n).position !== 'fixed' && (n = n.parentElement);) {
      if (!/auto|scroll/.test(valuesOf(n)['overflow-x'] + valuesOf(n)['overflow-y'])) continue;
      const own = rectOf(this), around = rectOf(n), { scrollLeft, scrollTop } = n;
      n.scrollBy({ left: nearest(own.x - around.x - n.clientLeft, own.width, n.clientWidth), top: nearest(own.y - around.y - n.clientTop, own.height, n.clientHeight) });
      if (n.scrollLeft !== scrollLeft || n.scrollTop !== scrollTop) n.dispatchEvent(new Event('scroll'));
    }
  },
  getBoundingClientRect() { return rectOf(this) },
  getClientRects() { return isShown(this) ? [rectOf(this)] : [] },
  checkVisibility({ visibilityProperty } = {}) {
    // What isn't painted has its place all the same.
    for (let n = this.parentElement; n; n = n.parentElement) if (valuesOf(n)['content-visibility'] === 'hidden') return false;
    return isShown(this, visibilityProperty);
  },
});

/** Two dimensions of the matrix that browsers have. */
class DOMMatrix {
  constructor(text) {
    Object.assign(this, { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 });
    if (Array.isArray(text)) [this.a, this.b, this.c, this.d, this.e, this.f] = text;
    else if (typeof text === 'string') for (const [, name, inside] of text.matchAll(/(\w+)\(([^()]*)\)/g)) {
      const all = inside.split(/[\s,]+/).filter(part => part), [x = 0, y] = all.map(parseFloat);
      const turn = /rad$/.test(all[0]) ? x * 180 / Math.PI : /turn$/.test(all[0]) ? x * 360 : x;
      if (name === 'matrix') this.multiplySelf(new DOMMatrix(all.map(parseFloat)));
      else if (name === 'rotate') this.rotateSelf(turn);
      else if (name === 'scale') this.scaleSelf(x, y);
      else if (/^translate/.test(name)) this.translateSelf(name === 'translateY' ? 0 : x, name === 'translateY' ? x : y);
    }
  }
  multiplySelf({ a, b, c, d, e, f }) {
    const m = { ...this };
    return Object.assign(this, {
      a: m.a * a + m.c * b, b: m.b * a + m.d * b, c: m.a * c + m.c * d, d: m.b * c + m.d * d, e: m.a * e + m.c * f + m.e, f: m.b * e + m.d * f + m.f,
    });
  }
  multiply(other) { return new DOMMatrix(this.toArray()).multiplySelf(other) }
  translateSelf(x = 0, y = 0) { return this.multiplySelf({ a: 1, b: 0, c: 0, d: 1, e: x, f: y }) }
  scaleSelf(x = 1, y = x) { return this.multiplySelf({ a: x, b: 0, c: 0, d: y, e: 0, f: 0 }) }
  rotateSelf(degrees) { const t = degrees * Math.PI / 180; return this.multiplySelf({ a: Math.cos(t), b: Math.sin(t), c: -Math.sin(t), d: Math.cos(t), e: 0, f: 0 }) }
  inverse() {
    const { a, b, c, d, e, f } = this, size = a * d - b * c;
    return new DOMMatrix([d / size, -b / size, -c / size, a / size, (c * f - d * e) / size, (b * e - a * f) / size]);
  }
  invertSelf() { return Object.assign(this, this.inverse()) }
  transformPoint({ x = 0, y = 0 }) { return { x: this.a * x + this.c * y + this.e, y: this.b * x + this.d * y + this.f } }
  toArray() { return [this.a, this.b, this.c, this.d, this.e, this.f] }
  toString() { return `matrix(${this.toArray().join(', ')})` }
}
/** Tells about sizes and changes only when a test asks for them itself. */
class Observer { observe() {} unobserve() {} disconnect() {} takeRecords() { return [] } }
/** Tells nobody by itself. Whoever watches all of the page, with its attributes, can ask whether something has changed since the last question. */
class Changes extends Observer {
  seen = undefined;
  observe(_, { subtree, attributes }) { if (subtree && attributes) this.seen = state.version }
  takeRecords() {
    const { version } = state, isNew = this.seen !== undefined && this.seen !== version;
    if (isNew) this.seen = version;
    return isNew ? [{}] : [];
  }
}
class Store {
  all = new Map;
  getItem(key) { return this.all.get(String(key)) ?? null }
  setItem(key, value) { this.all.set(String(key), String(value)) }
  removeItem(key) { this.all.delete(String(key)) }
  clear() { this.all.clear() }
}

const SIZED = /^(width|height)$/;
const computed = el => {
  const own = valuesOf(el);
  return new Proxy({}, {
    get: (_, name) => {
      if (name === 'getPropertyValue') return name => own[name] ?? usual(name);
      if (typeof name !== 'string') return undefined;
      const key = name.replace(/[A-Z]/g, c => '-' + c.toLowerCase());
      if (SIZED.test(key) && isShown(el)) return boxOf(el)[key[0]] + 'px';
      return own[key] ?? usual(key);
    },
  });
};

/** The topmost element at a point, as `elementFromPoint` finds it in a browser, as far as places are known here. */
const hitIn = (el, x, y, left = 0, top = 0) => {
  const v = valuesOf(el);
  if (v.display === 'none' || el.inert || v['pointer-events'] === 'none' || v['content-visibility'] === 'hidden') return null;
  // `left`, `top`: how far what is around it is scrolled.
  const box = boxOf(el), isIn = x + left >= box.x && x + left < box.x + box.w && y + top >= box.y && y + top < box.y + box.h;
  // Nobody knows where in a text a part of it is.
  if (!isIn && /^(auto|scroll|hidden|clip)$/.test(v['overflow-x']) || isIn && el.hasAttribute('data-text')) return isIn ? el : null;
  const { scrollLeft, scrollTop } = el;
  for (const c of [...el.children].reverse()) {
    const hit = valuesOf(c).position !== 'fixed' && hitIn(c, x, y, left + scrollLeft, top + scrollTop);
    if (hit) return hit;
  }
  return isIn && v.visibility !== 'hidden' ? el : null;
};
/** What was asked last, and what was there: the same as long as nothing in the page has changed. */
let asked = '', there = null;
const elementNearPoint = (x, y) => {
  const question = [x, y, state.version, state.scrolls, globalThis.innerWidth, globalThis.innerHeight].join();
  if (question !== asked) asked = question, there = lookAt(x, y);
  return there;
};
const lookAt = (x, y) => {
  const { body, documentElement } = state.window.document, front = [...body.querySelectorAll('*')].filter(el => valuesOf(el).position === 'fixed')
    .sort((a, b) => (a.isOpen || 0) - (b.isOpen || 0)).reverse();
  for (const el of front) {
    if (!isShown(el) || el.closest('[inert]')) continue;
    const hit = hitIn(el, x, y);
    // Nothing behind a modal layer can be reached. One that can change is a dialog also while it isn't modal.
    if (hit || el.hasAttribute('aria-modal')) return hit || el;
  }
  return hitIn(body, x, y) || documentElement;
};

const newDocument = () => {
  const document = new Node(9), html = create('html'), head = create('head'), body = create('body');
  html.append(head, body);
  document.appendChild(html);
  const own = {
    documentElement: html, head, body, scrollingElement: html, hidden: false, visibilityState: 'visible', readyState: 'complete', defaultView: globalThis,
    timeline: { get currentTime() { return performance.now() } }, fonts: Object.assign(new Target, { ready: Promise.resolve(), load: async () => [] }), styleSheets: [],
    title: '', createElement: create, createElementNS: (_, name) => create(name), createTextNode: text => new Text(3, String(text)),
    createComment: text => new Text(8, String(text)), createDocumentFragment: fragment,
    adoptNode: node => node, importNode: (node, deep) => node.cloneNode(deep), getAnimations: () => [], hasFocus: () => true, exitFullscreen: async () => {},
    elementNearPoint, getElementById: id => document.querySelectorAll('[id]').find(el => el.id === id) || null,
  };
  for (const [name, value] of Object.entries(Object.getOwnPropertyDescriptors(own))) Object.defineProperty(document, name, { ...value, configurable: true });
  Object.defineProperties(document, {
    activeElement: { get: () => state.focus?.isConnected ? state.focus : body },
    dir: { get: () => html.dir, set: value => { html.dir = value } },
  });
  return document;
};
const newLocation = address => {
  const url = new URL(address), location = { url, origin: url.origin, host: url.host, assign() {}, reload() {}, toString: () => url.href };
  for (const part of ['href', 'pathname', 'search', 'hash']) Object.defineProperty(location, part, { get: () => url[part] });
  return location;
};
const newHistory = location => ({
  length: 1, state: null, scrollRestoration: 'auto', back() {}, forward() {}, go() {},
  pushState(value, _, to) { this.replaceState(value, _, to), this.length++ },
  replaceState(value, _, to) { this.state = value, to != null && (location.url.href = new URL(to, location.url).href) },
});

/** Begins with an empty page. `css`: the style sheet of the program. */
export const install = ({ css = '', width = 1280, height = 800, address = 'http://localhost/' } = {}) => {
  forget();
  addSheet(css);
  state.focus = state.over = state.down = null;
  state.problems = [];
  const document = newDocument(), location = newLocation(address), about = new Target;
  state.window = globalThis;
  const own = {
    ...events, Event, Node, Element, HTMLElement: Element, DOMMatrix, DOMRect: Rect, ResizeObserver: Observer, MutationObserver: Changes, IntersectionObserver: Observer,
    window: globalThis, self: globalThis, document, location, history: newHistory(location), localStorage: new Store, sessionStorage: new Store,
    innerWidth: width, innerHeight: height, devicePixelRatio: 1, scrollX: 0, scrollY: 0, frameElement: null, listeners: undefined,
    addEventListener: about.addEventListener.bind(globalThis), removeEventListener: about.removeEventListener.bind(globalThis),
    dispatchEvent: about.dispatchEvent.bind(globalThis),
    getComputedStyle: computed, matchMedia: text => Object.assign(new Target, { media: text, matches: queryHolds(text) }),
    requestAnimationFrame: f => setTimeout(() => f(performance.now())), cancelAnimationFrame: clearTimeout, scrollTo() {}, scrollBy() {}, open: () => null,
    CSS: { escape: text => String(text).replace(/[^\w-]|^\d/g, c => '\\' + c), supports: () => false },
    Path2D: class {
      addPath() {} arc() {} arcTo() {} bezierCurveTo() {} closePath() {} ellipse() {} lineTo() {} moveTo() {} quadraticCurveTo() {} rect() {} roundRect() {}
    },
    ImageData: class { constructor(data, width, height) { Object.assign(this, { data, width, height }) } },
    navigator: { language: 'en-US', languages: ['en-US'], onLine: true, platform: 'Linux x86_64', userAgent: 'Node' },
  };
  for (const [name, value] of Object.entries(own)) Object.defineProperty(globalThis, name, { value, writable: true, configurable: true });
  return document;
};
/** What went wrong in listeners since the page began. */
export const problems = () => state.problems;
