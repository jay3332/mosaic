// The keyboard: which view has it, and what keys do that no handler used.
import { now, top, turn } from './tree.js';
import { setContext } from './env.js';
import { chain, nearest, outOf, reached, tell, isHere, isLink, isApple, isDisabled, keyData, keyNumber, isMirrored, noteKey } from './event.js';
import { carryKey, pickByKey } from './carry.js';
import { droppedItems } from './files.js';
import { frontLayer, dismissTop, isBehind, layerOf, placing, tabAround } from './layer.js';

/**
 * `_nodes`: the element that has the focus and those around it. `_around`: those that were around one that has lost it because it went away. `_asked`: what the program gave the focus to since a pointer went down, or `null`
 * for nothing. `_past`: what had it lately, the last one at the end, and `null` where it was taken away, as by a press beside everything.
 * `_lost`: what can't have it at the moment, and has lost it in this turn.
 */
export const focusing = { _nodes: [], _around: [], _asked: undefined, _past: [] };
/** The cell of `focus.is_typing`. */
export const typingNow = { _v: false, _subs: undefined };
export const typingHere = () => typingNow;
/**
 * Sends `blur` to views that the focus has left, then `focus` to those that it has entered, from the inside out. If it `isGone` with its view, the place stays,
 * so what was around that hears nothing before the focus goes somewhere else.
 */
export const setFocused = (target, isGone) => {
  const { _nodes: was, _around: around } = focusing;
  if (!target && !was[0]) return;
  const old = was[0] ? was : around, nodes = focusing._nodes = chain(target);
  focusing._around = isGone ? was.slice(1) : [];
  if (!isGone) focusing._past = [...focusing._past.slice(-31), target || null];                                                //?BACK
  const types = !!target?.matches('input,textarea');                                                                  //?TYPING
  if (types !== typingNow._v) turn(() => setContext(typingNow, types));                                                       //?TYPING
  heldKeys._waits = true;                                                                                             //?RELEASE
  tell(old.filter(n => !nodes.includes(n) && !focusing._around.includes(n)), n => n._blur);
  tell(nodes.filter(n => !old.includes(n)), n => n._focus);
  heldKeys._waits = false, checkKeys();                                                                               //?RELEASE
};
/** Tab also goes to links in something that is disabled. */
export const onFocusIn = e => {
  if (placing._moves) return;                                                                                         //?STACK
  if (isBehind(e.target)) return;                                                                                     //?MODAL
  isDisabled(e.target) ? e.target.blur() : setFocused(e.target);
};
/** When the window loses the keyboard, the view keeps it. */
export const onFocusOut = e => {
  if (placing._moves) return;                                                                                       //?STACK
  // It is still there, but not `focusable` any more, and Chromium tells of that at once. The turn may give the focus to something in it, and then it hears nothing.
  if (now._busy && !e.relatedTarget && isHere(e.target) && !isDisabled(e.target)) return void (focusing._lost = e.target);   //?SOMETIMES
  // In a turn, it is because the view was removed.
  guests._goes = !!leavesTo(e);                                                                                     //?GUEST
  if (!e.relatedTarget && document.activeElement !== e.target) setFocused(undefined, now._busy);
  guests._goes = false;                                                                                             //?GUEST
};
/** At the end of a turn: a view that is gone or disabled has no focus, though not every browser tells. */
export const checkFocus = () => {
  const [el] = focusing._nodes;
  if (el && (!isHere(el) || isDisabled(el)
    || isBehind(el)                                                                                                 //?MODAL
    || focusing._lost === el && document.activeElement !== el                                                       //?SOMETIMES
  )) setFocused(undefined, true), el.blur();
  focusing._lost = undefined;                                                                                       //?SOMETIMES
};

export const FOCUSABLE = 'button,input,textarea,a[href],[tabindex]';
/** What can have the focus in some elements, in order, if it can be seen. */
export const focusables = list => list.flatMap(el => [...el.matches(FOCUSABLE) ? [el] : [], ...el.querySelectorAll(FOCUSABLE)]).filter(el => !el.closest(':disabled,[aria-disabled=true],[inert]')
  && !isBehind(el)                                                                                                  //?MODAL
);
/** Where Tab stops in some elements, which may be inside of each other: those with a `tab_index` above 0 come first. */
export const stopsIn = list => [...new Set(focusables(list))].filter(el => el.tabIndex >= 0 && el.checkVisibility({ visibilityProperty: true }))
  .sort((a, b) => (a.tabIndex || 1 / 0) - (b.tabIndex || 1 / 0) || 0);
