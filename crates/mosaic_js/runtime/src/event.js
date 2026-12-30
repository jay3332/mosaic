// Events. Handlers are properties of elements: `el._click = (event, el) => …`. A listener on the document, one per kind that the program uses, finds them.
// Generated code adds those at the start: `on('click', onClick)`.
import { turn } from './tree.js';
import { waits } from './task.js';
import { clickCarried, endCarryPress, holdCarry, moveCarry, pickByClick, pickedBy, pickedByClick, pressCarried } from './carry.js';
import { FOCUSABLE, focusing } from './focus.js';
import { isBehind } from './layer.js';
import { insideOf } from './router.js';
import { thingUnder } from './scene.js';
import { sizeOf } from './scroll.js';
import { droppedItems } from './files.js';
import { asking, lookForStates } from './state.js';
import { isOutside } from './part.js';

export const on = (type, f) => document.addEventListener(type, f);
/** Whether what is in an element goes from right to left: on such a page, or in a view with that `direction`. */
export const isMirrored = el => el.closest('[dir]')?.dir === 'rtl';
/** The nodes that an event is for, from the inside out. A layer is the end: what happens inside doesn't reach what it is attached to. */
export const chain = node => {
  const list = [];
  for (; node?.nodeType === 1; node = outOf(node)) list.push(node);
  return list;
};
export const outOf = node => {
  if (node._layer) return null;                                 //?LAYER
  return node.parentNode;
};
/** The first of these that `is` fits, or null. */
export const nearest = (node, is) => {
  while (node && !is(node)) node = outOf(node);
  return node;
};
export const isDisabled = node => node?.closest?.(':disabled,[aria-disabled=true]');
/** The nodes that get an event of the user. */
export const reached = node => isDisabled(node) ? [] : chain(node);
/** Gives an event to each of some nodes, each time as a turn. One that a turn before has removed doesn't get it. */
export const tell = (nodes, handler, e) => nodes.forEach(n => { if (handler(n)) turn(() => isHere(n) && handler(n)?.(e, n)) });
export const isHere = n => n.isConnected && !n.closest('[inert]');

/** The presses going on, by pointer: see `onPointerDown`. `_over`: the last one was claimed, or was a long one, so the click after it doesn't count. `_key`: where Enter or Space went. */
export const press = { _over: false, _of: new Map, _last: undefined, _key: undefined };
/** These two click what has the focus, and that is how `onClick` knows them from assistive technology. */
export const noteKey = e => { press._key = e.key === 'Enter' || e.key === ' ' ? e.target : undefined };

