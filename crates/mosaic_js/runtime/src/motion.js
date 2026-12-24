// Enter and exit transitions, moving among siblings, shared views, springs. Changes of size and look are CSS transitions.
//
// A motion is `{ _ease, _ms, _wait, _spring }`: a CSS easing, times in ms, and `[stiffness, damping, mass]` for springs.
// A transition is `{ _look, _motion, _collapse, _deep }`: CSS properties where it starts or ends, and whether it also runs together with its surroundings.
import { unit } from './color.js';
import { lastOf, parentOf, removeNodes, adopting } from './block.js';

export const elementsOf = b => {
  const list = [];
  for (let n = b._n; n; n = n === lastOf(b) ? null : n.nextSibling) if (n.nodeType === 1) list.push(n);
  return list;
};
export const lessMotion = () => matchMedia('(prefers-reduced-motion:reduce)').matches;
/** Starts an animation between two looks. With reduced motion only the opacity changes. */
export const play = (el, frames, m, options) =>
  el.animate(lessMotion() ? frames.map(({ opacity }) => opacity === undefined ? {} : { opacity }) : frames, { easing: m._ease, duration: m._ms, delay: m._wait, ...options });

/** What a view looks like when it takes no space along the direction in which its parent places it, including the space before it. */
export const collapsed = el => {
  const parent = getComputedStyle(el.parentNode), row = parent.display === 'flex' && !parent.flexDirection.indexOf('row'), alone = el.parentNode.children.length < 2;
  return row
    ? { width: '0px', minWidth: '0px', paddingInline: '0px', borderInlineWidth: '0px', marginInlineStart: alone ? '0px' : `-${parseFloat(parent.columnGap) || 0}px`, overflow: 'clip' }
    : { height: '0px', minHeight: '0px', paddingBlock: '0px', borderBlockWidth: '0px', marginBlockStart: alone ? '0px' : `-${parseFloat(parent.rowGap) || 0}px`, overflow: 'clip' };
};
/** The size it has now, which an animation can start from. */
export const sized = el => {
  const { width, height } = getComputedStyle(el);
  return { width, height, overflow: 'clip' };
};
export const lookOf = (el, t) => t._collapse ? { ...t._look, ...collapsed(el) } : t._look;

/** Runs `enter` for the nodes of a block that was put into something that is on the screen already. */
export const enter = b => {
  if (adopting._nodes || !b._n.parentNode.isConnected) return;
  const from = b._up._leaving?.get(b._id);
  if (from) b._up._leaving.delete(b._id);
  elementsOf(b).forEach((el, i) => {
    const t = el._enter, old = from?.[i];
    if (old) {
      // It was still going away: this one continues from there.
      const { opacity, transform, height, width } = getComputedStyle(old), look = { opacity, transform };
      if (el._exit._collapse) Object.assign(look, { height, width, minHeight: '0px', minWidth: '0px', overflow: 'clip' });
      old.remove();
      play(el, [look, el._exit._collapse ? sized(el) : {}], (t || el._exit)._motion);
    } else if (t && !t._deep) play(el, [lookOf(el, t), t._collapse ? sized(el) : {}], t._motion, { fill: 'backwards' });
  });
};
export const exits = b => elementsOf(b).some(el => el._exit || leavingInside(el).length);
/** Views inside that also leave with their surroundings. */
export const leavingInside = el => [...el.querySelectorAll('[data-leave]')];
/** Runs `exit` for the nodes of a block, and removes them after that. False when it has none. */
export const leave = b => {
  const connected = b._n.isConnected, all = connected ? elementsOf(b) : [], moving = all.filter(el => el._exit || leavingInside(el).length);
  if (!moving.length) return false;
  (b._up._leaving ||= new Map).set(b._id, moving);
  const looks = moving.map(sized);
  removeNodesExcept(b, moving);
  moving.forEach((el, i) => {
    el.inert = true;
    const running = el._exit ? [[el, el._exit]] : [];
    leavingInside(el).forEach(inner => running.push([inner, inner._exit]));
    if (!el._exit?._collapse) takeOut(el, looks[i]);
    Promise.all(running.map(([node, t]) => play(node, [t._collapse ? looks[i] : {}, lookOf(node, t)], t._motion, { fill: 'forwards' }).finished)).then(() => {
      const list = b._up._leaving;
      if (list.get(b._id) === moving) list.delete(b._id);
      el.remove();
    }, () => el.remove());
  });
  return true;
};
export const removeNodesExcept = (b, stay) => {
  const last = lastOf(b);
  for (let n = b._n, next; n; n = next) {
    next = n === last ? null : n.nextSibling;
    if (!stay.includes(n)) n.remove();
  }
};
/** Leaves it where it is, and lets its neighbors move together. */
export const takeOut = (el, { width, height }) => {
  const parent = getComputedStyle(el.parentNode), row = !parent.flexDirection.indexOf('row'), alone = el.parentNode.children.length < 2;
  if (parent.display !== 'flex' || getComputedStyle(el).position === 'fixed') return;
  Object.assign(el.style, { flex: 'none', width, height });
  el.style[row ? 'marginInlineEnd' : 'marginBlockEnd'] = `-${parseFloat(row ? width : height) + (alone ? 0 : parseFloat(row ? parent.columnGap : parent.rowGap) || 0)}px`;
};