/** Gives it the focus, and scrolls as little as needed to see it. By itself, Chromium puts what can't be seen in the middle. */
export const focusNear = (el, options) => {
  el.focus({ ...options, preventScroll: true });
  if (document.activeElement === el) el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
};
/**
 * To an element, or the first one in it that takes it: in a focus group in there, the one that Tab goes to. What a layer in it shows is in front of it, and not in it.
 * Asking whether one can be seen would lay out the page once more.
 */
export const giveFocus = el => {
  const list = focusables([el])
    .filter(n => layerOf(n) === layerOf(el))                                                                        //?LAYER
    .filter(n => !n._goesSideways && (n.tabIndex >= 0 || !n.matches('.Sx')))                                        //?SIDEWAYS
  ;
  const group = list[0] && groupOf(list[0]);                                                                        //?GROUP
  if (group && el.contains(group)) list.unshift(...stopOf(group));                                                  //?GROUP
  return list.some(el => {
    focusNear(el);
    return document.activeElement === el && (focusing._asked = el);
  });
};
/** The component `o` uses another one, which has `n` as its root. */
export const rootOf = (n, o) => { (n._of ||= []).push(o) };
/**
 * `focus.to(id)` in the component `o`, once the turn has updated the views. The nodes with an `id` that it makes have `o` as `_by`, and roots of components
 * that it uses have it in `_of`. If it has none, those around it are asked, one after the other: `_for` is the one that uses it.
 */
export const focusTo = (o, id) => {
  now._focus = () => {
    const all = Array.from(document.querySelectorAll('#' + CSS.escape(id))).filter(isHere);
    let el;
    for (; o && !el; o = o._for) el = all.find(el => el._by === o || el._of?.includes(o));
    if (el) giveFocus(el);
    if (!el) console.warn(`focus.no_view: \`focus.to("${id}")\` finds nothing: no view that this component or one around it writes has the \`id\``);   //?DEV
    return el;
  };
};
/** The same where the generator can see which node it is. */
export const focusOn = el => { now._focus = () => (giveFocus(el), true) };
/** `focus.back()` in the component `o`: to what had it last outside of its root, or to nothing if it was taken away before, if something in there has it, or nothing does. */
export const focusBack = o => {
  now._focus = () => {
    const isInside = el => {
      for (let n = o._n; n; n = n === o._e ? null : n.nextSibling) {
        if (n.contains(el)) return true;
        if (!o._e) break;
      }
    };
    if (focusing._nodes[0] && !isInside(focusing._nodes[0])) return true;
    const el = focusing._past.findLast(el => !el || isHere(el) && !isInside(el) && focusables([el])[0] === el);
    if (el === null) return loseFocus();
    if (el) focusNear(el), focusing._asked = el;
    return !!el;
  };
};
const loseFocus = () => {
  focusing._asked = null;
  setFocused();
  document.activeElement.blur();
  return true;
};
/** `focus.clear()` */
export const clearFocus = () => { now._focus = loseFocus };
/** For a new view with `autofocus`. The first one wins, and `focus.to` wins over it. */
export const autofocus = el => { now._auto ||= () => { if (el.isConnected) giveFocus(el) } };

/** Whether a key writes a text into an element. Option writes signs, and Alt writes nothing on other systems. */
export const isTyped = (e, el) => /^(input|textarea)$/.test(el.localName) && !el.readOnly && /^[03]$/.test(keyNumber(e.key))
  && (!e.ctrlKey && !e.metaKey && (!e.altKey || isApple()) || e.getModifierState('AltGraph'));
/**
 * `keydown`. Views get the key from the inside out until one uses it, then it does what it usually does. One that is typed only goes to the handlers on the field:
 * on the element itself, and on a component that it is the field of, whose element has `_types`.
 */
export const onKeyDown = e => {
  // An input method is still at work.
  if (e.isComposing || e.keyCode === 229) return;
  if (carryKey(e)) return;                                                                                          //?CARRY
  noteKey(e);                                                                                                       //?KIND
  let at = document.activeElement;
  if (!at || at === document.body) {
    // Without a focus it is for the layer in front, or the root of the program.
    at = top._root?._n;
    at = frontLayer() || at;                                                                                        //?DISMISS
    while (at && at.nodeType !== 1) at = at.nextSibling;
  }
  const nodes = reached(at)
    .filter(n => n === at || n._types || !isTyped(e, at))                                                             //?TYPED
  ;
  const cell = groupInCell(at, e);                                                                                    //?GROUP
  now._along = true;                                                                                                  //?ALONG
  if (nodes.some(n =>
    cell && !cell.contains(n) && moveInCell(cell, e) ||                                                               //?GROUP
    n._key && isHere(n) && turn(n._key, e, n) === true
    && holdKey(e, n)                                                                                                  //?RELEASE
  )
    | endAlong()                                                                                                      //?ALONG
    || defaultKey(e)) e.preventDefault();
};

