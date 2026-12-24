// Enter and exit transitions, moving among siblings, shared views, springs. Changes of size and look are CSS transitions.
//
// A motion is `{ _ease, _ms, _wait, _spring }`: a CSS easing, times in ms, and `[stiffness, damping, mass]` for springs.
// A transition is `{ _look, _motion, _collapse }`: CSS properties where it starts or ends. One of `exit` that also runs together with its surroundings has the
// attribute `data-leave`; `enter` that does so, or that repeats, is an animation of the style sheet.
import { unit } from './color.js';
import { isMirrored } from './event.js';
import { lastOf, parentOf, adopting } from './block.js';

export const elementsOf = b => {
  const list = [];
  for (let n = b._n; n; n = n === lastOf(b) ? null : n.nextSibling) if (n.nodeType === 1) list.push(n);
  return list;
};
export const lessMotion = () => matchMedia('(prefers-reduced-motion:reduce)').matches;
/** Starts an animation between two looks. With reduced motion only the opacity changes, and all else is at the end at once. */
export const play = (el, frames, m, options) => {
  const less = lessMotion(), end = frames.at(-1), fades = frames.some(f => f.opacity !== undefined);
  return el.animate(less ? frames.map(f => fades ? { ...end, opacity: f.opacity } : end) : frames, { easing: m._ease, duration: less && !fades ? 0 : m._ms, delay: m._wait, ...options });
};

/** What a view looks like when it takes no space along the direction in which its parent places it, including the space before it. */
export const collapsed = el => {
  const parent = getComputedStyle(el.parentNode), row = parent.display === 'flex' && !parent.flexDirection.indexOf('row'), side = row ? 'Inline' : 'Block', length = row ? 'Width' : 'Height';
  return {
    [length.toLowerCase()]: 0,
    ['min' + length]: 0,
    [`padding${side}`]: 0,
    [`border${side}Width`]: 0,
    [`margin${side}Start`]: el.parentNode.children.length < 2 ? 0 : `-${parseFloat(row ? parent.columnGap : parent.rowGap) || 0}px`,
    flexGrow: 0,
    overflow: 'clip',
  };
};
/** The look and, with `size`, the size that a view has now, which an animation can start from. */
export const lookNow = (el, size) => {
  const { opacity, transform, width, height } = getComputedStyle(el);
  return { opacity, transform, ...size && { width, height, minWidth: '0px', minHeight: '0px', overflow: 'clip' } };
};
export const lookOf = (el, t) => t._collapse ? { ...t._look, ...collapsed(el) } : t._look;

/** What was added since the last frame. */
export const fresh = { _nodes: undefined };
export const freshNodes = () => fresh._nodes ||= (requestAnimationFrame(() => { fresh._nodes = undefined }), new WeakSet);
export const isFresh = node => node && (fresh._nodes.has(node) || isFresh(node.parentNode));
/** Nodes with `enter` that were added in this turn, and for each the one that was still going away, if there is one. */
export const entering = new Map;
/** Called for a block that was put into something that is on the screen already. */
export const enter = b => {
  const parent = b._n.parentNode, list = elementsOf(b);
  if (adopting._nodes || !parent.isConnected) return;
  const nodes = freshNodes(), late = isFresh(parent), from = b._up._leaving?.get(b._id);
  if (from) b._up._leaving.delete(b._id);
  list.forEach((el, i) => {
    nodes.add(el);
    if (el._enter && !late) entering.set(el, from?.[i]);
    else from?.[i]?.remove();
  });
};
/** Called at the end of the turn, when all are there: looking at each one after adding it would lay out the page each time. */
export const playEnters = () => {
  const list = [...entering].filter(([el]) => el.isConnected), looks = list.map(([el, old]) => old && lookNow(old, el._enter._collapse || old._exit?._collapse));
  entering.clear();
  // One that was going away disappears, and the new one goes on from there.
  list.forEach(([, old]) => old?.remove());
  list.map(([el], i) => {
    const t = el._enter;
    return [el, [looks[i] || lookOf(el, t), t._collapse || looks[i]?.height ? lookNow(el, true) : {}], t._motion, { fill: 'backwards' }];
  }).forEach(args => play(...args));
};

/**
 * Before the first change in this turn: which parents were looked at, by their `children`, and the place and size of each view in them that may leave, and its
 * look if that is changing. Other changes move them, and finding this out later, one by one, would lay out the page each time.
 */
