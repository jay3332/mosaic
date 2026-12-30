// `render` in tests, and what `TestView` and `Found` see and do: the hands of a person, and the eyes of assistive technology. A `TestView` is
// `{ _el, _events }`, and a `Found` is an element. What a person would do is sent as events of the DOM, together with what a browser does by itself after them,
// because it does that only for real ones. So the code of a program runs as it does for people.
import { stop, stopped } from './stop.js';
import { closing, finish, inside, untilIdle } from './outside.js';
import { wait, waits, wake } from './task.js';
import { advance } from './test.js';
import { child, kill, now, top, turn } from './tree.js';
import { placeNodes } from './block.js';
import { carryAlong, carrying } from './carry.js';
import { isBefore } from './effect.js';
import { count, graphemes } from './text.js';
import { canScroll, chain, isDisabled, isLink, isMirrored, isNews, nearest, isApple, press } from './event.js';
import { focusables, giveFocus, stopsIn } from './focus.js';
import { selectIn } from './field.js';
import { pressForPad } from './gamepad.js';
import { placeOfAddress } from './launch.js';
import { frontLayers, hints, placeLayers, placing } from './layer.js';
import { lookOver, setFull, setSight, sight, surroundings } from './env.js';
import { freshNodes, onTransition, playNow } from './motion.js';
import { checkSizes, observed, scrollFor } from './scroll.js';
import { isInternal } from './router.js';
import { titleIn } from './service.js';

/** `_view`: the window that a test looks at. `_over`: what the mouse is on, and `_at` where it is. `_looks`, `_left`: see `isNews`. `_time`: how much time has
 * passed, in ms. */
export const hands = { _view: undefined, _over: undefined, _at: undefined, _looks: 0, _left: undefined, _time: 0 };

/** Names of the std's `Role`, by number. */
export const ROLES = [
  'generic', 'button', 'link', 'heading', 'text', 'image', 'text_field', 'search_field', 'checkbox', 'switch', 'radio', 'radio_group', 'slider', 'stepper',
  'progress', 'combo_box', 'list_box', 'option', 'list', 'list_item', 'tree', 'tree_item', 'table', 'table_row', 'cell', 'column_header', 'tab_list', 'tab',
  'tab_panel', 'menu', 'menu_bar', 'menu_item', 'dialog', 'alert_dialog', 'alert', 'status', 'tooltip', 'group', 'toolbar', 'form', 'separator', 'main',
  'navigation', 'banner', 'footer', 'aside', 'article', 'region', 'search',
];
/** Those that ARIA has another word for, and elements that have a role by themselves. */
export const WORDS = {
  __proto__: null, img: 'image', textbox: 'text_field', searchbox: 'search_field', radiogroup: 'radio_group', spinbutton: 'stepper', progressbar: 'progress',
  combobox: 'combo_box', listbox: 'list_box', listitem: 'list_item', treeitem: 'tree_item', grid: 'table', row: 'table_row', columnheader: 'column_header', tablist: 'tab_list',
  tabpanel: 'tab_panel', menubar: 'menu_bar', menuitem: 'menu_item', menuitemcheckbox: 'menu_item', alertdialog: 'alert_dialog', contentinfo: 'footer',
  complementary: 'aside',
};
export const TAGS = {
  __proto__: null, button: 'button', a: 'link', h1: 'heading', h2: 'heading', h3: 'heading', h4: 'heading', h5: 'heading', h6: 'heading', ul: 'list',
  li: 'list_item', main: 'main', nav: 'navigation', aside: 'aside', article: 'article', section: 'region', search: 'search',
  textarea: 'text_field',
};
/** Those whose name is the text in them. */
export const NAMED = 'text heading link button checkbox switch radio option tab menu_item tree_item cell column_header'.split(' ');

/** What has changed in the page since everything was at rest: only then is there something to do in a frame without motion. */
export const mutations = { _seen: undefined, _some: false };
export const hasChanged = () => {
  if (!mutations._seen) {
    mutations._seen = new MutationObserver(() => { mutations._some = true });
    mutations._seen.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    return true;
  }
  return mutations._seen.takeRecords().length > 0 || mutations._some;
};
/** Lets the program go on until nothing is left to do, also with what a browser tells it after a frame. */
export const rest = () => {
  for (let round = 0, old; ; round++) {
    // What stopped the program was in a handler, and events don't pass that on.
    if (stopped._by) throw stopped._by;
    untilIdle();
    if (endWaits()) untilIdle();
    document.dispatchEvent(new Event('selectionchange'));
    playNow();
    holdMotion();
    const all = [...document.body.querySelectorAll('*')], measured = all.filter(el => observed._of.has(el)),
      scrolls = all.filter(el => /auto|scroll/.test(getComputedStyle(el).overflowY));
    checkSizes(measured);
    const isMoved = all.filter(el => el._arrange?.()).length;
    [globalThis, ...scrolls].forEach(el => el.dispatchEvent(new Event('resize')));
    placeLayers();
    scrolls.forEach(el => {
      const top = el.scrollTop;
      const isMoved = el._follow?.();
      if (isMoved || el.scrollTop !== top) el.dispatchEvent(new Event('scroll'));
      el._tell?.();
    });
    const sizes = [...measured, ...scrolls].map(el => el.clientWidth + 'x' + el.scrollHeight + ' ' + el.scrollTop).join();
    if (sizes === old && !isMoved
      && !now._first.length                                                                                         //?AFTER
      && !lookUnderMouse()
    ) {
      hasChanged();
      mutations._some = false;
      return document.activeElement === document.body || tabGoesOnAt(document.activeElement);
    }
    old = sizes;
    if (round === 100) stop('turn.endless', 'the program needs one frame after the other, without an end');
  }
};

// Motion. In a window with `motion: true`, all that moves goes by the clock of the test: the browser's animations stand still, and are put to where they are by
// then. In all others there is none, because a test would have to wait for it.

