// Enter and exit transitions, moving among siblings, shared views, springs. Changes of size and look are CSS transitions.
//
// A motion is `{ _ease, _ms, _wait, _spring }`: a CSS easing, times in ms, and `[stiffness, damping, mass]` for springs.
// A transition is `{ _look, _motion, _collapse }`: CSS properties where it starts or ends. One of `exit` that also runs together with its surroundings has the
// attribute `data-leave`, and `_alone` in `_exit` if the program has computed that it doesn't now; `enter` that does so, or that repeats, is an animation of the style sheet.
//
// All of these go from what the last frame showed to what the next one will, however many turns there are in between. So places are read once, before the
// first change since the last frame, when nothing has to be laid out for it, and everything starts once, in `playNow`, after the layout of the next frame and
// before it is painted.
import { unit } from './color.js';
import { isMirrored } from './event.js';
import { lastOf, parentOf, adopting } from './block.js';
import { layers, placeLayers } from './layer.js';
import { stopped } from './stop.js';

export const elementsOf = b => {
  const list = [];
  for (let n = b._n; n; n = n === lastOf(b) ? null : n.nextSibling) if (n.nodeType === 1) list.push(n);
  return list;
};
export const lessMotion = () => matchMedia('(prefers-reduced-motion:reduce)').matches;
/** Starts an animation between two looks. With reduced motion only the opacity changes, and all else is at the end at once. */
export const play = (el, from, to, m, options) => {
  const less = lessMotion(), own = less && getComputedStyle(el).opacity, still = less && (from.opacity ?? own) == (to.opacity ?? own);
  return el.animate([less ? { ...to, opacity: from.opacity } : from, to], { easing: m._ease, duration: still ? 0 : m._ms, delay: m._wait, ...options });
};

/** Which part of `Motions` moves something of CSS. */
export const partIn = name => /color|background|shadow/i.test(name) ? 2 : /opacity|filter/i.test(name) ? 3 : /^(translate|transform|scale|rotate)$/.test(name) ? 0 : 1;
/** The same with an animation for each part that has a motion of its own. */
export const playParts = (el, from, to, m, options) => {
  if (m._parts) return playEach(el, from, to, m, options);      //?MOTIONS
  return [play(el, from, to, m, options)];
};
/** For one that has `_parts`. */
export const playEach = (el, from, to, m, options) => {
  const only = (look, i) => Object.fromEntries(Object.entries(look).filter(([name]) => partIn(name) === i));
  return m._parts.map((part, i) => [only(from, i), only(to, i), part]).filter(([a, b]) => Object.keys({ ...a, ...b })[0]).map(([a, b, part]) => play(el, a, b, part, options));
};

/** What a view looks like when it takes no space along the direction in which its parent places it, including the space before it. */
export const collapsed = el => {
  const parent = getComputedStyle(el.parentNode), row = parent.display === 'flex' && !parent.flexDirection.indexOf('row'), side = row ? 'Inline' : 'Block';
  return {
    [row ? 'width' : 'height']: 0,
    [`min${side}Size`]: 0,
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
  if (size) return { opacity, transform, width, height, minWidth: '0px', minHeight: '0px', overflow: 'clip' }; //?COLLAPSE
  return { opacity, transform };
};
export const lookOf = (el, t) => {
  if (t._collapse) return { ...t._look, ...collapsed(el) };     //?COLLAPSE
  return t._look;
};

/** `_nodes`: what was added since the last frame, or `undefined` when nothing waits for the next one. */
export const fresh = { _nodes: undefined, _frame: undefined };
/**
 * Makes `playNow` run before the next frame is painted, and gives `_nodes`. A `ResizeObserver` is told about what it begins to watch after the next layout, also
 * when a frame is being made already, which would be too late for `requestAnimationFrame`. There is one that stays: they are called in the order in which they were
 * made, and those of lists come after this one.
 */
export const freshNodes = () => {
  if (!fresh._nodes) fresh._nodes = new WeakSet, (fresh._frame ||= new ResizeObserver(playNow)).observe(document.documentElement);
  return fresh._nodes;
};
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
  elementsOf(b).forEach((el, i) => {
    nodes.add(el);
    if (el._motion || el._exit || el._goes) addStage(parent);   //?STAGE
    if (el._enter && !late && !document.hidden) entering.set(el, from?.[i]);
    else from?.[i]?.remove();
  });
};