/** Whether an element is a link. One with controls in it can't be an `<a>`, and an `<a>` without an address is none. */
export const isLink = el => (el.localName === 'a' || el.role === 'link') && el.hasAttribute('href');
/** Does for a link that isn't an `<a>` what the browser does for one. */
export const followLink = (link, isElsewhere) => {
  const href = link.getAttribute('href');
  if (link.localName !== 'a' && href) open(href, isElsewhere ? '_blank' : '_self', isElsewhere ? 'noopener' : '');
};
export const onClick = e => {
  // A pointer doesn't reach it, but assistive technology may.
  if (isBehind(e.target)) return e.preventDefault();            //?MODAL
  if (clickCarried(e)) return;                                  //?CARRY
  const n = nearest(isDisabled(e.target) ? null : e.target, n => n._click
    || isLink(n)                                                //?LINK
  );
  // A click by a key or by assistive technology has no `detail`. Here is what `pointer` says of it.
  if (!e.detail) e._kind = press._key === e.target ? 3 : 4, press._key = undefined;   //?KIND
  if (press._over && e.detail) return e.preventDefault();       //?PRESS
  const picked = pickedByClick(e);                              //?CARRY
  const link = e.target.closest?.('a[href],[role=link][href]');       //?LINK
  // With a modifier the browser opens a link in another tab or window.
  if (n && link === n && (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey)) {   //?LINK
    followLink(link, true);                                     //?OPENS
    return;                                                     //?LINK
  }                                                             //?LINK
  if (n?._click) turn(n._click, e, n);
  if (picked) pickByClick(picked, e);                           //?CARRY
  // The link around something that was clicked, or that is disabled, isn't followed.
  if (link && link !== n) e.preventDefault();                   //?LINK
  else if (link?._go && insideOf(link)) {                       //?ROUTER
    e.preventDefault();                                         //?ROUTER
    turn(link._go, insideOf(link));                             //?ROUTER
  }                                                             //?ROUTER
  else if (link) followLink(link);                              //?OPENS
};
export const onDoubleClick = e => {
  if (press._over) return;                                      //?PRESS
  tell(first(reached(e.target), n => n._double), n => n._double, e);
};
export const onContextMenu = e => {
  const nodes = reached(e.target);
  if (e.pointerType === 'touch') {
    // `startHold` has told the program, or will.
    if (nodes.some(n => n._menu || n._hold)) e.preventDefault();
    if (nodes.some(n => pickedBy(n))) e.preventDefault();       //?CARRY
    return;
  }
  const [n] = first(nodes, n => n._menu);
  if (!n) return;
  e.preventDefault();
  if (e.button && press._over) return;                          //?PRESS
  turn(n._menu, e, n);
};
export const first = (nodes, listens) => nodes.filter(listens).slice(0, 1);
/** For `keydown` in programs without `onKeyDown`: a key that is held clicks a button once. */
export const onRepeat = e => {
  noteKey(e);                                                  //?KIND
  if (e.repeat && e.key === 'Enter' && e.target.localName !== 'textarea') e.preventDefault();
};

/** What gets the events of a node: its gestures, `{ _el, _down, _move, _up, _cancel }` in `_gestures`, and then the node. */
export const receivers = n => [
  ...n._gestures || [],                                         //?CLAIM
  n,
];
/** Offers an event of a press to all of its nodes, or only to whoever has claimed it. Each node is a turn. */
export const offer = (p, handler, e, may) => {
  return offerTo(p, handler, e, may);                           //?PRESS
  tell(p._nodes, handler, e);
};
export const offerTo = (p, handler, e, may = r => !p._owner || p._owner === r) => p._nodes.forEach((n, i) => {
  if (p._lost) return;                                          //?LOST
  if (p._heard <= i) p._heard = i + 1;                          //?LOST
  const list = receivers(n).filter(r => handler(r) && may(r));
  if (list.length) turn(() => { if (isHere(n)) list.forEach(r => { if (may(r)) handler(r)(e, n) }) });
});
/** While it is pressed, a pointer belongs to the nodes that it was pressed on. */
export const onPointerDown = e => {
  if (e.button > 2) return;
  if (pressCarried(e)) return;                                  //?CARRY
  const p = {
    // `_from`: how it began.
    _nodes: reached(e.target), _from: e,
    // When an event is over, its target is the element that the root belongs to.
    _target: e.target,                                          //?GUEST
    // The node or gesture that has claimed it, and the last event.
    _owner: undefined, _event: e,                               //?PRESS
    // `pointer_down` hasn't reached all yet.
    _new: true,                                                 //?CLAIM
    _drag: undefined,                                           //?DRAG
    // How many of the nodes have been told that it began, and whether it ended because of `checkPresses`.
    _heard: 0, _lost: false,                                    //?LOST
    // Stops the timer for a long press.
    _hold: undefined,                                           //?HOLD
  };
  press._over = false;                                          //?PRESS
  press._of.set(e.pointerId, p);
  focusing._asked = undefined;                                  //?FOCUS
  offer(p, r => r._down, e);
  p._new = false;                                               //?CLAIM
  startDrag(p, e);                                              //?DRAG
  startHold(p, e);                                              //?HOLD
  holdCarry(p, e);                                              //?CARRY
};
export const onPointerMove = e => {
  const p = press._of.get(e.pointerId) || { _nodes: reached(e.target) };
  p._event = e;                                                 //?PRESS
  offer(p, r => r._move, e);
  moveCarry(p, e);                                              //?CARRY
  moveDrag(p, e, 1);                                            //?DRAG
  if (p._hold && isFar(p, e, 10)) p._hold();                    //?HOLD
};
export const onPointerUp = e => {
  const p = press._of.get(e.pointerId), both = p && e.pointerType === 'mouse' && !e.button && p._nodes.filter(n => n.contains(e.target));
  endPress(e, r => r._up, 2);
  // With a mouse, browsers don't click where something that was under it has been replaced meanwhile, such as an icon that looks different while it is pressed.
  if (both && !(p._from.target.isConnected && e.target.isConnected)
    && !press._over                                             //?PRESS
  ) both.find(n => n.isConnected)?.click?.();
};
export const onPointerCancel = e => endPress(e, r => r._cancel, 3);
export const endPress = (e, handler, phase) => {
  const p = press._of.get(e.pointerId), over = () => press._of.delete(e.pointerId);
  if (!p) return;
  // It can still be claimed when it ends, but not when it was taken away.
  if (phase === 3) over();                                      //?CLAIM
  offer(p, handler, e);
  if (p._lost) return;                                          //?LOST
  over();
  if (p._owner && !holding(p._owner)) elementOf(p._owner).removeAttribute('data-held');   //?PRESS
  moveDrag(p, e, phase);                                        //?DRAG
  p._hold?.();                                                  //?HOLD
  endCarryPress(p, phase);                                      //?CARRY
};
/**
 * At the end of a turn: a press in which something is disabled or `inert` by now is over. Who has heard of its beginning is told. What goes away is `inert` too, but
 * for the nodes around it the press goes on.
 */