/** Every animation that is known, with the time at which it began. */
export const plays = new Map;
export const endOf = a => a.effect.getComputedTiming().endTime;
/** On their way to an end. What repeats forever isn't. */
export const onTheirWay = () => [...plays.keys()].filter(a => a.playState === 'paused' && a.effect.target?.isConnected && endOf(a) < Infinity);
/** Takes what has begun since the last look out of the hands of the browser. */
export const holdMotion = () => {
  let isNew = false;
  for (const a of document.getAnimations?.() || []) if (!plays.has(a)) {
    isNew = true;
    // The browser tells it later.
    if (a.transitionProperty) onTransition({ target: a.effect.target, propertyName: a.transitionProperty });
    a.pause();
    a.currentTime = 0;
    plays.set(a, hands._view._moves ? hands._time : -Infinity);
  }
  if (isNew) passMotion(0);
};
export const passMotion = ms => {
  hands._time += ms;
  carryAlong(ms)?.dispatchEvent(new Event('scroll'));            //?CARRY
  plays.forEach((start, a) => {
    if (a.playState === 'idle') return plays.delete(a);
    if (a.playState !== 'paused') return;
    const at = hands._time - start, end = endOf(a);
    if (at < end) a.currentTime = at;
    else end < Infinity ? a.finish() : a.cancel();
  });
  // Those that have gone away.
  const isGoing = a => a.playState === 'paused' && a.effect.getTiming().fill === 'forwards';
  document.querySelectorAll('[inert]').forEach(el => el._leaves && el._over && !el.getAnimations({ subtree: true }).some(isGoing) && el._over());
};
/** `after` for views. */
export const viewWaits = (ms, f) => {
  const list = inside._waits, wait = [hands._time + ms, f];
  let i = list.length;
  while (i && list[i - 1][0] > wait[0]) i--;
  list.splice(i, 0, wait);
  return () => {
    i = list.indexOf(wait);
    if (i >= 0) list.splice(i, 1);
  };
};
/** How long it is until a view has waited long enough. */
export const nextWait = () => {
  const left = (inside._waits[0]?.[0] ?? Infinity) - hands._time;
  // Sums of times aren't exact.
  return left > 1e-6 ? left : 0;
};
/** Goes on with the views that have. True if there were any. */
export const endWaits = () => {
  // Those that come while these go on have to wait for the next round.
  const due = inside._waits.filter(([at]) => at <= hands._time + 1e-6);
  for (const wait of due) if (inside._waits.includes(wait)) {
    inside._waits.splice(inside._waits.indexOf(wait), 1);
    turn(wait[1]);
  }
  return !!due[0];
};
/** Lets time pass for the program and for what moves. */
export const passTime = ms => {
  const clocks = [...inside._clocks];
  clocks.forEach(([o, at], i) => advance(o, at, ms, i > 0));
  if (clocks[0]) return;
  for (let left = ms; ;) {
    const step = Math.max(Math.min(nextWait(), left), 0);
    inside._passed += step;
    passMotion(step);
    rest();
    if (!(left -= step)) return;
  }
};
/** Until nothing moves but what repeats forever. */
export const settleAll = view => {
  using(view);
  rest();
  for (let left = 10000; onTheirWay()[0]; left -= 16) {
    if (left <= 0) stop('test.waits', `after 10s, something still moves: ${[...new Set(onTheirWay().map(a => nameOf(a.effect.target)))].sort().join(', ')}`);
    passTime(16);
  }
};
/** Looks at a window with everything where it is without motion. What repeats is at its start. */
export const atRest = look => {
  const all = [...plays.keys()].filter(a => a.playState === 'paused').map(a => [a, a.currentTime]);
  all.forEach(([a]) => { a.currentTime = endOf(a) < Infinity ? endOf(a) : 0 });
  const seen = look();
  all.forEach(([a, at]) => { a.currentTime = at });
  return seen;
};
/**
 * No event of a test makes a view `:hover` or `:active` in a browser. So styles ask for `data-hover` and `data-active` there, which `markUnder` sets on what
 * these would be true for.
 */
const marked = selector => selector.replace(/:(hover|active)(?![\w-])/g, '[data-$1]');
const markUnder = (name, target) => {
  document.querySelectorAll(`[${name}]`).forEach(n => n.contains(target) || n.removeAttribute(name));
  for (let n = target; n?.setAttribute; n = n.parentNode) if (!n.hasAttribute(name)) n.setAttribute(name, '');
};
/** Media queries can't be told what a test has said about the device, so they get another condition: one that is always true, or never. */
export const followMedia = () => {
  const said = [[/\(prefers-reduced-motion:\s*([\w-]+)\)/g, 'reduce', surroundings._less], [/\(hover:\s*([\w-]+)\)/g, 'hover', surroundings._hovers]];
  const look = rules => {
    for (const rule of rules) {
      if (rule.media) {
        rule._media ??= rule.media.mediaText;
        const text = said.reduce((all, [query, yes, holds]) => holds === undefined ? all
          : all.replace(query, (_, want) => want === yes === holds ? '(min-width:0)' : '(max-width:0)'), rule._media);
        if (rule.media.mediaText !== text) rule.media.mediaText = text;
      }
      if (document.elementFromPoint && rule.selectorText && marked(rule.selectorText) !== rule.selectorText) rule.selectorText = marked(rule.selectorText);
      if (rule.cssRules) look(rule.cssRules);
    }
  };
  for (const sheet of document.styleSheets || []) look(sheet.cssRules);
};

/** The page of a test shows nothing but what is rendered. */
export const prepareTest = () => {
  const { matchMedia } = globalThis, define = (of, name, get) => Object.defineProperty(of, name, { get, configurable: true });
  define(document, 'hidden', () => !hands._view?._moves);
  define(document, 'timeline', () => ({ currentTime: hands._time }));
  if (matchMedia) globalThis.matchMedia = query => {
    const said = query === '(prefers-reduced-motion:reduce)' ? surroundings._less : query === '(hover:hover)' ? surroundings._hovers : undefined;
    return said === undefined ? matchMedia(query) : { matches: said, addEventListener() {} };
  };
  if (document.elementFromPoint) {
    const { matches } = Element.prototype;
    Element.prototype.matches = function (selector) { return matches.call(this, marked(selector)) };
  }
  const still = ['', ' *', ' ::before', ' ::after'].map(part => '[data-still]' + part);
  document.head.insertAdjacentHTML('beforeend', `<style>html,body,${still}{transition:none!important;animation:none!important}</style>`);
  // What the browser tells later was told at once, by `rest`, `scrollWith` and `holdMotion`.
  ['scroll', 'resize', 'transitionrun'].forEach(name => addEventListener(name, e => { if (e.isTrusted) e.stopImmediatePropagation() }, true));
};
/** The size of the page is that of the frame that it is in. */
export const setSize = (width, height) => {
  const frame = globalThis.frameElement;
  if (frame) frame.style.width = width + 'px', frame.style.height = height + 'px';
  else globalThis.innerWidth = width, globalThis.innerHeight = height;
};
/**
 * `prepare(up, events)` puts what the test gives into the scope of `up`, the owner of the window. It gives a function that makes the component there, which puts
 * what it tells its parent into `events`.
 */