/** Where views with `animate` were among their siblings before the first change in this turn. */
export const places = { _parents: new Set, _at: new Map };
export const placeIn = (el, outer) => {
  const own = el.getBoundingClientRect();
  return [own.x - outer.x, own.y - outer.y];
};
/** Called before blocks come, go or move. */
export const beforeMoves = r => {
  const parent = parentOf(r);
  if (places._parents.has(parent) || !parent.isConnected || adopting._nodes) return;
  places._parents.add(parent);
  let outer;
  for (const el of parent.children) if (el._motion) places._at.set(el, placeIn(el, outer ||= parent.getBoundingClientRect()));
};
/** Called at the end of the turn: what is somewhere else now moves there from where it was. */
export const playMoves = () => {
  const list = [...places._at].filter(([el]) => el.isConnected && !el.inert);
  places._parents.clear();
  places._at.clear();
  list.forEach(([el]) => el._gliding?._animation.cancel());
  const outer = new Map;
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
    _deep: t.$with_parent,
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

/** Views with `shared: "name"`: the ones on the screen, where they were before this turn changed anything, and those added since. */
export const shared = { _live: new Map, _was: new Map, _new: [] };
/** Called before views are updated. */
export const measureShared = () => {
  if (!shared._was.size) shared._live.forEach((el, name) => shared._was.set(name, [el, el.getBoundingClientRect()]));
};
/** For a new node. Gives a function for when it is removed or gets another name. */
export const shareView = (el, name) => {
  shared._live.set(name, el);
  shared._new.push([el, name]);
  return () => { if (shared._live.get(name) === el) shared._live.delete(name) };
};
/** Called at the end of the turn: a new view takes the place of one with its name that is gone, and moves from there. */
export const playShared = () => {
  shared._new.splice(0).forEach(([el, name]) => {
    const [old, from] = shared._was.get(name) || [];
    if (!old || old === el || !el.isConnected) return;
    // Neither of the two enters or exits.
    el.getAnimations().forEach(a => a.cancel());
    old.inert && old._exit ? old.remove() : old.style.visibility = 'hidden';
    const to = el.getBoundingClientRect();
    if (to.width && to.height) play(el, [
      { transformOrigin: '0 0', transform: `translate(${from.x - to.x}px,${from.y - to.y}px) scale(${from.width / to.width},${from.height / to.height})` },
      { transformOrigin: '0 0', transform: 'none' },
    ], el._motion);
  });
  shared._was.clear();
};