export const checkPresses = () => press._of.forEach((p, id) => {
  const n = p._nodes.find(n => n.isConnected && !n.closest('[inert]')?._leaves);
  if (!n || !isDisabled(n) && !n.closest('[inert]')) return;
  p._lost = true;
  press._of.delete(id);
  p._nodes.slice(0, p._heard).forEach(n => receivers(n).forEach(r => {
    if (r._cancel && (!p._owner || p._owner === r)) turn(() => { if (n.isConnected) r._cancel?.(p._event, n) });
  }));
  if (p._owner && !holding(p._owner)) elementOf(p._owner).removeAttribute('data-held');
  moveDrag(p, p._event, 3);                                     //?DRAG
  p._hold?.();                                                  //?HOLD
  endCarryPress(p, 3);                                          //?CARRY
  asking._down.delete(id);                                      //?STATE
  lookForStates();                                              //?STATE
});
export const isFar = (p, e, far) => Math.hypot(e.clientX - p._from.clientX, e.clientY - p._from.clientY) > far;
export const elementOf = r => r._el || r;
/** Whether a node or gesture has claimed a press that isn't over. If not, a gesture is in its first phase again after `pointer_cancel`. */
export const holding = r => [...press._of.values()].some(p => p._owner === r);
/** A node or a gesture takes a press for itself, if nobody has yet. For all others that know about it, it is over. */
export const claimPress = (p, r) => {
  if (p._owner) return;
  const el = elementOf(r), all = p._nodes.flatMap(receivers), others = p._new ? all.slice(0, all.indexOf(r)) : all;
  p._owner = r;
  press._over = true;
  // The browser may have ended it already.
  try { el.setPointerCapture(p._event.pointerId) } catch {}
  // `pressed` ends for what is inside of it and around it.
  el.setAttribute('data-held', '');
  lookForStates();                                              //?STATE
  p._hold?.();                                                  //?HOLD
  offer(p, r => r._cancel, p._event, other => other !== r && others.includes(other));
  if (p._drag && p._drag._el !== r) moveDrag(p, p._event, 3);   //?DRAG
};
/** `claim()` in a gesture: takes all presses that began in its view. */
export const claim = r => press._of.forEach(p => { if (p._nodes.includes(elementOf(r))) claimPress(p, r) });
/** For a node with a gesture that claims: once it has, a finger scrolls nothing. */
export const mayClaim = el => el.addEventListener('touchmove', e => { if (e.cancelable && el.hasAttribute('data-held')) e.preventDefault() }, { passive: false });
/** After `pointerdown`, the browser would give the focus to what was pressed, even if a handler has just given it to something else. */
export const onMouseDown = e => {
  if (focusing._asked !== undefined && focusing._asked !== e.target.closest(FOCUSABLE)) e.preventDefault();
  focusing._asked = undefined;
};