export const renderTest = (o, prepare, [width, height] = [1280, 800]) => {
  if (!hands._view) prepareTest();
  untilIdle();
  const up = child(o), usual = inside._moves,
    view = { _events: [], _el: document.createElement('div'), _root: undefined, _size: [width, height], _moves: false, _up: up, _make: undefined, _sight: { _subs: undefined, _visible: true, _active: true, _full: false } };
  up._scope = { __proto__: up._scope, _sight: view._sight };
  sight._all.push(view._sight);
  view._el.className = 'C';
  view._el._shows = view;
  document.body.append(view._el);
  bringUp(view);
  turn(() => {
    lookOver();
    view._make = prepare(up, view._events);
    view._moves = inside._moves;
    view._el.toggleAttribute('data-still', !view._moves);
    fillWindow(view);
  });
  inside._moves = usual;
  inside._motion = { _goes: () => !!onTheirWay()[0], _pass: passMotion, _frame: () => { if (hands._view._moves || !nextWait() || hasChanged()) rest() }, _next: nextWait };
  waits._after = viewWaits;
  followMedia();
  rest();
  return view;
};
export const fillWindow = view => {
  const made = view._root = top._root = view._make();
  freshNodes().add(view._el);                                  //?ENTER
  placeNodes(made, view._el, null);
};
/**
 * `view.restart()`: closes the program and opens it again. What the test has given stays, and so do the services that something on another screen uses, and those
 * with these names: the clock and the random numbers. The others end, the last made first.
 */
export const restart = (view, names) => {
  using(view);
  rest();
  const { _up: up, _el: el, _root: root, _events: events } = view, home = up._scope._home || top, all = up._up._in;
  turn(() => {
    kill(root);
    up._in.splice(up._in.indexOf(root), 1);
    el.textContent = '';
    // The new window is the last one that was opened.
    all.push(...all.splice(all.indexOf(up), 1));
  });
  for (const o of home._in.slice(0, home._services).reverse()) {
    const name = Object.keys(home._made).find(name => home._made[name]() === o);
    // The code of the test itself is on no screen.
    if (!name || names.includes(name) || [...o._users || []].some(user => user._path >= 0 && user !== up._up && user !== top)) continue;
    turn(() => {
      delete home._made[name];
      kill(o);
      home._in.splice(home._in.indexOf(o), 1);
      home._services--;
    });
  }
  events.length = 0;
  turn(() => {
    setSight(view._sight, true, true);
    setFull(view._sight, false);
    lookOver();
    fillWindow(view);
  });
  rest();
};
/** Where the element of a window is. One can be 41.5px wide, but the page in a frame has whole pixels, so its edges aren't enough. */
const windowPlace = ({ _size: [width, height] }) => `position:fixed;left:0;top:0;width:${width}px;height:${height}px`;
/** Several can be rendered, each in a window of its own, of which the page shows one. The others keep their size and what moves in them: `display:none` would end that. */
export const bringUp = view => {
  if (hands._view === view) return;
  if (hands._view) {
    hands._view._focus = document.activeElement;
    hands._view._el.style.cssText = windowPlace(hands._view) + ';z-index:-1;pointer-events:none;content-visibility:hidden';
  }
  hands._view = view;
  placing._window = view._el;
  view._el.style.cssText = windowPlace(view);
  setSize(...view._size);
  top._root = view._root;
  hints._left = view._focus;
  view._focus?.focus();
};
/** Everything that the program has done until now, also with the frames after it. Something else than the window that is used can have changed it, such as a service. */
const catchUp = () => {
  untilIdle();
  if (!now._busy && hands._view && hasChanged()) rest();
};
/** Before something is done with a window. */
export const using = view => {
  catchUp();
  bringUp(view);
  return view._el;
};
/** The element with the window that a view is in. */
export const windowOf = el => {
  while (el && el.parentNode !== document.body) el = el.parentNode;
  return el;
};
/** Before something is asked about a view, or done with it: brings up its window. */
export const viewOf = el => {
  if (!el.isConnected) stop('test.gone', 'this view has been removed');
  catchUp();
  if (!el.isConnected) stop('test.gone', 'this view has been removed');
  const view = windowOf(el)?._shows;
  view && bringUp(view);
  return el;
};

// What there is to see.