export const leavers = new Map;
/** Called before blocks go. */
export const beforeLeaving = r => {
  const parent = parentOf(r), { children } = parent;
  if (leavers.has(children) || !parent.isConnected || document.hidden) return;
  leavers.set(children);
  const deep = parent.querySelector('[data-leave]'), list = [...children].filter(el => (el._exit || deep) && !el._leaves);
  if (!list[0]) return;
  if (getComputedStyle(parent).position === 'static') parent.style.position = 'relative';
  const moving = new Set(parent.getAnimations({ subtree: true }).map(a => a.effect.target));
  for (const el of list) {
    const { width, height } = getComputedStyle(el);
    leavers.set(el, [{ left: el.offsetLeft + 'px', top: el.offsetTop + 'px', width, height }, moving.has(el) && lookNow(el)]);
  }
};
/** Runs `exit` for the nodes of a block, and removes them after that. False when it has none. */
export const leave = b => {
  // With holes, so that each has the number that it has in the block.
  const list = elementsOf(b).map(el => leavers.has(el) && (el._exit || el.querySelector('[data-leave]')) ? el : undefined), last = lastOf(b);
  if (!list.some(el => el)) return false;
  (b._up._leaving ||= new Map).set(b._id, list);
  for (let n = b._n, next; n; n = next) {
    next = n === last ? null : n.nextSibling;
    if (!list.includes(n)) n.remove();
  }
  list.forEach(el => {
    if (!el) return;
    const [place, look] = leavers.get(el), { width, height } = place, t = el._exit, size = t?._collapse, over = () => {
      if (b._up._leaving.get(b._id) === list) b._up._leaving.delete(b._id);
      el.remove();
    };
    const plays = [el, ...el.querySelectorAll('[data-leave]')].filter(n => n._exit && !n._leaves).map(n => [n, [
      { ...n === el ? look : n.getAnimations()[0] && lookNow(n), ...n === el && size && { width, height, minWidth: '0px', minHeight: '0px', overflow: 'clip' } },
      n === el ? lookOf(el, t) : n._exit._look,
    ], n._exit._motion, { fill: 'forwards' }]);
    el.inert = el._leaves = true;
    // It keeps its place among the others if it collapses, or else its place on the screen.
    if (size) el.style.flexShrink = 0;
    else if (getComputedStyle(el).position !== 'fixed') for (const [name, value] of Object.entries({
      position: 'absolute', inset: 'auto', ...place, minWidth: 0, maxWidth: 'none', minHeight: 0, maxHeight: 'none', margin: 0, gridArea: 'auto',
    })) el.style.setProperty(name.replace(/[A-Z]/, '-$&'), value, 'important');
    el.querySelectorAll('[popover]:not([data-leave]):popover-open').forEach(layer => layer.hidePopover());   //?LAYER
    Promise.all(plays.map(args => play(...args).finished)).then(over, over);
  });
  return true;
};

/** Before the first change in this turn: which parents were looked at, by their `children`, and where views with `animate` were in them. */
export const places = new Map;
/** From the top start corner of the parent. */
export const placeIn = (el, outer) => {
  const own = el.getBoundingClientRect();
  return [isMirrored() ? own.right - outer.right : own.x - outer.x, own.y - outer.y];
};
/** Called before blocks come, go or move. */
export const beforeMoves = r => {
  const parent = parentOf(r), { children } = parent;
  if (places.has(children) || !parent.isConnected || adopting._nodes) return;
  places.set(children);
  let outer;
  for (const el of children) if (el._motion && !el._leaves) places.set(el, placeIn(el, outer ||= parent.getBoundingClientRect()));
};
/** Called at the end of the turn: what is somewhere else now moves there from where it was. */
export const playMoves = () => {
  const list = [...places].filter(([el, at]) => at && el.isConnected && !el._leaves), outer = new Map;
  places.clear();
  list.forEach(([el]) => el._gliding?._animation.cancel());
  list.map(([el, [x, y]]) => {
    const parent = el.parentNode;
    if (!outer.has(parent)) outer.set(parent, parent.getBoundingClientRect());
    const [toX, toY] = placeIn(el, outer.get(parent));
    return [el, x - toX, y - toY];
  }).forEach(([el, x, y]) => {
    const old = el._gliding;
    el._gliding = undefined;
    if (x || y) el._gliding = glide(el, [x, y], m => play(el, [{ transform: `translate(${x}px,${y}px)` }, {}], m, { composite: 'add' }), old);
  });
};
/** Starts a movement from `from`, a vector relative to where it ends. A spring goes on with the speed that `old` has now. */
export const glide = (el, from, start, old) => {
  const m = el._motion, f = m._spring && spring(m._spring, old ? speedAlong(old, from.map(x => -x)) : 0);
  return { _animation: start(f && old ? { ...m, ...easingOf(f) } : m), _from: from, _to: from.map(() => 0), _f: f, _start: document.timeline.currentTime + m._wait };
};
/** The speed of a movement now, as a part of the way `way` per second. */
export const speedAlong = (old, way) => {
  const t = (document.timeline.currentTime - old._start) / 1000, length = way.reduce((sum, x) => sum + x * x, 0);
  if (!old._f || t <= 0 || !length || old._from.length !== way.length) return 0;
  const speed = (old._f(t + .001) - old._f(t - .001)) * 500;
  return old._from.reduce((sum, x, i) => sum + speed * (old._to[i] - x) * way[i], 0) / length;
};

