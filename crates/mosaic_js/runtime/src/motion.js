// Enter and exit transitions, moving among siblings, shared views, springs. Changes of size and look are CSS transitions.
//
// A motion is `{ _ease, _ms, _wait, _spring }`: a CSS easing, times in ms, and `[stiffness, damping, mass]` for springs.
// A transition is `{ _look, _motion, _collapse }`: CSS properties where it starts or ends. One of `exit` that also runs together with its surroundings has the
// attribute `data-leave`; `enter` that does so, or that repeats, is an animation of the style sheet.
//
// All of these go from what the last frame showed to what the next one will, however many turns there are in between. So places are read once, before the
// first change since the last frame, when nothing has to be laid out for it, and everything starts once, in `playNow`, after the layout of the next frame and
// before it is painted.
import { unit } from './color.js';
import { isMirrored } from './event.js';
import { lastOf, parentOf, adopting } from './block.js';
import { layers, placeLayers } from './layer.js';

export const elementsOf = b => {
  const list = [];
  for (let n = b._n; n; n = n === lastOf(b) ? null : n.nextSibling) if (n.nodeType === 1) list.push(n);
  return list;
};
export const lessMotion = () => matchMedia('(prefers-reduced-motion:reduce)').matches;
/** Starts an animation between two looks. With reduced motion only the opacity changes, and all else is at the end at once. */
export const play = (el, frames, m, options) => {
  const less = lessMotion(), end = frames.at(-1), own = less && getComputedStyle(el).opacity, fades = (frames[0].opacity ?? own) != (end.opacity ?? own);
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

/** `_nodes`: what was added since the last frame. `_soon`: whether something waits for the next one. */
export const fresh = { _nodes: undefined, _soon: false, _frame: undefined };
/** What a new `ResizeObserver` watches is told to it after the next layout, also when a frame is being made already. That would be too late for `requestAnimationFrame`. */
export const playSoon = () => {
  if (!fresh._soon) fresh._soon = true, (fresh._frame ||= new ResizeObserver(playNow)).observe(document.documentElement);
};
export const freshNodes = () => (playSoon(), fresh._nodes ||= new WeakSet);
export const isFresh = node => !!node && (fresh._nodes.has(node) || isFresh(node.parentNode));
/** Whether something can be seen, or soon could by scrolling. One that is above and changes its size moves what can be seen. */
export const isNear = ({ left, right, top, bottom }, size) => top < innerHeight * 2 && (size || bottom > -innerHeight && left < innerWidth * 2 && right > -innerWidth);

/** Nodes with `enter` that were added since the last frame, and for each the one that was still going away, if there is one. */
export const entering = new Map;
/** Called for a block that was put into something. */
export const enter = b => {
  const parent = b._n.parentNode;
  if (adopting._nodes || !parent.isConnected) return;
  const nodes = freshNodes(), late = isFresh(parent), from = b._up._leaving?.get(b._id);
  if (from) b._up._leaving.delete(b._id);
  elementsOf(b).forEach((el, i) => {
    nodes.add(el);
    if (el._motion || el._exit) addStage(parent);               //?STAGE
    if (el._enter && !late && !document.hidden) entering.set(el, from?.[i]);
    else from?.[i]?.remove();
  });
};

/** Elements in which there are views with `exit` or `animate`. */
export const stages = new Set;
export const addStage = parent => {
  if (stages.has(parent)) return;
  stages.add(parent);
  if (getComputedStyle(parent).position === 'static') parent.style.position = 'relative';   //?EXIT
};
/** Which of them were looked at since the last frame, and whether something in them has changed; and what was seen: for each view in them its place, whether that is near what is visible, and for `exit` its box. */
export const looked = new Map;
export const seen = new Map;
/** From the top start corner of the parent. */
export const placeIn = (own, outer) => [isMirrored() ? own.right - outer.right : own.x - outer.x, own.y - outer.y];
export const lookAt = parent => {
  if (looked.has(parent)) return;
  if (!parent.isConnected) return void stages.delete(parent);
  looked.set(parent, false);
  const outer = parent.getBoundingClientRect();
  for (const el of parent.children) {
    let goes = el._exit && !el._exit._collapse;                 //?EXIT
    goes ||= el.querySelector('[data-leave]') && !el._exit;     //?DEEP
    if (el._leaves || fresh._nodes?.has(el) || !(el._motion || el._exit
      || goes                                                   //?DEEP
    )) continue;
    const own = el.getBoundingClientRect(), at = { _at: placeIn(own, outer), _near: isNear(own), _box: undefined };
    seen.set(el, at);
    if (goes && (at._near || el._layer)) {                      //?EXIT
      const { width, height } = getComputedStyle(el);           //?EXIT
      at._box = { left: el.offsetLeft + 'px', top: el.offsetTop + 'px', width, height };   //?EXIT
    }                                                           //?EXIT
  }
};
/** Called before blocks come, go or move. Looking at another parent after that lays out the page, so then the rest are looked at too. */
export const beforeChange = r => {
  const parent = parentOf(r);
  if (!parent.isConnected || document.hidden || adopting._nodes) return;
  // Views that came with the parent, and not one by one.
  if (!r._looked) r._looked = true, Array.from(parent.children).some(el => el._motion || el._exit) && addStage(parent);
  if (!looked.has(parent)) {
    if (!stages.has(parent)
      && !parent.querySelector('[data-leave]')                  //?DEEP
      || fresh._nodes && isFresh(parent)) return;
    if (looked.size) stages.forEach(lookAt);
    lookAt(parent);
  }
  looked.set(parent, true);
  playSoon();
};

/** Views that are about to go away: each with the views in it whose `exit` runs, and what happens when that is over. */
export const leaving = [];
/** Keeps the nodes of a block with `exit`, and removes them after that. False when it has none. */
export const leave = b => {
  // With holes, so that each has the number that it has in the block.
  const last = lastOf(b), list = elementsOf(b).map(el => {
    const at = seen.get(el), nodes = at?._box || at && el._exit?._collapse ? [el
      , ...el.querySelectorAll('[data-leave]')                  //?DEEP
    ].filter(n => n._exit && !n._leaves) : [];
    if (!nodes[0]) return;
    leaving.push([el, nodes, () => {
      if (b._up._leaving.get(b._id) === list) b._up._leaving.delete(b._id);
      el.remove();
    }]);
    el.inert = el._leaves = true;
    // It keeps its place among the others if it collapses, or else its place on the screen.
    if (el._exit?._collapse) el.style.flexShrink = 0;
    else if (!el._layer) for (const [name, value] of Object.entries({
      position: 'absolute', inset: 'auto', ...at._box, minWidth: 0, maxWidth: 'none', minHeight: 0, maxHeight: 'none', margin: 0, gridArea: 'auto',
    })) el.style.setProperty(name.replace(/[A-Z]/, '-$&'), value, 'important');
    el.querySelectorAll('[popover]:not([data-leave]):popover-open').forEach(layer => layer.hidePopover());   //?LAYER
    return el;
  });
  if (!list.some(el => el)) return false;
  (b._up._leaving ||= new Map).set(b._id, list);
  for (let n = b._n, next; n; n = next) {
    next = n === last ? null : n.nextSibling;
    if (!list.includes(n)) n.remove();
  }
  return true;
};

/** Starts everything that goes on since the last frame, once the page is laid out. First all that has to be known is read. */
export const playNow = () => {
  if (!fresh._soon) return;
  fresh._soon = false;
  fresh._frame.unobserve(document.documentElement);
  const links = linkShared();                                   //?SHARED
  const comes = [];
  entering.forEach((old, el) => {
    if (!el.isConnected) return;
    const t = el._enter, look = old?.isConnected && lookNow(old, t._collapse || old._exit?._collapse);
    // One that was going away disappears, and the new one goes on from there.
    if (look || isNear(el.getBoundingClientRect(), t._collapse)) comes.push([el, [look || lookOf(el, t), t._collapse || look?.height ? lookNow(el, true) : {}], t._motion, { fill: 'backwards' }]);
  });
  const goes = leaving.splice(0).map(([el, nodes, over]) => {   //?EXIT
    const size = el._exit?._collapse;                           //?EXIT
    return [el, over, !el.isConnected || size && !isNear(el.getBoundingClientRect(), size) ? [] : nodes.map(n => {   //?EXIT
      const whole = n === el && size;                           //?EXIT
      return [n, [lookNow(n, whole), whole ? lookOf(n, n._exit) : n._exit._look], n._exit._motion, { fill: 'forwards' }];   //?EXIT
    })];                                                        //?EXIT
  });                                                           //?EXIT
  // One that came and went again leaves the old one alone.
  entering.forEach((old, el) => el.isConnected && old?.remove());
  entering.clear();
  comes.forEach(args => play(...args));
  // Where things are now, when those that come have no size yet.
  const starts = moves();                                       //?PLACES
  links.forEach(playLink);                                      //?SHARED
  starts.forEach(start => start());                             //?PLACES
  goes.forEach(([el, over, plays]) => plays[0] && el.isConnected ? Promise.all(plays.map(args => play(...args).finished)).then(over, over) : over());   //?EXIT
  looked.clear();                                               //?STAGE
  seen.clear();                                                 //?STAGE
  fresh._nodes = undefined;
  placeLayers();                                                //?LAYER
};

/** What is somewhere else than it was in the last frame goes there. Gives functions that start it. */
export const moves = () => {
  const outers = new Map, list = [...seen].filter(([el]) => el._motion && !el._leaves && looked.get(el.parentNode));
  list.forEach(([el]) => el._gliding?._animation.cancel());
  return list.map(([el, { _at: [x, y], _near: near }]) => {
    const parent = el.parentNode, own = el.getBoundingClientRect(), old = el._gliding;
    if (!outers.has(parent)) outers.set(parent, parent.getBoundingClientRect());
    const [toX, toY] = placeIn(own, outers.get(parent)), by = [x - toX, y - toY];
    el._gliding = undefined;
    return by.some(x => Math.abs(x) > .01) && (near || isNear(own)) && (() => {
      el._gliding = glide(el, by, m => play(el, [{ transform: `translate(${by[0]}px,${by[1]}px)` }, {}], m, { composite: 'add' }), old);
    });
  }).filter(start => start);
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

/** Views with `shared: "name"`: names by element, where they were in the last frame, what has gone since then, and what is new. */
export const shared = { _live: new Map, _was: undefined, _gone: new Map, _new: [] };
/** Called before views are updated. */
export const measureShared = () => {
  if (shared._was) return;
  shared._was = new Map(Array.from(shared._live.keys(), el => [el, el.getBoundingClientRect()]));
  playSoon();
};
/** For a new node; `m` is how it moves. Gives a function for when it is removed or gets another name. */
export const shareView = (el, name, m) => {
  shared._live.set(el, name);
  if (name) shared._new.push([el, name, m]);
  return () => {
    const was = shared._was?.get(el);
    shared._live.delete(el);
    if (name && was) shared._gone.set(name, [el, was]);
  };
};
/** A new view takes the place of one with its name that is gone. Gives `[el, from, motion]` for each. */
export const linkShared = () => {
  const links = shared._new.splice(0).map(([el, name, m]) => {
    const [old, from] = shared._gone.get(name) || [];
    // One that has only got another name isn't new, or gone.
    if (!old || shared._live.has(old) || shared._was.has(el) || !el.isConnected) return;
    shared._gone.delete(name);
    // Neither of the two enters or exits.
    el.getAnimations().forEach(a => a.cancel());
    entering.get(el)?.remove();
    entering.delete(el);
    old._leaves ? old.remove() : old.style.visibility = 'hidden';
    return [el, from, m];
  }).filter(link => link);
  shared._was = undefined;
  shared._gone.clear();
  return links;
};
export const playLink = ([el, from, m]) => {
  const to = el.getBoundingClientRect();
  if (to.width && to.height) play(el, [
    { transformOrigin: '0 0', transform: `translate(${from.x - to.x}px,${from.y - to.y}px) scale(${from.width / to.width},${from.height / to.height})` },
    { transformOrigin: '0 0', transform: 'none' },
  ], m);
};