/** Whether a node is behind the modal layer in front. */
export const behind = () => {
  const front = frontLayers();
  return el => !!front[0] && !front.includes(nearest(el, n => n._layer));
};
export const isShown = el => el.getAttribute('aria-hidden') !== 'true' && !el.inert && (el.checkVisibility?.({ visibilityProperty: true }) ?? true);
export const isField = el => /^(input|textarea)$/.test(el.localName);
export const isControl = el => isField(el) || !!el._click || isLink(el);
/** The generator marks the elements of `Text`, for tests only: with `role` if the program gives it one. */
export const isText = el => el.hasAttribute('data-text');
export const typed = el => el.type === 'password' ? '•'.repeat(count(el.value)) : el.value;
export const ownLabel = el => el.getAttribute(el.localName === 'img' ? 'alt' : 'aria-label') || '';
export const roleOf = el => {
  const word = el.getAttribute('role'), name = el.localName;
  // Any other role of a text is only there because it has a name.
  if (word && el.getAttribute('data-text') !== '') return WORDS[word] || word;
  if (name === 'input') return el.type === 'search' ? 'search_field' : 'text_field';
  if (name === 'a' && !el.hasAttribute('href')) return el._click ? 'button' : 'generic';
  if (TAGS[name]) return TAGS[name];
  if (el._click) return 'button';
  if (isText(el)) return el.textContent && 'text' || 'generic';
  if (!ownLabel(el) || el.localName === 'span' && el.parentNode.closest('[data-text]')) return 'generic';
  return name === 'img' || name === 'svg' ? 'image' : 'group';
};
/** Whether it is a `Span`, whose text belongs to the `Text` around it. */
export const isPiece = el => !isText(el) && !!el.closest('[data-text]');
/** The texts in a view and the labels of its pictures, without layers that belong to it. */
export const textsInside = el => {
  if (isPiece(el)) return el.textContent;
  const all = [], look = (n, isFirst) => {
    if (!isFirst && (n._layer || !isShown(n))) return;
    if (isText(n)) all.push(n.textContent);
    else if (/^(img|svg)$/.test(n.localName)) all.push(ownLabel(n));
    else for (const child of n.children) look(child);
  };
  look(el, true);
  return all.filter(text => text).join(' ');
};
/** A view as assistive technology sees it. */
export const describe = el => {
  const role = roleOf(el), state = name => el.getAttribute('aria-' + name), shown = state('valuenow'), told = el.getAttribute('data-value') ?? state('valuetext'), more = state('description') || '';
  return {
    _el: el,
    _role: role,
    // A row that can be pressed gets the focus, and then it is read as a whole. What is in it stays there, too.
    _label: ownLabel(el) || (NAMED.includes(role) || role === 'table_row' && isControl(el) ? textsInside(el) : ''),
    _value: isField(el) ? typed(el) : told || (told === '' ? more : shown === null ? '' : float32Text(+shown)),
    // Of what isn't a control, the value is the description.
    _hint: told === '' ? '' : more,
    _level: +(state('level') || /^h[1-6]$/.test(el.localName) && el.localName[1] || 0),
    _checked: state('checked') || state('pressed') || '',
    _selected: state('selected') === 'true' || /^(page|true)$/.test(state('current')),
    _expanded: state('expanded') || '',
    _disabled: !!isDisabled(el),
    _depth: 0,
  };
};
/** The accessibility tree of a window, each item before those in it. */
export const itemsIn = root => {
  const all = [], isBehind = behind(), look = (el, depth, labelled) => {
    if (!isShown(el)) return;
    if (el._layer) labelled = false;
    if (!isBehind(el) && (!labelled || isControl(el) || el.hasAttribute('tabindex'))) {
      const item = describe(el);
      if (item._role !== 'generic') {
        item._depth = depth++;
        labelled ||= NAMED.includes(item._role) && !ownLabel(el);
        all.push(item);
      }
    }
    if (el.localName !== 'svg') for (const child of el.children) look(child, depth, labelled);
  };
  for (const el of root.children) look(el, 0, false);
  return all;
};
/** Those inside of a view as they are in its window, without itself. The outermost have the depth 0. */
export const itemsWithin = el => {
  const items = itemsIn(windowOf(viewOf(el))).filter(i => i._el !== el && el.contains(i._el)), least = Math.min(...items.map(i => i._depth));
  items.forEach(i => { i._depth -= least });
  return items;
};
export const calledAs = (role, label) => role + (label && ' ' + JSON.stringify(label));
/** The one view that there has to be in a window, or in the view `el`. */
export const only = (found, what, view, el) => {
  if (found.length === 1) return found[0];
  const items = el ? itemsWithin(el) : itemsIn(view._el), lines = items.slice(0, 100).map(i => '\n' + '  '.repeat(i._depth + 1) + calledAs(i._role, i._label));
  const around = el && describe(el), where = around ? ` in this ${calledAs(around._role === 'generic' ? 'view' : around._role, around._label)}` : '';
  stop('test.not_found', (found.length ? `there are ${found.length} views where one ${what} is meant` : `there is no ${what}`) + where
    + (lines.length ? (el ? '. In it are:' : '. On the screen are:') + lines.join('') : el ? '. Nothing is in it' : '. Nothing is on the screen')
    + (items.length > 100 ? `\n  and ${items.length - 100} more` : ''));
};
export const fitting = (items, role, label) => items.filter(i => i._role === ROLES[role] && (!label || i._label === label)).map(i => i._el);
export const withRole = (view, role, label) => fitting(itemsIn(using(view)), role, label);
export const findOne = (view, role, label) => only(withRole(view, role, label), calledAs(ROLES[role], label), view);
export const findAll = withRole;
export const findWithin = (el, role, label) => only(fitting(itemsWithin(el), role, label), calledAs(ROLES[role], label), undefined, el);
export const findAllWithin = (el, role) => fitting(itemsWithin(el), role);
export const isThere = (view, role, label) => withRole(view, role, label).length > 0;
export const findById = (view, id) => only([...using(view).querySelectorAll('[id]')].filter(el => el.id === id), `view with the id ${JSON.stringify(id)}`, view);
export const eventsOf = view => {
  using(view);
  return view._events.slice();
};
/** Texts one below the other, and those beside each other in one line. */
export const linesOf = (roots, isBehind) => {
  let all = '', last;
  const look = el => {
    if (!isShown(el)) return;
    const text = isText(el) ? el.textContent : isField(el) ? typed(el) || el.placeholder : undefined;
    if (text === undefined) return [...el.children].forEach(look);
    if (!text || isBehind(el)) return;
    const own = el.getBoundingClientRect();
    if (last) all += Math.min(last.bottom, own.bottom) - Math.max(last.top, own.top) > Math.min(last.height, own.height) / 2 ? ' ' : '\n';
    all += text;
    last = own;
  };
  roots.forEach(look);
  return all;
};
export const textOf = view => linesOf([...using(view).children], behind());
// A view that was found is looked at even if something is in front of it.
export const textIn = el => isPiece(viewOf(el)) ? el.textContent : linesOf([viewOf(el)], () => false);
export const titleBy = view => titleIn(view._up) ?? '';
/** `window.announce` in a test. It belongs to the window that is used now. */
export const testSay = words => (carrying._said.push([placing._window, words]), true);
/** `window.set_full_screen` in a test. The window that is used now always does it. */
export function* testFill(on) {
  const own = placing._window?._shows._sight;
  return yield wait(done => finish(() => {
    own && turn(() => {
      setFull(own, on);
      setFull(sight, sight._all.some(one => one._full));
    });
    done(!!own);
  }));
}
/** What was read out with `window.announce`, and while something was carried with keys. */
export const announcedBy = view => {
  using(view);
  return carrying._said.filter(([el]) => el === view._el).slice(-100).map(said => said[1]);
};
export const spokenBy = view => itemsIn(using(view)).map(i => [
  i._label,
  /^(text|image|group)$/.test(i._role) ? '' : i._role === 'heading' && i._level ? `heading level ${i._level}` : i._role.replace('_', ' '),
  i._value,
  { true: 'checked', false: 'not checked', mixed: 'partly checked' }[i._checked],
  i._selected && 'selected',
  { true: 'expanded', false: 'collapsed' }[i._expanded],
  i._disabled && 'disabled',
  i._hint,
].filter(part => part).join(', '));
export const matchesPicture = () => stop('program.unsupported', 'only `mosaic test` can compare pictures, and not the built program');
export const labelOf = el => describe(viewOf(el))._label;
export const valueOf = el => describe(viewOf(el))._value;
export const isChecked = el => describe(viewOf(el))._checked === 'true';
export const isSelected = el => describe(viewOf(el))._selected;
export const isOff = el => !!isDisabled(viewOf(el));
/** As the condition `focused`: it or something in it has the focus. */
export const isFocused = el => (viewOf(el), chain(document.activeElement).includes(el));
export const boundsOf = el => {
  if (!isShown(viewOf(el))) stop('test.gone', "this view isn't shown, so it has no bounds");
  return atRest(() => rectOf(el));
};
export const rectOf = el => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { $x: x, $y: y, $width: width, $height: height };
};
/** How a view is painted at the moment, also while it goes away. The opacity is that of all around it, up to its layer. */
export const shownOf = el => {
  const { transform, scale, rotate } = getComputedStyle(viewOf(el)), { a, b } = new DOMMatrix(transform);
  if (!el.checkVisibility({ visibilityProperty: true })) stop('test.gone', "this view isn't shown");
  let opacity = 1;
  for (let n = el; n; n = n._layer ? null : n.parentElement) opacity *= getComputedStyle(n).opacity;
  return {
    $box: rectOf(el),
    $opacity: opacity,
    $scale: Math.hypot(a, b) * (scale === 'none' ? 1 : parseFloat(scale)),
    $rotate: Math.atan2(b, a) * 180 / Math.PI + (parseFloat(rotate) || 0),
  };
};