/** The way of a weight on a spring from 0 to 1, by time in seconds. `speed` is how fast it is at the start. */
export const spring = ([stiffness, damping, mass], speed) => {
  const w = Math.sqrt(stiffness / mass), decay = damping / (2 * mass), d = Math.sqrt(Math.abs(w * w - decay * decay));
  return t => 1 - Math.exp(-decay * t) * (
    d < .001 ? 1 + (w - speed) * t
      : decay < w ? Math.cos(d * t) + (decay - speed) / d * Math.sin(d * t)
      : Math.cosh(d * t) + (decay - speed) / d * Math.sinh(d * t));
};
/** Easing and duration of such a movement. The compiler does the same for motions that it knows. */
export const easingOf = f => {
  let end = 10;
  while (end > .02 && Math.abs(f(end) - 1) < .001) end -= .01;
  const n = Math.min(Math.ceil(end * 60), 100), points = [];
  for (let i = 0; i < n; i++) points.push(+f(end * i / n).toFixed(4));
  return { _ease: `linear(${points},1)`, _ms: Math.round(end * 1000) };
};
/** Turns a `Motion` that the program computed into the form above. One that makes no sense is `.instant`. */
export const motionOf = m => {
  const values = [m._0, m._1, m._2], wait = Math.max(m._tag === 2 ? m._3 : m._5, 0) || 0, usable = x => x > 0 && x < Infinity;
  if (m._tag === 2 && values.every(usable)) return { ...easingOf(spring(values, 0)), _wait: wait, _spring: values };
  return m._tag === 1 && usable(m._0) && [m._1, m._2, m._3, m._4].every(x => x * 0 === 0)
    ? { _ease: `cubic-bezier(${unit(m._1)},${m._2},${unit(m._3)},${m._4})`, _ms: m._0, _wait: wait, _spring: undefined }
    : { _ease: 'linear', _ms: 0, _wait: wait, _spring: undefined };
};
/** Turns a `Transition` that the program computed into the form above. `usual` is the theme's motion. */
export const transitionOf = (t, usual) => {
  const m = t.$motion ? motionOf(t.$motion) : usual;
  return {
    _look: { opacity: t.$opacity, transform: `translate(calc(${t.$offset_x}px*var(--dir,1)),${t.$offset_y}px) scale(${t.$scale}) rotate(${t.$rotate}deg)` },
    _motion: { ...m, _wait: m._wait + t.$delay },
    _collapse: t.$collapse,
  };
};

/** For `transitionrun` on the document: a CSS transition of a view with a spring that starts while another is running goes on with its speed. */
export const onTransition = e => {
  const el = e.target, m = el._motion;
  if (!m?._spring) return;
  const animation = el.getAnimations().find(a => a.transitionProperty === e.propertyName), runs = el._runs ||= {};
  if (!animation) return;
  const name = e.propertyName.replace(/-(.)/g, (_, c) => c.toUpperCase()),
    [from, to] = animation.effect.getKeyframes().map(k => (k[name].match(/-?[\d.]+(e-?\d+)?/g) || []).map(Number)), old = runs[name];
  const f = spring(m._spring, old && from.length === to.length ? speedAlong(old, to.map((x, i) => x - from[i])) : 0);
  if (old) {
    const to = easingOf(f);
    animation.effect.updateTiming({ easing: to._ease, duration: to._ms });
  }
  runs[name] = { _from: from, _to: to, _f: f, _start: (animation.startTime ?? document.timeline.currentTime) + m._wait };
};

/** Views with `shared: "name"`: names by element, where they were before this turn changed anything, what has gone since the last frame, and what is new. */
export const shared = { _live: new Map, _was: new Map, _gone: new Map, _new: [] };
/** Called before views are updated. */
export const measureShared = () => {
  if (!shared._was.size) shared._live.forEach((_, el) => shared._was.set(el, el.getBoundingClientRect()));
};
/** For a new node; `m` is how it moves. Gives a function for when it is removed or gets another name. */
export const shareView = (el, name, m) => {
  shared._live.set(el, name);
  if (name) shared._new.push([el, name, m]);
  return () => {
    const was = shared._was.get(el);
    shared._live.delete(el);
    if (name && was) shared._gone.set(name, [el, was]);
  };
};
/** Called at the end of the turn: a new view takes the place of one with its name that is gone, and moves from there. */
export const playShared = () => {
  shared._new.splice(0).forEach(([el, name, m]) => {
    const [old, from] = shared._gone.get(name) || [];
    // One that has only got another name isn't new, or gone.
    if (!old || shared._live.has(old) || shared._was.has(el) || !el.isConnected) return;
    shared._gone.delete(name);
    // Neither of the two enters or exits.
    el.getAnimations().forEach(a => a.cancel());
    old._leaves ? old.remove() : old.style.visibility = 'hidden';
    const to = el.getBoundingClientRect();
    if (to.width && to.height) play(el, [
      { transformOrigin: '0 0', transform: `translate(${from.x - to.x}px,${from.y - to.y}px) scale(${from.width / to.width},${from.height / to.height})` },
      { transformOrigin: '0 0', transform: 'none' },
    ], m);
  });
  shared._was.clear();
  if (shared._gone.size) requestAnimationFrame(() => shared._gone.clear());
};
