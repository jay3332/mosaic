// Events. Handlers are properties of elements: `el._click = (event, el) => …`. A listener on the document, one per kind that the program uses, finds them.
// Generated code adds those at the start: `on('click', onClick)`.
import { turn } from './tree.js';
import { after } from './task.js';
import { FOCUSABLE, focusing } from './focus.js';

export const on = (type, f) => document.addEventListener(type, f);
export const isMirrored = () => document.dir === 'rtl';
/** The nodes that an event is for, from the inside out. A layer is the end: what happens inside doesn't reach what it is attached to. */
export const chain = node => {
  const list = [];
  for (; node?.nodeType === 1; node = node.parentNode) {
    list.push(node);
    if (node._layer) break;                                     //?LAYER
  }
  return list;
};
export const isDisabled = node => node?.closest?.(':disabled,[aria-disabled=true]');
/** The nodes that get an event of the user. */
export const reached = node => isDisabled(node) ? [] : chain(node);
/** Gives an event to each of some nodes, each time as a turn. One that a turn before has removed doesn't get it. */
export const tell = (nodes, handler, e) => nodes.forEach(n => { if (handler(n)) turn(() => isHere(n) && handler(n)?.(e, n)) });
export const isHere = n => n.isConnected && !n.closest('[inert]');

/**
 * `_of`: the presses going on, by pointer: `{ _nodes, _owner, _event }`, the nodes that get their events, the one that has claimed it, and the last event.
 * `_over`: the last press was claimed, or was a long one, so the click after it doesn't count.
 */
export const press = { _over: false, _of: new Map, _drag: undefined };
export const nodesOf = e => press._of.get(e.pointerId)?._nodes || reached(e.target);

export const onClick = e => {
  if (isDisabled(e.target)) return e.preventDefault();          //?LINK
  const n = reached(e.target).find(n => n._click
    || n.localName === 'a'                                      //?LINK
  );
  if (press._over && e.pointerType) return e.preventDefault();  //?PRESS
  const link = n?.localName === 'a' && n.getAttribute('href');  //?LINK
  // With a modifier the browser opens a link in another tab or window.
  if (link && (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey)) return;   //?LINK
  if (n?._click) turn(n._click, e, n);
  if (link && n._go) {                                          //?ROUTER
    e.preventDefault();                                         //?ROUTER
    turn(n._go, link);                                          //?ROUTER
  }                                                             //?ROUTER
};
export const onDoubleClick = e => { tell(first(reached(e.target), n => n._double), n => n._double, e) };
export const onContextMenu = e => {
  const nodes = first(reached(e.target), n => n._menu);
  if (nodes.length) e.preventDefault();
  tell(nodes, n => n._menu, e);
};
export const first = (nodes, listens) => nodes.filter(listens).slice(0, 1);

export const onPointerDown = e => {
  if (e.button > 2) return;
  const nodes = reached(e.target);
  press._over = false;                                          //?PRESS
  press._of.set(e.pointerId, { _nodes: nodes, _owner: undefined, _event: e });
  focusing._asked = undefined;                                  //?FOCUS
  tell(nodes, n => n._down, e);
  startDrag(e, nodes);                                          //?DRAG
  startHold(e, nodes);                                          //?HOLD
};
/** While it is pressed, a pointer belongs to the nodes that it was pressed on. */
export const onPointerMove = e => {
  const p = press._of.get(e.pointerId);                         //?PRESS
  if (p) p._event = e;                                          //?PRESS
  tell(nodesOf(e), n => n._move, e);
  moveDrag(e, 1);                                               //?DRAG
  moveHold(e);                                                  //?HOLD
};
export const onPointerUp = e => endPress(e, n => n._up, 2);
export const onPointerCancel = e => endPress(e, n => n._cancel, 3);
export const endPress = (e, handler, phase) => {
  const nodes = nodesOf(e);
  press._of.get(e.pointerId)?._owner?.removeAttribute('data-held');   //?PRESS
  press._of.delete(e.pointerId);
  tell(nodes, handler, e);
  moveDrag(e, phase);                                           //?DRAG
  endHold();                                                    //?HOLD
};
/** A node takes a press for itself, as long as nobody has. For all others it is over. */
export const claimPress = (el, id) => {
  const p = press._of.get(id), others = p._nodes.filter(n => n !== el), d = press._drag;
  if (p._owner || !p._nodes.includes(el)) return;
  p._owner = el;
  p._nodes = [el];
  press._over = true;
  el.setPointerCapture(id);
  // `pressed` ends for what is inside of it and around it.
  el.setAttribute('data-held', '');
  endHold();                                                    //?HOLD
  tell(others, n => n._cancel, p._event);
  if (d?._id === id && d._el !== el) moveDrag(p._event, 3);     //?DRAG
};
/** `claim()` in a gesture on `el`: takes all presses that began there. */
export const claim = el => press._of.forEach((p, id) => claimPress(el, id));
/** For a node with a gesture that claims: once it has, a finger scrolls nothing. */
export const mayClaim = el => el.addEventListener('touchmove', e => { if (el.hasAttribute('data-held')) e.preventDefault() }, { passive: false });
/** After `pointerdown`, the browser would give the focus to what was pressed, even if a handler has just given it to something else. */
export const onMouseDown = e => {
  if (focusing._asked !== undefined && focusing._asked !== e.target.closest(FOCUSABLE)) e.preventDefault();
  focusing._asked = undefined;
};