/**
 * Elements in which there are views with `exit` or `animate`. They get `position: relative`: views that go away are placed in them, and in Chromium the cost of
 * beginning to move one view otherwise grows with the length of the list. The number is 1 when they were looked at since the last frame,
 * 2 when something in them has changed too, or else 0.
 */
export const stages = new Map;
export const addStage = parent => {
  if (stages.has(parent)) return;
  stages.set(parent, 0);
  if (getComputedStyle(parent).position === 'static') parent.style.position = 'relative';
};
/** For an `exit` with conditions around it. `work` gives `null` if none of them holds, and then what the component itself says counts. */
export const goesBy = (el, work) => {
  const { _goes: inner, _exit: own } = el;
  el._goes = () => {
    const t = work();
    if (t !== null) return void (el._exit = t);
    el._exit = own, inner?.();
  };
};
/** Works out `_exit` once more. If the code stops, because what was around the view no longer holds, the one from before stays. */
export const goesAgain = el => {
  try { el._goes?.() } catch (error) {
    if (error !== stopped._by) throw error;
    stopped._by = undefined;
  }
};
/** `_goes` works out `_exit` where it isn't always the same. Whoever leaves does so once more, with the states as they are then. */
export const lastExit = b => elementsOf(b).forEach(el => {
  goesAgain(el);
  el.querySelectorAll('[data-leave]').forEach(goesAgain);   //?DEEP
});
/** What was seen there: for each of these views its place, whether that is near what is visible, and for `exit` its box. */
export const seen = new Map;
/** From the top start corner of the parent. */
export const placeIn = (own, outer, parent) => [isMirrored(parent) ? own.right - outer.right : own.x - outer.x, own.y - outer.y];
export const lookAt = (state, parent) => {
  if (state) return;
  if (!parent.isConnected) return void stages.delete(parent);
  stages.set(parent, 1);
  let outer;
  for (const el of parent.children) {
    let goes = el._goes || el._exit && !el._exit._collapse;     //?EXIT
    goes ||= el.querySelector('[data-leave]') && !el._exit;     //?DEEP
    if (el._leaves || fresh._nodes?.has(el) || !(el._motion || el._exit
      || goes                                                   //?EXIT
    )) continue;
    outer ||= parent.getBoundingClientRect();
    const own = el.getBoundingClientRect(), at = { _at: placeIn(own, outer, parent), _near: isNear(own), _box: undefined };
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
  if (!r._looked) r._looked = true, [...parent.children].some(el => el._motion || el._exit || el._goes) && addStage(parent);
  if (!stages.get(parent)) {
    if (parent.querySelector('[data-leave]')) addStage(parent);   //?DEEP
    if (!stages.has(parent) || fresh._nodes && isFresh(parent)) return;
    if (seen.size) stages.forEach(lookAt);
    lookAt(stages.get(parent), parent);
  }
  stages.set(parent, 2);
  freshNodes();
};

/** Views that are about to go away: each with the views in it whose `exit` runs, and what happens when that is over. */
export const leaving = [];
/** Keeps the nodes of a block with `exit`, and removes them after that. False when it has none. */
export const leave = b => {
  // With holes, so that each has the number that it has in the block.
  const last = lastOf(b), list = elementsOf(b).map(el => {
    // Nothing beside a layer has to know where it was.
    let at, nodes = el._layer && el._exit && el.isConnected && !document.hidden && !(fresh._nodes && isFresh(el)) ? [el] : [];
    at = seen.get(el), nodes = at?._box || at && el._exit?._collapse ? [el      //?STAGE
      , ...[...el.querySelectorAll('[data-leave]')].filter(n => !n._exit?._alone)   //?DEEP
    ].filter(n => n._exit && !n._leaves) : [];                                  //?STAGE
    if (!nodes[0]) return;
    leaving.push([el, nodes, () => {
      if (b._up._leaving.get(b._id) === list) b._up._leaving.delete(b._id);
      el.remove();
    }]);
    el.inert = el._leaves = true;
    freshNodes();
    // It keeps its place among the others if it collapses, or else its place on the screen.
    if (el._exit?._collapse) el.style.flexShrink = 0;           //?COLLAPSE
    if (!el._exit?._collapse && !el._layer) {                   //?STAGE
      el.classList.add('leaves');                               //?STAGE
      for (const name in at._box) el.style.setProperty(name, at._box[name], 'important'); //?STAGE
    }                                                           //?STAGE
    el.querySelectorAll('[popover]:popover-open').forEach(layer => nodes.includes(layer) || layer.hidePopover());   //?LAYER
    return el;
  });
  if (!list.find(el => el)) return false;
  (b._up._leaving ||= new Map).set(b._id, list);
  for (let n = b._n, next; n; n = next) {
    next = n === last ? null : n.nextSibling;
    if (!list.includes(n)) n.remove();
  }
  return true;
};

/** Starts everything that goes on since the last frame, once the page is laid out. First all that has to be known is read. */
export const playNow = () => {
  if (!fresh._nodes) return;
  fresh._nodes = undefined;
  fresh._frame.unobserve(document.documentElement);
  const links = linkShared();                                   //?SHARED
  const comes = [];
  entering.forEach((old, el) => {
    if (!el.isConnected) return;
    const t = el._enter, look = old?.isConnected && lookNow(old, t._collapse || old._exit?._collapse);
    let end = {};
    if (t._collapse || look?.height) end = lookNow(el, true);   //?COLLAPSE
    // One that was going away disappears, and the new one goes on from there.
    if (look || isNear(el.getBoundingClientRect(), t._collapse)) comes.push([el, look || lookOf(el, t), end, t._motion, { fill: 'backwards' }]);
  });
  const goes = leaving.splice(0).map(([el, nodes, over]) => {   //?EXIT
    const size = el._exit?._collapse;                           //?EXIT
    return [el, over, !el.isConnected || size && !isNear(el.getBoundingClientRect(), size) ? [] : nodes.map(n => {   //?EXIT
      const whole = n === el && size;                           //?EXIT
      return [n, lookNow(n, whole), whole ? lookOf(n, n._exit) : n._exit._look, n._exit._motion, { fill: 'forwards' }];   //?EXIT
    })];                                                        //?EXIT
  });                                                           //?EXIT
  // One that came and went again leaves the old one alone.
  entering.forEach((old, el) => el.isConnected && old?.remove());
  entering.clear();
  comes.forEach(args => playParts(...args));
  // Where things are now, when those that come have no size yet.
  const starts = moves();                                       //?PLACES
  links.forEach(playLink);                                      //?SHARED
  starts.forEach(start => start());                             //?PLACES
  goes.forEach(([el, over, plays]) => {                         //?EXIT
    if (!plays[0] || !el.isConnected) return over();            //?EXIT
    // Tests don't wait for the promise.                        //?EXIT
    el._over = over;                                            //?EXIT
    Promise.all(plays.flatMap(args => playParts(...args)).map(a => a.finished)).then(over, over);   //?EXIT
  });                                                           //?EXIT
  stages.forEach((_, parent) => stages.set(parent, 0));         //?STAGE
  seen.clear();                                                 //?STAGE
  placeLayers();                                                //?LAYER
};

/** What is somewhere else than it was in the last frame goes there. Gives functions that start it. */
export const moves = () => {
  const list = [...seen].filter(([el]) => el._motion && !el._leaves && stages.get(el.parentNode) > 1);
  list.forEach(([el]) => el._gliding && el._gliding._animation.cancel());
  return list.map(([el, was]) => {
    const own = el.getBoundingClientRect(), way = was._near || isNear(own) ? placeIn(own, el.parentNode.getBoundingClientRect(), el.parentNode).map((x, i) => x - was._at[i]) : [],
      goes = way.some(x => Math.abs(x) > .01) && !lessMotion();
    return () => {
      el._gliding = goes && goOn(play(el, { transform: `translate(${-way[0]}px,${-way[1]}px)` }, {}, el._motion, { composite: 'add' }), el._motion, way, el._gliding);
    };
  });
};
/** What is known about a movement that has just started. When it takes the place of `old`, a spring goes on with the speed that it has. */
export const goOn = (animation, m, way, old) => {
  let f;
  f = m._spring && spring(m._spring, speedAlong(old, way));             //?SPRING
  if (f && old) {                                                       //?SPRING
    const to = easingOf(f);                                             //?SPRING
    animation.effect.updateTiming({ easing: to._ease, duration: to._ms });  //?SPRING
  }                                                                     //?SPRING
  return { _animation: animation, _way: way, _f: f, _start: (animation.startTime ?? document.timeline.currentTime) + m._wait };
};
/** The speed that a movement has now, if there is one, as a part of `way` per second. */
export const speedAlong = (old, way) => {
  const t = (document.timeline.currentTime - old?._start) / 1000, along = v => v.reduce((sum, x, i) => sum + x * way[i], 0);
  return old?._f && t > 0 && old._way.length === way.length && (old._f(t + .001) - old._f(t - .001)) * 500 * along(old._way) / (along(way) || Infinity) || 0;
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
/** The motion of a part: 0 place, 1 size, 2 color, 3 opacity. A `Motion` is that of each. */
export const partOf = (m, part) => m?._tag >= 0 ? m : m && [m.$place, m.$size, m.$color, m.$opacity][part] || m?.$all;
/** Turns a `Motion`, or a part of `Motions`, that the program computed into the form above. One that makes no sense is `.instant`. */
export const motionOf = (given, part) => {
  const m = partOf(given, part) || { _tag: 0 };
  if (m._tag === 3) return { _ease: m._0 > 0 ? `steps(${m._0})` : 'linear', _ms: m._0 > 0 && m._1 > 0 && m._1 < Infinity ? m._1 : 0, _wait: Math.max(m._2, 0) || 0, _spring: undefined };
  const values = [m._0, m._1, m._2], wait = Math.max(m._tag === 2 ? m._3 : m._5, 0) || 0, usable = x => x > 0 && x < Infinity;
  if (m._tag === 2 && values.every(usable)) return { ...easingOf(spring(values, 0)), _wait: wait, _spring: values };
  return m._tag === 1 && usable(m._0) && [m._1, m._2, m._3, m._4].every(x => x * 0 === 0)
    ? { _ease: `cubic-bezier(${unit(m._1)},${m._2},${unit(m._3)},${m._4})`, _ms: m._0, _wait: wait, _spring: undefined }
    : { _ease: 'linear', _ms: 0, _wait: wait, _spring: undefined };
};
/** The same for `animate`: that of the place, with those of all parts as `_parts`. `usual` is for the parts without any, and `wait` is added. */
export const motionsOf = (given, usual, wait = 0) => {
  if (!given || given._tag >= 0) {
    const m = given || !usual ? motionOf(given) : usual;
    return { ...m, _wait: m._wait + wait };
  }
  const parts = [0, 1, 2, 3].map(i => {
    const m = usual && !partOf(given, i) ? usual : motionOf(given, i);
    return { ...m, _wait: m._wait + wait };
  });
  return { ...parts[0], _parts: parts };
};
/** Turns a `Transition` that the program computed into the form above. `usual` is the theme's motion. A view with one has its opacity as `--fade`. */
export const transitionOf = (t, usual) => {
  const way = by => `calc(${by.$length}px + ${by.$part * 100}%)`;
  return {
    _look: { ...t.$opacity !== 1 && { opacity: t.$opacity && `calc(var(--fade,1)*${t.$opacity})` }, transform: `translate(calc(${way(t.$offset_x)}*var(--dir,1)),${way(t.$offset_y)}) scale(${t.$scale}) rotate(calc(var(--flip,1)*${t.$rotate}deg))` },
    _motion: motionsOf(t.$motion, usual, t.$delay),
    _collapse: t.$collapse,
    _alone: !t.$with_parent,                                    //?DEEP
  };
};

/** For `transitionrun` on the document: a CSS transition of a view with a spring that starts while another is running goes on with its speed. */
export const onTransition = e => {
  const el = e.target, m = el._motion?._parts?.[partIn(e.propertyName)] || el._motion;
  if (!m?._spring) return;
  const animation = el.getAnimations().find(a => a.transitionProperty === e.propertyName), runs = el._runs ||= {};
  if (!animation) return;
  const name = e.propertyName.replace(/-(.)/g, (_, c) => c.toUpperCase()),
    texts = animation.effect.getKeyframes().map(k => k[name]),
    [from, to] = texts.map(text => (text.match(/-?[\d.]+(e-?\d+)?/g) || []).map(Number)),
    // From a length to a part of its own size, the numbers don't say how far it is, so it starts without a speed.
    way = texts[0].includes('%') === texts[1].includes('%') ? to.map((x, i) => x - from[i]) : [];
  runs[name] = goOn(animation, m, way, runs[name]);
};

/** Views with `shared: "name"`: names by element, where they were in the last frame, what has gone since then, and what is new. */
export const shared = { _live: new Map, _was: undefined, _gone: new Map, _new: [] };
/** Called before views are updated. */
export const measureShared = () => {
  if (shared._was) return;
  shared._was = new Map(Array.from(shared._live.keys(), el => [el, el.getBoundingClientRect()]));
  freshNodes();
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
  if (to.width && to.height) play(el,
    { transformOrigin: '0 0', transform: `translate(${from.x - to.x}px,${from.y - to.y}px) scale(${from.width / to.width},${from.height / to.height})` },
    { transformOrigin: '0 0', transform: 'none' },
    m);
};