// What a person does.

export const nameOf = el => {
  const { _role: role, _label: label } = describe(el);
  return `the ${role}${label && ' ' + JSON.stringify(label)}`;
};
export const unreachable = (el, why) => stop('test.gone', `${nameOf(el)} ${why}`);
/** Where a place in a view is, that counts from its start and its top. */
export const spotIn = (el, spot) => {
  const { left, right, top } = el.getBoundingClientRect();
  return [isMirrored(el) ? right - spot.$x : left + spot.$x, top + spot.$y];
};
/** Scrolls to a view, and gives the middle of what can be seen of it, or this place in it, with what is there. */
export const reach = (el, spot) => {
  if (!isShown(viewOf(el))) unreachable(el, "isn't shown");
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  rest();
  let { left, right, top, bottom } = el.getBoundingClientRect();
  if (!document.elementFromPoint) {
    // Places are not exact there, but what is behind a modal layer is reached nowhere.
    if (behind()(el)) unreachable(el, "is behind a modal layer, so it can't be reached");
    return [...spot ? spotIn(el, spot) : [(left + right) / 2, (top + bottom) / 2], el];
  }
  if (left >= right || top >= bottom) unreachable(el, 'has no size, so nothing of it can be reached');
  for (let n = el; n && n !== document.documentElement; n = n._layer ? null : n.parentElement) if (n !== el && getComputedStyle(n).overflow !== 'visible') {
    const r = n.getBoundingClientRect();
    left = Math.max(left, r.left), right = Math.min(right, r.right), top = Math.max(top, r.top), bottom = Math.min(bottom, r.bottom);
  }
  left = Math.max(left, 0), right = Math.min(right, innerWidth), top = Math.max(top, 0), bottom = Math.min(bottom, innerHeight);
  if (left >= right || top >= bottom) unreachable(el, 'is outside of what can be seen');
  const at = spot ? spotIn(el, spot) : [(left + right) / 2, (top + bottom) / 2], [x, y] = at, name = spot && `${spot.$x}px, ${spot.$y}px`;
  if (!(x >= left && x < right && y >= top && y < bottom)) unreachable(el, `can't be seen at ${name}`);
  const hit = document.elementFromPoint(x, y);
  if (isInside(hit, el)) return [x, y, hit];
  // On several lines, other parts of a text can be in the middle.
  if (!spot) for (const { x, y, width, height } of el.getClientRects()) if (document.elementFromPoint(x + width / 2, y + height / 2) === el) return [x + width / 2, y + height / 2, el];
  unreachable(el, `can't be reached: at ${name || 'its middle'} is ${hit && hit !== document.body ? nameOf(hit) : 'nothing'}`);
};
/** What is in a layer isn't in the view that the layer belongs to. */
export const isInside = (n, el) => {
  while (n && n !== el) n = n._layer ? null : n.parentElement;
  return !!n;
};
export const dispatch = (target, Kind, type, more) => {
  const e = new Kind(type, { bubbles: true, cancelable: true, composed: true, view: globalThis.window, ...more });
  // The speed of a pointer goes by the clock of the test.
  Object.defineProperty(e, 'timeStamp', { value: hands._time });
  if (document.elementFromPoint) {
    if (type === 'pointerover') markUnder('data-hover', target);
    if (type === 'pointerdown') markUnder('data-active', target);
    if (type === 'pointerup' || type === 'pointercancel') markUnder('data-active', null);
  }
  return target.dispatchEvent(e);
};
/** The mouse: `at` is `[x, y, element]`. */
export const mouse = (type, [x, y, target], more) => dispatch(target, globalThis.PointerEvent, type, {
  clientX: x, clientY: y, pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0, ...more,
});
export const goOnto = at => {
  const old = hands._over, target = at[2];
  hands._over = target, hands._at = at;
  if (old === target) return false;
  if (old?.isConnected) mouse('pointerout', [at[0], at[1], old], { relatedTarget: target });
  mouse('pointerover', at, { relatedTarget: old?.isConnected ? old : null });
  return true;
};
/**
 * After a frame: views may have moved under a mouse that stays where it is, for which `lookUnder` waits for a frame of the browser. While a press is claimed,
 * the mouse belongs to that view. True if it is on something else.
 */