// Drag: starts with the press, on the innermost node that listens.
export const startDrag = (e, nodes) => {
  const [el] = first(nodes, n => n._drag);
  if (!el || e.button || press._drag) return;
  press._drag = { _el: el, _id: e.pointerId, _at: [e.clientX, e.clientY], _start: placeOf(e, el), _last: [e.clientX, e.clientY], _track: [] };
  moveDrag(e, 0);
};
export const moveDrag = (e, phase) => {
  const d = press._drag;
  if (d?._id !== e.pointerId) return;
  const { _el: el, _at: at, _last: last, _track: track } = d, x = e.clientX, y = e.clientY, mirror = isMirrored() ? -1 : 1;
  if (phase === 3) {
    // Browsers send no useful position with it.
    return press._drag = undefined, void tell([el], n => n._drag, dragData(e, d, 3, last, [0, 0]));
  }
  track.push([x, y, e.timeStamp]);
  while (e.timeStamp - track[0][2] > 100) track.shift();
  const [x0, y0, t0] = track[0] || [x, y, 0], time = (e.timeStamp - t0) / 1000;
  if (phase === 1 && Math.hypot(x - at[0], y - at[1]) > (e.pointerType === 'mouse' ? 3 : 10)) claimPress(el, d._id);
  const data = dragData(e, d, phase, [x, y], time ? [(x - x0) / time * mirror, (y - y0) / time] : [0, 0]);
  d._last = [x, y];
  if (phase === 2) press._drag = undefined;
  tell([el], n => n._drag, data);
};
/** The std's `Drag` */
export const dragData = (e, s, phase, [x, y], [vx, vy]) => {
  const { width, height } = s._el.getBoundingClientRect(), mirror = isMirrored() ? -1 : 1;
  return {
    $phase: phase,
    $start: s._start,
    $position: placeOf({ clientX: x, clientY: y }, s._el),
    $offset: { $x: (x - s._at[0]) * mirror, $y: y - s._at[1] },
    $delta: { $x: (x - s._last[0]) * mirror, $y: y - s._last[1] },
    $velocity: { $x: vx, $y: vy },
    $size: { $width: width, $height: height },
  };
};

// Long press: half a second without moving.
export const hold = { _stop: undefined, _at: undefined };
export const startHold = (e, nodes) => {
  const found = first(nodes, n => n._hold);
  endHold();
  if (!found.length || e.button) return;
  hold._at = [e.clientX, e.clientY];
  hold._stop = after(500, () => {
    // Another view may still claim the press, but there is no click.
    press._over = true;
    tell(found, n => n._hold, e);
  });
};
export const moveHold = e => { if (hold._at && Math.hypot(e.clientX - hold._at[0], e.clientY - hold._at[1]) > 10) endHold() };
export const endHold = () => {
  hold._stop?.();
  hold._stop = hold._at = undefined;
};

// Hover: the nodes that the pointer is in now.
export const hovering = { _nodes: [] };
export const setHovered = nodes => {
  const old = hovering._nodes;
  hovering._nodes = nodes = nodes.filter(n => n._hover);
  old.forEach(n => nodes.includes(n) || tell([n], n => n._hover, false));
  nodes.reverse().forEach(n => old.includes(n) || tell([n], n => n._hover, true));
};
export const onPointerOver = e => {
  if (press._of.get(e.pointerId)?._owner) return;               //?PRESS
  if (e.pointerType !== 'touch') setHovered(chain(e.target));
};
export const onPointerOut = e => { e.relatedTarget || setHovered([]) };