/** All views have had the key. What follows from it comes now, such as `blur` and `key_up`. */
export const endAlong = () => {
  now._along = false;
  turn(() => {});
};
/** `_all`: the keys that are down and that views with `key_up` have used, `{ _n, _at, _k }`: the view, the place on the keyboard, and the `Key` for the handler. `_waits`: `blur` and `focus` come first. */
export const heldKeys = { _all: [], _waits: false };
/** Remembers a key for the view that has used it. One that repeats is there already. */
export const holdKey = (e, n) => {
  const at = e.code || e.key;
  if (n._release && !heldKeys._all.some(h => h._n === n && h._at === at)) heldKeys._all.push({ _n: n, _at: at, _k: { ...keyData(e), $repeated: false } });
  return true;
};
/** Tells the views of some of these keys that they are let go, except for a view that was removed. */
export const releaseKeys = isOver => {
  const over = heldKeys._all.filter(isOver);
  heldKeys._all = heldKeys._all.filter(h => !over.includes(h));
  over.forEach(({ _n: n, _k: k }) => turn(() => { if (n.isConnected && !n.closest('[inert]')?._leaves) n._release(k) }));
};
/** Where a key goes, as in `onKeyDown`, which does this itself so that it is no larger without `key_up`. */
export const keyPlace = () => {
  const el = document.activeElement;
  if (el && el !== document.body) return el;
  let at = top._root?._n;
  at = frontLayer() || at;                                                                                            //?DISMISS
  while (at && at.nodeType !== 1) at = at.nextSibling;
  return at;
};
/**
 * `paste`: files, or else a text, or else a picture, which browsers give as a file with this name. The cases of the std's `DropItem`: 0 text, 1 file, 2 picture.
 * A field takes a text itself, and the views around it don't hear of it.
 */
export const onPaste = e => {
  const at = keyPlace(), n = reached(at).find(n => n._paste && isHere(n)), data = e.clipboardData;
  if (!n) return;
  const files = [...data?.files || []], [file] = files, text = data?.getData('text/plain');
  let kind = files.length > 1 || file && (file.name !== 'image.png' || file.type !== 'image/png') ? 1 : text ? 0 : file && 2;
  if (e._items) kind = [1, 0, 2].find(kind => e._items.some(item => item._tag === kind));                             //?WINDOWS
  if (kind == null || !kind && at.matches('input,textarea')) return;
  e.preventDefault();
  const give = all => {
    const items = all.filter(item => item._tag === kind && item._0 !== '');
    if (items.length && isHere(n)) turn(n._paste, items);
  };
  if (e._items) return give(e._items);                                                                                //?WINDOWS
  if (!kind) return give([{ _tag: 0, _0: text }]);
  (kind === 1 ? droppedItems(data) : file.arrayBuffer().then(data => [{ _tag: 2, _0: new Uint8Array(data) }])).then(give, () => {});
};
/** At the end of a turn, and when the focus moves: a view that keys don't get to any longer lets go of those that it has used. */
export const checkKeys = () => {
  if (heldKeys._waits || !heldKeys._all.length) return;
  const nodes = reached(keyPlace());
  releaseKeys(h => !nodes.includes(h._n) || !isHere(h._n));
};
/** `keyup`. While Command is held, Macs don't tell of other keys that go up. */
export const onKeyUp = e => releaseKeys(h => h._at === (e.code || e.key) || e.key === 'Meta' && isApple());
/** `focusin` and `focusout`. On the way from one view to another, nothing has the focus for a moment. */
export const onKeysMoved = e => {
  if (placing._moves) return;                                                                                         //?STACK
  if (e.type === 'focusin' || !e.relatedTarget) checkKeys();
};
/** `blur` of the window: another one hears of what happens to the keys now. */
export const onWindowLeft = () => releaseKeys(() => true);