// Drag: starts with the press, on the innermost node that listens.
export const startDrag = (p, e) => {
  const el = p._nodes.find(n => n._drag);
  if (!el || e.button || p._owner || [...press._of.values()].some(p => p._drag?._el === el)) return;
  p._drag = { _el: el, _start: placeOf(e, el), _last: [e.clientX, e.clientY], _track: [] };
  moveDrag(p, e, 0);
};
/** The std's `Drag`, by phase: 0 `.started`, 1 `.moved`, 2 `.ended`, 3 `.cancelled` */
export const moveDrag = (p, e, phase) => {
  const d = p._drag, mirror = d && isMirrored(d._el) ? -1 : 1;
  if (!d) return;
  const { _el: el, _last: last, _track: track } = d;
  // Browsers send no useful position when a press is taken away.
  let [x, y] = last, speed = [0, 0];
  if (phase < 3) {
    x = e.clientX, y = e.clientY;
    track.push([x, y, e.timeStamp]);
    while (e.timeStamp - track[0][2] > 100) track.shift();
    const [x0, y0, t0] = track[0], time = (e.timeStamp - t0) / 1000;
    if (time) speed = [(x - x0) / time * mirror, (y - y0) / time];
  }
  if (phase === 1 && isFar(p, e, e.pointerType === 'mouse' ? 3 : 10)) claimPress(p, el);
  if (phase > 1) p._drag = undefined;
  d._last = [x, y];
  const [width, height] = sizeOf(el);
  const drag = {
    $phase: phase,
    $start: d._start,
    $position: placeOf({ clientX: x, clientY: y }, el),
    $offset: { $x: (x - p._from.clientX) * mirror, $y: y - p._from.clientY },
    $delta: { $x: (x - last[0]) * mirror, $y: y - last[1] },
    $velocity: { $x: speed[0], $y: speed[1] },
    $size: { $width: width, $height: height },
    $claimed: p._owner === el,
  };
  // An `inert` node hears nothing else.
  if (p._lost) return turn(() => { if (el.isConnected) el._drag?.(drag, el) });   //?LOST
  tell([el], n => n._drag, drag);
};

// Long press: half a second without moving. With a finger it is `context_menu` if nobody listens for it.
export const startHold = (p, e) => {
  let nodes = first(p._nodes, n => n._hold);
  if (!nodes.length && e.pointerType === 'touch') nodes = first(p._nodes, n => n._menu);
  if (nodes.length && !e.button && !p._owner) p._hold = waits._after(500, () => {
    // Another view may still claim the press, but there is no click.
    press._over = true;
    tell(nodes, n => n._hold || n._menu, e);
  });
};

// Hover: the nodes that the pointer is in now.
export const hovering = { _nodes: [] };
export const setHovered = nodes => {
  const old = hovering._nodes;
  hovering._nodes = nodes = nodes.filter(n => n._hover);
  tell(old.filter(n => !nodes.includes(n)), n => n._hover, false);
  tell(nodes.filter(n => !old.includes(n)).reverse(), n => n._hover, true);
};
export const onPointerOver = e => {
  noteMouse(e);
  if (press._of.get(e.pointerId)?._owner) return;               //?PRESS
  if (e.pointerType !== 'touch') setHovered(chain(e.target));
};
export const onPointerOut = e => { e.relatedTarget || setHovered([]) };