/** Where the pointer is in a view, from its top start corner. */
export const placeOf = (e, el) => {
  const r = el.getBoundingClientRect();
  return { $x: isMirrored() ? r.right - e.clientX : e.clientX - r.x, $y: e.clientY - r.y };
};
export const modifiers = e => ({ $shift: e.shiftKey, $control: e.ctrlKey, $alt: e.altKey, $meta: e.metaKey });
/** The std's `Pointer`. A click without a pointer, by a key or assistive technology, is in the middle. */
export const pointer = (e, el) => {
  const r = el.getBoundingClientRect(), at = e.pointerType === '' ? { clientX: r.x + r.width / 2, clientY: r.y + r.height / 2 } : e;
  return {
    $position: placeOf(at, el),
    $window_position: { $x: at.clientX, $y: at.clientY },
    $view_size: { $width: r.width, $height: r.height },
    $kind: { touch: 1, pen: 2 }[e.pointerType] || 0,
    $button: [0, 2, 1][e.button] || 0,
    $pressure: e.pressure || (e.type === 'click' ? 1 : 0),
    $modifiers: modifiers(e),
    $id: e.pointerId || 0,
    $clicks: Math.max(e.detail, 1),
  };
};

/** `wheel`, on the element itself, so that the rest of the page scrolls without waiting for the program. A `Scroll` inside that can still move comes first. */
export const onWheel = (el, f) => el.addEventListener('wheel', e => {
  if (reached(e.target).find(n => n === el || n._wheels || canScroll(n, e.deltaX, e.deltaY)) !== el) return;
  e.preventDefault();
  const unit = [1, 20, innerHeight][e.deltaMode];
  turn(f, { $delta: { $x: e.deltaX * unit * (isMirrored() ? -1 : 1), $y: e.deltaY * unit }, $modifiers: modifiers(e) });
}, { passive: false }, el._wheels = true);
export const canScroll = (n, x, y) => {
  const { overflowX, overflowY } = getComputedStyle(n), moves = (at, room, by) => by < 0 ? at > 0 : by > 0 && at < room - 1;
  return /auto|scroll/.test(overflowY) && moves(n.scrollTop, n.scrollHeight - n.clientHeight, y) ||
    /auto|scroll/.test(overflowX) && moves(Math.abs(n.scrollLeft), n.scrollWidth - n.clientWidth, x * (isMirrored() ? -1 : 1));
};

/** `drop`, for the nodes that listen, which are `hovered` while something is over them. */
export const onDrop = (el, f) => {
  let depth = 0;
  const over = by => {
    depth = by ? Math.max(depth + by, 0) : 0;
    el.toggleAttribute('data-over', depth > 0);
  };
  el.addEventListener('dragenter', e => { isDisabled(el) || (over(1), e.preventDefault(), e.stopPropagation()) });
  el.addEventListener('dragover', e => { isDisabled(el) || (e.preventDefault(), e.stopPropagation()) });
  el.addEventListener('dragleave', e => { isDisabled(el) || (over(-1), e.stopPropagation()) });
  el.addEventListener('drop', e => {
    if (isDisabled(el)) return;
    over(0);
    e.preventDefault();
    e.stopPropagation();
    const text = e.dataTransfer.getData('text/plain');
    Promise.all(Array.from(e.dataTransfer.files, async file => ({ _tag: 1, _0: file.name, _1: [...new Uint8Array(await file.arrayBuffer())] })))
      .then(files => { if (isHere(el)) turn(f, text ? [{ _tag: 0, _0: text }, ...files] : files) });
  });
};

/** Which shortcut key this system has. */
export const isApple = () => /Mac|iP/.test(navigator.platform);
/** The number of a key in the std's `NamedKey`. */
export const keyNumber = key =>
  'Enter,Tab,Space,Escape,Backspace,Delete,ArrowUp,ArrowDown,ArrowLeft,ArrowRight,Home,End,PageUp,PageDown,Insert,ContextMenu,F1,F2,F3,F4,F5,F6,F7,F8,F9,F10,F11,F12'
    .split(',').indexOf(key === ' ' ? 'Space' : key) + 1 || ([...key].length === 1 ? 0 : 29);
/** The std's `Key` */
export const keyData = e => {
  const named = keyNumber(e.key), command = isApple() ? e.metaKey : e.ctrlKey;
  return {
    $named: named,
    $text: named && named !== 3 ? '' : command ? e.key.toLowerCase() : e.key,
    $modifiers: modifiers(e),
    $repeated: e.repeat,
    $command: command,
  };
};