/** True when the key did something. It is for what has the focus now, which a handler may have moved. */
export const defaultKey = e => {
  const el = document.activeElement || document.body, key = keyNumber(e.key), plain = !e.ctrlKey && !e.metaKey && !e.altKey;
  // In a field with several lines, Enter alone begins a new one, unless it has `enter_submits`.
  if (key === 1 && el._submit && (el.localName === 'input' ? plain : e.metaKey || e.ctrlKey)) return turn(el._submit, e, el), true;   //?FIELD
  // Phones write the same on the key.
  if (key === 1 && el._submit && el.enterKeyHint === 'send' && plain && !e.shiftKey) return turn(el._submit, e, el), true;   //?SENDS
  if (pickByKey(e, el, key)) return true;                                                                           //?CARRY
  if (!plain) return false;
  if (key === 1 || key === 3) {
    let itself = el.localName === 'button', clicks = el._click && !/^(input|textarea)$/.test(el.localName);
    // Enter follows a link. Space doesn't, it scrolls.
    if (isLink(el)) clicks = key === 1, itself = clicks && el.localName === 'a';         //?LINK
    // The browser clicks these itself if the key went down there, and goes on while it is held.
    if (el === e.target && itself) return e.repeat;
    if (clicks) return e.repeat || el.click(), true;
  }
  if (key === 4 && goOut(el)) return true;                                                                            //?GROUP
  if (key === 4) return dismissTop();                                                                               //?DISMISS
  if (key === 2) prepareTab();                                                                                      //?GROUP
  if (key === 2 && tabAround(e.shiftKey)) return true;                                                              //?MODAL
  if (moveInGroup(el, key)) return true;                                                                            //?GROUP
  // More is up, and where the line goes on.
  if ((el._more || el._less) && key > 6 && key < 11) return turn(key === 7 || key === 10 - isMirrored(el) ? el._more : el._less), true;   //?STEPS
  return false;
};