export const lookUnderMouse = () => {
  if (!hands._at || press._of.get(1)?._owner) return false;
  const [x, y] = hands._at, el = document.elementFromPoint ? document.elementFromPoint(x, y) : document.elementNearPoint(x, y);
  return !!el && isNews(hands, el, hands._over) && goOnto([x, y, el]);
};
export const moveTo = (at, more) => {
  hands._looks = 0, hands._left = undefined;
  goOnto(at);
  mouse('pointermove', at, { button: -1, ...more });
  rest();
};
/** What is at a point after a press on `from`. A page in Node only knows boxes, so there it is that or the first around it with the point in its box. */
export const elementAt = (x, y, from) => (document.elementFromPoint ? document.elementFromPoint(x, y) : nearest(from, n => {
  const r = n.getBoundingClientRect?.();
  return r && x >= r.left && x < r.right && y >= r.top && y < r.bottom;
})) || document.documentElement;
/** Whether a view that is still shown, or this place in it, is somewhere else than at a point. */
export const hasMovedAway = (el, [x, y], spot) => {
  const { left, right, top, bottom } = el.getBoundingClientRect();
  if (!el.isConnected || left >= right || top >= bottom) return false;
  if (!spot) return !(x >= left && x < right && y >= top && y < bottom);
  const now = spotIn(el, spot);
  return now[0] !== x || now[1] !== y;
};
/** Something that the mouse was on before can be smaller without it, and then the view moves. The mouse goes after it, as that of a person does. */
export const hoverOver = (el, spot) => {
  let at = reach(el, spot);
  moveTo(at);
  for (let i = 0; i < 3 && hasMovedAway(el, at, spot); i++) moveTo(at = reach(el, spot));
  return at;
};
export const pressAt = (at, button = 0) => {
  const [x, y] = at, old = hands._view._press, isNext = old && old._button === button && hands._time - old._time <= 500 && Math.hypot(x - old._x, y - old._y) <= 10;
  // As a system counts: a press that is near the one before and follows it soon is the next one.
  const detail = isNext ? old._clicks + 1 : 1, buttons = button || 1;
  hands._view._press = { _x: x, _y: y, _button: button, _time: hands._time, _clicks: detail };
  mouse('pointerdown', at, { button, buttons, pressure: .5, detail });
  focusBy(at, { button, buttons, detail });
  rest();
};
/** `mousedown`. Not prevented, it gives the focus to what can have it. */
const focusBy = (at, more) => {
  if (!mouse('mousedown', at, more) || !at[2].isConnected) return;
  const el = nearest(at[2], n => n.matches && focusables([n])[0] === n);
  if (el) el.focus();
  else document.activeElement?.blur(), tabGoesOnAt(at[2]);
};
export const releaseAt = (at, from, button = 0) => {
  const before = nearest(at[2], n => n.contains(from)), detail = hands._view._press?._clicks || 1;
  mouse('pointerup', at, { button, detail });
  if (at[2].isConnected) mouse('mouseup', at, { button, detail });
  // As in a browser, there is no click where one of them is gone.
  const both = !button && from.isConnected && at[2].isConnected && before;
  if (both) {
    mouse('click', [at[0], at[1], both], { detail });
    if (detail % 2 === 0 && both.isConnected) mouse('dblclick', [at[0], at[1], both], { detail });
  }
  // What a press belonged to has kept it until now, wherever it went.
  if (at[2].isConnected) mouse('pointerover', at, { button: -1 });
  rest();
};
/** What is at the same point now, which can be something else after a press. */
export const nowAt = ([x, y, el]) => [x, y, document.elementFromPoint?.(x, y) || el];
export const clickTimes = (el, times, spot) => {
  let at = hoverOver(el, spot);
  for (let i = 1; i <= times; i++) {
    if (i > 1 || !at[2].isConnected) at = nowAt(at);
    pressAt(at);
    releaseAt(nowAt(at), at[2]);
  }
};
export const clickOn = (el, spot) => clickTimes(el, 1, spot);
/** The secondary button. Browsers ask for a menu when it goes down or when it goes up; here it is always the first. */
export const contextMenuOn = (el, spot) => {
  const at = hoverOver(el, spot);
  pressAt(at, 2);
  mouse('contextmenu', nowAt(at), { button: 2, buttons: 2 });
  rest();
  releaseAt(nowAt(at), at[2], 2);
};
export const doubleClickOn = el => clickTimes(el, 2);
/** With `ms`, this takes as long, with a step for each frame. With `to`, it goes to the middle of that, and then on by `by`. */
export const dragBy = (el, by, ms, to) => {
  const goal = to && reach(to), from = hoverOver(el), sign = isMirrored(el) ? -1 : 1, steps = ms > 0 ? Math.min(Math.ceil(ms / 16), 65535) : 10;
  const dx = by.$x * sign + (goal ? goal[0] - from[0] : 0), dy = by.$y + (goal ? goal[1] - from[1] : 0);
  let at = from;
  pressAt(from);
  for (let i = 1; i <= steps; i++) {
    if (ms > 0) passTime(ms / steps);
    const x = from[0] + dx * i / steps, y = from[1] + dy * i / steps;
    at = [x, y, elementAt(x, y, from[2])];
    moveTo(at, { buttons: 1 });
  }
  releaseAt(at, from[2]);
};
/** Files and text come from another program with the mouse, and are let go in the middle. */
export const dropOnto = (el, items) => {
  const target = hoverOver(el)[2];
  ['dragenter', 'dragover', 'drop'].forEach(type => {
    const e = new Event(type, { bubbles: true, cancelable: true, composed: true });
    e._items = items;
    target.dispatchEvent(e);
  });
  rest();
};
/** Turns the wheel, while these keys are held. */
export const scrollBy = (el, by, held = {}) => {
  const at = hoverOver(el), x = by.$x * (isMirrored(el) ? -1 : 1), y = by.$y;
  const keys = { shiftKey: !!held.$shift, ctrlKey: !!held.$control, altKey: !!held.$alt, metaKey: !!held.$meta };
  // With Control, a browser enlarges the page instead.
  if (dispatch(at[2], globalThis.WheelEvent, 'wheel', { clientX: at[0], clientY: at[1], deltaX: x, deltaY: y, deltaMode: 0, ...keys }) && !held.$control) {
    const scroll = nearest(at[2], n => n === document || canScroll(n, x, y));
    if (scroll && scroll !== document) {
      scroll.scrollBy({ left: x, top: y, behavior: 'instant' });
      scroll.dispatchEvent(new Event('scroll'));
    }
  }
  rest();
};
/**
 * Pulls with a finger. A browser says so with events of its own for pointers and for touches, and not every one has a `TouchEvent` to make. If nobody holds
 * the finger back and there is something to scroll, the browser scrolls, and from then on the pointer is gone.
 */
export const pullBy = (el, by) => {
  const [x, y, target] = reach(el), step = by / 10;
  const point = (type, y, more) => mouse(type, [x, y, target], { pointerId: 2, pointerType: 'touch', ...more });
  let scrolls, moved = 0;
  const touch = (type, ...at) => {
    const e = new Event(type, { bubbles: true, cancelable: !scrolls, composed: true });
    e.touches = at.map(y => ({ identifier: 0, target, clientX: x, clientY: y }));
    const isFree = target.dispatchEvent(e);
    rest();
    return isFree;
  };
  point('pointerdown', y, { buttons: 1, pressure: .5 }), touch('touchstart', y);
  for (let i = 1; i <= 10; i++) {
    const at = y + step * i;
    if (!scrolls) point('pointermove', at, { button: -1, buttons: 1 });
    if (!touch('touchmove', at)) continue;
    // A finger is never quite still, so the first 10 pixels move nothing.
    const now = Math.sign(by) * Math.max(Math.abs(step * i) - 10, 0);
    if (!now) continue;
    const scroll = scrolls || nearest(target, n => n === document || canScroll(n, 0, -step));
    if (!scroll || scroll === document) continue;
    if (!scrolls) scrolls = scroll, point('pointercancel', at);
    scroll.scrollBy({ left: 0, top: moved - now, behavior: 'instant' }), moved = now;
    scroll.dispatchEvent(new Event('scroll'));
    rest();
  }
  if (!scrolls) point('pointerup', y + by);
  // After a finger that has hardly moved, a browser does what a mouse would.
  if (touch('touchend') && !scrolls && Math.abs(by) <= 10 && target.isConnected) {
    const at = [x, y, target];
    focusBy(at, { button: 0, buttons: 1, detail: 1 }), mouse('mouseup', at, { detail: 1 }), mouse('click', at, { detail: 1, pointerType: 'touch' }), rest();
  }
};
/**
 * Moves two fingers beside each other until they are `times` as far apart. If nobody holds them when they first move, the browser enlarges the page, and from then on
 * both pointers are gone.
 */