// Browsers say what a mouse is on when it moves or something scrolls. When views move under one that stays, Chrome says nothing until it moves again. So after a
// frame in which something may have moved, this looks, and sends the events that a browser would. `_looks`: how many frames one after the other found something else.
export const mouseNow = { _on: false, _last: undefined, _el: undefined, _asked: false, _looks: 0, _left: undefined };
/** Whether what is under the mouse now is worth telling. A view that moves away when it is hovered would come and go forever, so after three times it is left as it is. */
export const isNews = (now, el, old) => {
  if (el === old) now._looks = 0;
  else if (el !== now._left) now._left = now._looks === 3 ? el : undefined, now._looks = now._left ? 0 : now._looks + 1;
  return el !== old && el !== now._left;
};
/** For each `pointerover`. The first one of a mouse begins it. The events that tests make up don't, because `lookUnderMouse` looks for them. */
export const noteMouse = e => {
  if (e.pointerType === 'touch' || !e.isTrusted) return;
  mouseNow._last = e, mouseNow._el = e.target;
  if (mouseNow._on) return;
  mouseNow._on = true;
  document.addEventListener('pointermove', e => {
    if (!e.isTrusted || mouseNow._last?.pointerId !== e.pointerId) return;
    mouseNow._last = e, mouseNow._looks = 0, mouseNow._left = undefined;
    // The browser doesn't know what it was told here, so it is silent about a mouse that comes back to where the browser saw it last.
    changeTo(e.target);
  }, true);
  document.addEventListener('pointerout', e => { if (e.isTrusted && !e.relatedTarget && e.pointerType !== 'touch') mouseNow._last = mouseNow._el = undefined }, true);
  new MutationObserver(askMouse).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  ['transitionend', 'animationend', 'load'].forEach(type => document.addEventListener(type, askMouse, true));
  addEventListener('resize', askMouse);
  // The browser doesn't say that the mouse leaves what only `lookUnder` has found, and the page out there isn't heard.     //?GUEST
  addEventListener('pointermove', e => {                                                                                    //?GUEST
    const { _last: last, _el: el } = mouseNow;                                                                              //?GUEST
    if (!last || !isOutside(e)) return;                                                                                     //?GUEST
    mouseNow._last = mouseNow._el = undefined;                                                                              //?GUEST
    el.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, pointerId: e.pointerId, pointerType: e.pointerType }));//?GUEST
  }, true);                                                                                                                 //?GUEST
};
export const askMouse = () => {
  if (mouseNow._last && !mouseNow._asked) mouseNow._asked = true, requestAnimationFrame(lookUnder);
};
export const lookUnder = () => {
  mouseNow._asked = false;
  const { _last: last, _el: old } = mouseNow;
  // A claimed press keeps what is hovered.
  if (!last || press._of.get(last.pointerId)?._owner) return;
  let el = document.elementFromPoint(last.clientX, last.clientY);
  el = thingUnder(el, last.clientX, last.clientY)?._el || el;   //?HITS
  if (el && isNews(mouseNow, el, old)) changeTo(el);
};
/** Says that the mouse is on something else now, if it is. */
export const changeTo = el => {
  const { _last: { clientX, clientY, pointerId, pointerType, isPrimary }, _el: old } = mouseNow;
  if (el === old || press._of.get(pointerId)?._owner) return;
  mouseNow._el = el;
  const send = (to, type, relatedTarget) => to.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, clientX, clientY, pointerId, pointerType, isPrimary, relatedTarget }));
  if (old.isConnected) send(old, 'pointerout', el);
  send(el, 'pointerover', old.isConnected ? old : null);
};