// Focus groups: `_group` is 0 for up and down, 1 for left and right, 2 for all four.
export const groupOf = el => nearest(outOf(el), n => n._group !== undefined);
const isItem = el => el.matches(FOCUSABLE) && (el._tab ??= el.tabIndex) >= 0;
/** The group that another one belongs to, because it is in a cell of that. */
const aroundCell = group => {
  const outer = groupOf(group), cell = group.closest('[role$=cell]');
  return cell && outer && outer !== cell && outer.contains(cell) && !isItem(group) ? outer : undefined;
};
/** What the arrow keys go through: the items of a group, and of each group in one of its cells the one that Tab would go to. */
export const itemsOf = group => {
  const stops = new Map();
  return focusables([...group.children]).filter(el => {
    if (!isItem(el) || !el.checkVisibility({ visibilityProperty: true })) return false;
    let own = groupOf(el), inner;
    while (own && own !== group) own = aroundCell(inner = own);
    if (own && inner && !stops.has(inner)) stops.set(inner, stopOf(inner)[0]);
    return own && (!inner || stops.get(inner) === el);
  });
};
const overlap = (a, b, c, d) => (Math.min(b, d) - Math.max(a, c)) * 2 >= Math.min(b - a, d - c);
const sameLine = (a, b) => overlap(a.top, a.bottom, b.top, b.bottom);
/** What an arrow leads to in a group for all four, by where the items are: `next_by_place` in the scene. */
const nextByPlace = (items, el, key) => {
  const placeOf = el => el.getBoundingClientRect(), from = placeOf(el), sign = key % 2 ? -1 : 1, places = new Map(items.map(el => [el, placeOf(el)]));
  const beside = r => (r.left + r.right - from.left - from.right) * sign, aside = r => Math.round(Math.abs(beside(r)) / 2);
  const far = r => Math.round(sign < 0 ? -r.bottom : r.top), where = (list, test) => list.filter(el => test(places.get(el)));
  const first = (list, a, b = a) => [...list].sort((x, y) => a(places.get(x)) - a(places.get(y)) || b(places.get(x)) - b(places.get(y)))[0];
  if (key > 8) return first(where(items, r => sameLine(r, from) && beside(r) > 0), aside);
  const others = where(items, r => !sameLine(r, from)), ahead = where(others, r => (r.top + r.bottom - from.top - from.bottom) * sign > 0);
  const list = ahead.length ? ahead : others, near = first(list, far, aside);
  return first(where(list, r => overlap(r.left, r.right, from.left, from.right)), far, aside)
    ?? first(where(list, r => sameLine(r, places.get(near))), aside);
};
/** At the end of a group in a cell, or if that one doesn't use the key, it goes on in the group around the cell. */
export const moveInGroup = (el, key) => {
  for (let group = groupOf(el); group; group = aroundCell(group)) if (moveIn(group, el, key)) return true;
  return false;
};
const moveIn = (group, el, key) => {
  const axis = group._group;
  // 7 and 8 are up and down, 9 and 10 left and right, 11 and 12 the first and the last. In a field the last four move the caret.
  if (key < 7 || key > 12 || el.localName === 'textarea'
    || (key < 9 ? axis === 1 : key < 11 && !axis || el.localName === 'input' && el.type !== 'checkbox' && el.type !== 'radio')) return false;
  const items = itemsOf(group), at = items.indexOf(el);
  // One that isn't an item, such as with `tab_index: -1`, is before the first and after the last.
  const to = key > 10 ? 11 - key : key % 2 ^ (key > 8 && isMirrored(group)) ? Math.max(at, 0) - 1 : at + 1;
  if (!items.length || (to < 0 || to === items.length) && key < 11 && aroundCell(group)) return false;
  giveFocus(axis === 2 && key < 11 && nextByPlace(items, el, key) || items.at(to % items.length));
  return true;
};
/** A group in a cell around an element: it gets this key before handlers around it do. */
const groupInCell = (el, e) => {
  const group = el && !e.ctrlKey && !e.metaKey && !e.altKey && groupOf(el);
  return group && aroundCell(group) && group;
};
const moveInCell = (group, e) => {
  const el = document.activeElement;
  return !!el && groupOf(el) === group && moveIn(group, el, keyNumber(e.key));
};
/** Whether an element in a group is a cell, or a row that has the focus itself. */
const isCellOrRow = el => !!groupOf(el) && (el.matches('[role$=cell]') || el._group !== undefined && isItem(el));
/** `keydown`, after commands. F2, and Enter where that presses nothing: from a cell or a row to the first thing in it, and with F2 on to the next one from there. */
export const onGroupKey = e => {
  const el = document.activeElement, key = keyNumber(e.key);
  if (!el || e.defaultPrevented || e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
  if (key !== 18 && (key !== 1 || el._click || isLink(el) || !isCellOrRow(el))) return;
  const around = nearest(el, isCellOrRow), group = around && (around._group === undefined ? groupOf(around) : around);
  const items = group ? itemsOf(group).filter(n => n !== around && around.contains(n)) : [], to = items[(items.indexOf(el) + 1) % items.length];
  if (!to || to === el) return;
  e.preventDefault();
  giveFocus(to);
};
/** Escape inside of a cell or a row that can have the focus itself: back to that. */
const goOut = el => {
  const around = nearest(outOf(el), n => isCellOrRow(n) && isItem(n));
  return !!around && giveFocus(around);
};
/** The one that Tab goes to, in a list, and then all of the group: the one that has the focus or is around it, is chosen, had it, or is the first. */
export const stopOf = group => {
  const items = itemsOf(group), chosen = items.find(el => groupOf(el) === group && el.matches(CHOSEN));
  return [items.findLast(el => el.contains(document.activeElement)), chosen, ...[group._stop].filter(el => items.includes(el)), ...items].filter(el => el);
};
/** Of what is `checked`, a switch, a box or a button only says that it is on. */
const CHOSEN = '[aria-selected=true],[aria-current=page],[aria-current=true],[aria-checked=true]:not([role=switch],[role=checkbox],[role=button])';
/** `focusin`: Tab comes back to the item of a group that had the focus last, however it left. For the group around a row or a cell, that is the row, or what is in the cell. */
export const onGroupFocus = e => {
  let el = e.target, group = groupOf(el);
  if (!isItem(el)) return;
  while (group) {
    group._stop = el;
    group = isItem(group) ? groupOf(el = group) : aroundCell(group);
  }
};
/** Before Tab moves the focus: only one view of each group can get it, and what is in an item of a group only if Tab goes to that item. */
export const prepareTab = () => {
  const found = new Map();
  const homeOf = group => {
    for (let outer; outer = aroundCell(group);) group = outer;
    return group;
  };
  // Nothing for a group that Tab doesn't get into.
  const entryOf = group => {
    if (!found.has(group)) {
      const outer = groupOf(group), around = outer && entryOf(homeOf(outer));
      found.set(group, outer && (!around || isItem(group) && around[0] !== group) ? undefined : [stopOf(group)[0]]);
    }
    return found.get(group);
  };
  for (const el of document.querySelectorAll(FOCUSABLE)) {
    const group = groupOf(el);
    if (group && isItem(el)) el.tabIndex = entryOf(homeOf(group))?.[0] === el ? el._tab : -1;
  }
};