export const pinchBy = (el, times) => {
  const [x, y, target] = reach(el), from = (el.getBoundingClientRect().width || 100) * (times < 1 ? .4 : .1);
  const both = (type, touches, far, more) => {
    const places = [x - far, x + far];
    places.forEach((x, i) => { mouse(type, [x, y, target], { pointerId: 3 + i, pointerType: 'touch', ...more }), rest() });
    const e = new Event(touches, { bubbles: true, cancelable: true, composed: true });
    e.touches = touches === 'touchend' ? [] : places.map((x, i) => ({ identifier: i, target, clientX: x, clientY: y }));
    const isFree = target.dispatchEvent(e);
    rest();
    return isFree;
  };
  const more = Math.max(times, .01) - 1;
  both('pointerdown', 'touchstart', from, { buttons: 1, pressure: .5 });
  for (let i = 1; i <= 10; i++) if (both('pointermove', 'touchmove', from * (1 + more * i / 10), { button: -1, buttons: 1 })) return void both('pointercancel', 'touchend', from);
  both('pointerup', 'touchend', from * (1 + more));
};
export const focusHere = el => {
  viewOf(el);
  if (focusables([el])[0] !== el || !isShown(el) || behind()(el)) unreachable(el, "can't have the focus");
  turn(giveFocus, el);
  rest();
};

export const KEYS = ['', 'Enter', 'Tab', ' ', 'Escape', 'Backspace', 'Delete', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown',
  'Insert', 'ContextMenu', 'F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9', 'F10', 'F11', 'F12', 'Unidentified'];