/** Where the pointer is in a view, from its top start corner, as if nothing were turned or scaled. */
export const placeOf = (e, el) => {
  const r = el.getBoundingClientRect(), [width, height] = sizeOf(el);
  let x = e.clientX - r.x - r.width / 2, y = e.clientY - r.y - r.height / 2;
  // The middle stays the middle.
  if (el.isConnected) ({ x, y } = turned(el).inverse().transformPoint({ x, y }));   //?TURNED
  return { $x: width / 2 + (isMirrored(el) ? -x : x), $y: height / 2 + y };
};
/** How a view is turned and scaled, with everything around it. */
export const turned = el => {
  const { rotate, scale, transform } = getComputedStyle(el), own = new DOMMatrix(`${rotate === 'none' ? '' : `rotate(${rotate})`}${scale === 'none' ? '' : `scale(${scale.replace(' ', ',')})`}${transform === 'none' ? '' : transform}`);
  own.e = own.f = 0;
  // A layer isn't moved with what is around it.
  return el._layer || !el.parentElement ? own : turned(el.parentElement).multiply(own);
};
export const modifiers = e => ({ $shift: e.shiftKey, $control: e.ctrlKey, $alt: e.altKey, $meta: e.metaKey });
/** Where an event is: itself, or the middle of the view for a click by a key or assistive technology. */
export const spotOf = (e, el) => {
  if (e.pointerType !== '' && (e.type !== 'click' || e.detail)) return e;
  const r = el.getBoundingClientRect();
  return { clientX: r.x + r.width / 2, clientY: r.y + r.height / 2 };
};
export const inWindow = e => ({ $x: e.clientX, $y: e.clientY });
export const viewSizeOf = el => {
  const [width, height] = sizeOf(el);
  return { $width: width, $height: height };
};
/** The std's `Pointer`. */
export const pointer = (e, el) => {
  return {
    $position: placeOf(spotOf(e, el), el),                        //?$position
    $window_position: inWindow(spotOf(e, el)),                    //?$window_position
    $view_size: viewSizeOf(el),                                   //?$view_size
    // The menu key gives a `contextmenu` without a pointer or without a button.
    $kind: e._kind || { touch: 1, pen: 2 }[e.pointerType] || (e.type === 'contextmenu' && (e.button < 0 || e.pointerType === '') ? 3 : 0),
    $button: [0, 2, 1][e.button] || 0,                            //?$button
    $pressure: e.pressure || +(e.type === 'click'),               //?$pressure
    $modifiers: modifiers(e),                                     //?$modifiers
    $id: e.pointerId || 0,                                        //?$id
    $clicks: clicksOf(e),                                         //?$clicks
  };
};
/** Browsers count only clicks, so `on pointer_down` and `on pointer_up` ask the press: it follows the one before if that was the same button, near and a moment ago. */
export const clicksOf = e => {
  const p = press._of.get(e.pointerId), old = press._last;
  if (e.detail || !p) return e.detail || 1;
  if (!p._clicks) {
    const { button, timeStamp } = p._from;
    p._clicks = old && old._button === button && timeStamp - old._time <= 500 && !isFar(p, old, 10) ? old._clicks + 1 : 1;
    press._last = { _button: button, _time: timeStamp, _clicks: p._clicks, clientX: p._from.clientX, clientY: p._from.clientY };
  }
  return p._clicks;
};

/**
 * `wheel`, on the element itself, so that the rest of the page scrolls without waiting for the program. A `Scroll` inside that can still move comes first. The first
 * handler that uses it is the last one that gets it: those of gestures, then those of the view, then the views around. With `asks`, `f` says whether it does.
 */
export const onWheel = (el, f, asks) => hearWheel(el, 1, asks ? f : w => (f(w), true));
/** `wheel` of a gesture, which says whether it has used it. */
export const onPhaseWheel = (el, f) => {
  hearWheel(el, 0, f);
  // Of two fingers on a trackpad, browsers tell as of a wheel with Control, but Safari on a Mac has events of its own.
  let scale = 1;
  ['gesturestart', 'gesturechange'].forEach(type => el.addEventListener(type, e => {
    // Fingers on a screen come as pointers. Asked only here, because the first screen is made without a device.
    if (navigator.maxTouchPoints || e.defaultPrevented) return;
    e.preventDefault();
    const { clientX, clientY } = e, deltaY = -100 * Math.log(e.scale / scale);
    scale = e.scale;
    if (type !== 'gesturestart') e.target.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, composed: true, ctrlKey: true, clientX, clientY, deltaY }));
    else scale = 1;
  }));
};
export const hearWheel = (el, rank, f) => {
  if (el._wheels) return void el._wheels[rank].push(f);
  el._wheels = [[], []], el._wheels[rank].push(f);
  el.addEventListener('wheel', e => {
    if (e.defaultPrevented || reached(e.target).find(n => n === el || canScroll(n, e.deltaX, e.deltaY)) !== el) return;
    const unit = [1, 100 / 3, innerHeight][e.deltaMode];
    const w = { $delta: { $x: e.deltaX * unit * (isMirrored(el) ? -1 : 1), $y: e.deltaY * unit }, $modifiers: modifiers(e), $position: placeOf(e, el) };
    if (turn(() => el._wheels.flat().some(f => f(w)))) e.preventDefault();
  }, { passive: false });
};
export const canScroll = (n, x, y) => {
  const { overflowX, overflowY } = getComputedStyle(n), moves = (at, room, by) => by < 0 ? at > 0 : by > 0 && at < room - 1;
  return /auto|scroll/.test(overflowY) && moves(n.scrollTop, n.scrollHeight - n.clientHeight, y) ||
    /auto|scroll/.test(overflowX) && moves(Math.abs(n.scrollLeft), n.scrollWidth - n.clientWidth, x * (isMirrored(n) ? -1 : 1));
};

/** `drop` of files and text, for the nodes that listen, which are `targeted` while some are over them. With `asks`, `f(items, true)` says whether it takes them: nobody knows them before they are let go. */
export const onDrop = (el, f, asks) => {
  let depth = 0;
  [['dragenter', 1], ['dragover'], ['dragleave', -1], ['drop', 0]].forEach(([type, by]) => el.addEventListener(type, e => {
    // One that wasn't told of `dragenter` leaves it to those around it.
    if (isDisabled(el) || (by < 0 ? !depth : asks && !f([], true))) return;
    if (type !== 'dragover') el.toggleAttribute('data-targeted', (depth = by && depth + by) > 0);
    e.preventDefault();
    e.stopPropagation();
    if (type !== 'drop') return;
    if (e._items) return turn(f, e._items);                     //?WINDOWS
    droppedItems(e.dataTransfer).then(items => { if (isHere(el)) turn(f, items) });
  }));
};

/** Which shortcut key this system has. */
export const isApple = () => /Mac|iP/.test(navigator.platform);
/** The number of a key in the std's `NamedKey`. */
export const keyNumber = key =>
  'Enter,Tab,Space,Escape,Backspace,Delete,ArrowUp,ArrowDown,ArrowLeft,ArrowRight,Home,End,PageUp,PageDown,Insert,ContextMenu,F1,F2,F3,F4,F5,F6,F7,F8,F9,F10,F11,F12'
    .split(',').indexOf(key === ' ' ? 'Space' : key) + 1 || (/^[A-Z]\w+$/.test(key) ? 29 : 0);
/** What an American keyboard has where the name of the key doesn't say it. */
export const SIGNS = {
  Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Backquote: '`',
  Comma: ',', Period: '.', Slash: '/', IntlBackslash: '<',
};
/** What a key types without Shift and Alt, in Latin letters. Only some browsers know the keyboard. In others, it is a guess for signs. */
export const baseOf = e => {
  if (keyNumber._keys === undefined) {
    keyNumber._keys = null;
    navigator.keyboard?.getLayoutMap?.().then(keys => keyNumber._keys = keys, () => {});
  }
  // A browser that fills in a field sends an event without a key.
  const own = (e.key || '').toLowerCase(), isKnown = !e.altKey && (!e.shiftKey || own !== e.key), isLatin = key => key && /^[\0-\u024f\u1e00-\u1eff]*$/.test(key);
  return [isKnown ? own : keyNumber._keys?.get(e.code), SIGNS[e.code] || /^(?:Key|Digit)(.)$/.exec(e.code)?.[1].toLowerCase()].find(isLatin) || own;
};
/** The std's `Key` */
export const keyData = e => {
  const named = keyNumber(e.key), types = !named || named === 3;
  return {
    $named: named,
    $text: types && e.key || '',
    $modifiers: modifiers(e),
    $repeated: e.repeat,                                          //?$repeated
    $command: isApple() ? e.metaKey : e.ctrlKey,
    $base: types ? baseOf(e) : '',                                //?$base
  };
};