/** Presses a key, by the number of the std's `NamedKey`, or by what it types. */
export const strike = (named, text, held) => {
  keyDown(named, text, held);
  keyUp(named, text, held);                                       //?RELEASE
};
export const keyDown = (named, text, held = {}) => {
  const el = document.activeElement || document.body, command = held.$control || held.$meta;
  const goes = sendKey('keydown', named, text, held);
  // A handler for Tab may have closed what had the focus. The browser goes on from what has it now.
  if (goes && (named === 2 || el === (document.activeElement || document.body))) afterKey(el, named, text, held, command);
  rest();
};
export const keyUp = (named, text, held = {}) => {
  sendKey('keyup', named, text, held);
  rest();
};
export const sendKey = (type, named, text, held) => {
  const key = named && KEYS[named] || text;
  return dispatch(document.activeElement || document.body, globalThis.KeyboardEvent, type, {
    key, code: /^[a-z]$/i.test(key) ? 'Key' + key.toUpperCase() : /^\d$/.test(key) ? 'Digit' + key : '',
    shiftKey: !!held.$shift, ctrlKey: !!held.$control, altKey: !!held.$alt, metaKey: !!held.$meta,
  });
};
/** What a browser does with a key that nobody has used. */
export const afterKey = (el, named, text, { $shift: shift, $alt: alt }, command) => {
  if (named === 2) return tab(shift);
  // The key for menus, or Shift F10.
  if (named === 16 || named === 26 && shift) {
    const { x, y, width, height } = el.getBoundingClientRect();
    return dispatch(el, globalThis.MouseEvent, 'contextmenu', { clientX: x + width / 2, clientY: y + height / 2, detail: 0 });
  }
  const [scroll, step] = !command && !alt && scrollFor(KEYS[named], shift) || [];
  if (scroll) {
    scroll.scrollBy({ ...step, behavior: 'instant' });
    return scroll.dispatchEvent(new Event('scroll'));
  }
  if (!isField(el)) {
    if (!command && (named === 1 && /^(a|button)$/.test(el.localName) || named === 3 && el.localName === 'button')) el.click();
    return;
  }
  const { value } = el, from = el.selectionStart ?? value.length, to = el.selectionEnd ?? from, select = (a, b = a) => { if (el.selectionStart !== null) el.setSelectionRange(a, b) };
  if (command) {
    if (/^a$/i.test(text)) select(0, value.length), el._all = true;
    return;
  }
  const isAll = el._all && el.selectionStart === null;
  el._all = false;
  const change = (a, b, add) => {
    if (el.readOnly || el.disabled || a === b && !add) return;
    const end = value.slice(b);
    el.value = value.slice(0, a) + add + end;
    select(el.value.length - end.length);
    dispatch(el, globalThis.InputEvent, 'input', { inputType: add ? 'insertText' : 'deleteContentBackward', data: add || null });
  }, before = at => graphemes(value.slice(0, at)).at(-1)?.length || 0, behind = at => graphemes(value.slice(at))[0]?.length || 0;
  // With Shift, only the end with the caret moves.
  const [anchor, caret] = el.selectionDirection === 'backward' ? [to, from] : [from, to];
  const go = at => shift && el.selectionStart !== null ? el.setSelectionRange(Math.min(anchor, at), Math.max(anchor, at), at < anchor ? 'backward' : 'forward') : select(at);
  const [a, b] = isAll ? [0, value.length] : [from, to];
  if (named === 1) el.localName === 'textarea' && change(a, b, '\n');
  else if (text && !alt) change(a, b, text);
  else if (named === 5) change(a === b ? a - before(a) : a, b, '');
  else if (named === 6) change(a, a === b ? b + behind(b) : b, '');
  else if (named === 9) go(shift || a === b ? caret - before(caret) : a);
  else if (named === 10) go(shift || a === b ? caret + behind(caret) : b);
  else if (named === 7 || named === 11) go(0);
  else if (named === 8 || named === 12) go(value.length);
};
/** Goes to the next view that can have the focus, or with `back` to the one before. */
export const tab = back => {
  const front = frontLayers(), list = stopsIn(front[0] ? front : [hands._view._el]).filter(isShown), i = list.indexOf(document.activeElement);
  const next = i < 0 ? nextFromPlace(list) : i + 1;
  const el = list.at((next - (back ? i < 0 ? 1 : 2 : 0)) % list.length), places = [];
  for (let n = el; n; n = n.parentElement) places.push([n, n.scrollLeft, n.scrollTop]);
  el?.focus();
  // As browsers do with the text of a field, but not for a test.
  if (el && isField(el)) el.select();
  // The browser has scrolled to it, and tells that only with the next frame.
  places.forEach(([n, x, y]) => { if (n.scrollLeft !== x || n.scrollTop !== y) n.dispatchEvent(new Event('scroll')) });
};
/** Nothing has the focus, and Tab goes on from an element, or from where it was if it is gone by then. Browsers do this by themselves, but not for a test. */
export const tabGoesOnAt = el => {
  const place = hands._view._place = [];
  for (let up; (up = el?.parentNode) && el !== document.body; el = up) {
    const all = [...up.children], i = all.indexOf(el);
    place.push([el, i, all.slice(i + 1)]);
  }
};
/** Which of the stops is the next one from there. Those with a `tab_index` above 0 aren't in the order of the tree. */
export const nextFromPlace = list => {
  const place = hands._view._place || [], at = place.findIndex(([n]) => n.isConnected);
  if (at < 0) return 0;
  const [around] = place[at], first = list.filter(n => n.tabIndex > 0).length, isThere = n => n.parentNode === around;
  // What was behind something that is gone, or if nothing of that is there, what stands in its place now.
  const [, before, behind] = place[at - 1] || [], next = at ? behind.find(isThere) || around.children[before] : null;
  const isAfter = n => next ? n === next || isBefore(next, n) : isBefore(around, n) && !(at && around.contains(n));
  const found = list.slice(first).findIndex(isAfter);
  return found < 0 ? list.length : first + found;
};
/** `view.paste(items)`: Ctrl+V while they are on the clipboard. A text that no handler has used goes into the field that has the focus. */
export const pasteItems = (view, items) => {
  using(view);
  rest();
  const el = document.activeElement || document.body, e = new Event('paste', { bubbles: true, cancelable: true, composed: true });
  e._items = items;
  const text = items.some(item => item._tag === 1) ? '' : items.filter(item => !item._tag).map(item => item._0).join('');
  if (el.dispatchEvent(e) && text && isField(el)) afterKey(el, 0, text, {});
  rest();
};
/** `pad_port.type`, in the window that the test looks at. */
export function* testPadKey(key, repeated) {
  return yield wait(done => finish(() => {
    const front = frontLayers();
    done(pressForPad(key, repeated, front[0] ? front : [hands._view._el]));
  }));
}
export const pressKey = (view, key, held) => {
  using(view);
  strike(key, key === 3 ? ' ' : '', held);
};
/** Holds a key that doesn't repeat, until `releaseKey`. */
export const pressAndHold = (view, key, held) => {
  using(view);
  keyDown(key, key === 3 ? ' ' : '', held);
};
export const releaseKey = (view, key) => {
  using(view);
  keyUp(key, key === 3 ? ' ' : '');
};
/** Held for a shortcut, by the system of the browser. */
export const shortcutKey = () => isApple() ? { $meta: true } : { $control: true };
export const pressShortcut = (view, text, shift) => pressText(view, text, { ...shortcutKey(), $shift: shift });
/** The key for a text, and what it types by itself. */
export const keyFor = text => /^(\r\n?|\n)$/.test(text) ? [1, ''] : text === '\t' ? [2, ''] : [text === ' ' ? 3 : 0, text];
/** Presses the key that types a text. With Shift, a letter is a capital one. */
export const pressText = (view, text, held) => {
  using(view);
  strike(...keyFor(held.$shift ? text.toUpperCase() : text), held);
};
export const typeText = (view, text) => {
  using(view);
  for (const c of graphemes(text)) strike(...keyFor(c));
};
/** Selects in the field with the focus. The caret is at the second place. */
export const selectText = (view, start, end) => {
  using(view);
  const el = document.activeElement;
  if (isField(el)) selectIn(el, Math.min(start, end), Math.max(start, end), end < start);
  rest();
};
/** Shows a text in the field with the focus as an input method does, in place of what it composed before. `_word` is where that begins, its length and what it stands for. */
export const composeText = (view, text) => {
  if (!text) return finishText(view, text);
  using(view);
  composeIn(document.activeElement, text);
  rest();
};
/** What is composed becomes this. Without a text, what it stood for is there again. */
export const finishText = (view, text) => {
  using(view);
  const el = document.activeElement;
  if (!isField(el) || !text && !el._word) return;
  composeIn(el, text || el._word[2]);
  if (!text) el.setSelectionRange(el._word[0], el._word[0] + el._word[1]);
  el._word = undefined;
  dispatch(el, globalThis.CompositionEvent, 'compositionend', { data: text });
  rest();
};
const composeIn = (el, text) => {
  if (!isField(el) || el.readOnly || el.disabled) return;
  const { value, selectionStart: start, selectionEnd: end } = el, word = el._word ||= [start, end - start, value.slice(start, end)], [from, length] = word;
  el.value = value.slice(0, from) + text + value.slice(from + length);
  word[1] = text.length;
  el.setSelectionRange(from + text.length, from + text.length);
  dispatch(el, globalThis.InputEvent, 'input', { inputType: 'insertCompositionText', data: text, isComposing: true });
};
/** Replaces what is in the text field that a view is, or the only one in it. */
export const typeInto = (el, text) => {
  const fields = isField(viewOf(el)) ? [el] : [...el.querySelectorAll('input,textarea')];
  if (fields.length !== 1) stop('test.not_found', `this needs one text field, but ${nameOf(el)} has ${fields.length}`);
  focusHere(fields[0]);
  strike(0, 'a', shortcutKey());
  if (text) typeText(hands._view, text);
  else strike(5, '');
};
export const resizeTo = (view, width, height) => {
  using(view);
  setSize(...view._size = [width, height]);
  view._el.style.cssText = windowPlace(view);
  dispatchEvent(new Event('resize'));
  rest();
};
/** `view.close()`: whether nothing in it keeps the window open. What does so goes on. */
export const wantsToClose = view => {
  using(view);
  rest();
  const isIn = o => o && (o === view._up || isIn(o._up)), told = [...closing].filter(t => isIn(t._owner));
  told.forEach(t => closing.delete(t));
  told.forEach(t => wake(t));
  rest();
  return !told.length;
};
/** `view.open(address)`: the system opens an address of the program, which has these schemes, and `go` tells the program the place. Whether there is one. */
export const openAddress = (view, address, schemes, go) => {
  using(view);
  rest();
  const place = placeOfAddress(address, schemes);
  if (!go || !place) return false;
  turn(go, view._root, place);
  rest();
  return true;
};
/** `notifications.answer(.opened)`, for a message that leads to this place: the window that was opened last shows it. */
export const leadTo = (to, go) => {
  if (!hands._view || !go || to[0] !== '/' || !isInternal(to)) return;
  const view = [...document.body.children].findLast(el => el._shows)._shows, show = () => turn(go, view._root, to);
  if (now._busy) return show();
  using(view);
  rest();
  show();
  rest();
};
/** `view.open_files(paths)`: the system opens files with the program. */
export const openPaths = (view, paths, go) => {
  using(view);
  rest();
  if (go) turn(go, view._root, paths);
  rest();
};
export const hideWindow = view => {
  using(view);
  turn(seeWindow, view, false);
  // The keys that are held are let go.
  dispatchEvent(new Event('blur'));
  rest();
};
export const showWindow = view => {
  using(view);
  turn(seeWindow, view, true);
  rest();
};
export const seeWindow = ({ _sight: own }, isShown) => {
  setSight(own, isShown, isShown);
  lookOver();
};
