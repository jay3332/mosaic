// Instances, marking and turns.
//
// A line that ends in `//?NAME` belongs to the program only when it uses that part; names.js lists the parts. With all lines these files are valid too.
import { stop } from './stop.js';
import { placeNodes } from './block.js';
import { measureShared, playMoves, playShared } from './motion.js';
import { placeLayers } from './layer.js';
import { checkFocus } from './focus.js';
import { cancel, ready, resume } from './task.js';
import { runWatches, runAsyncs } from './watch.js';

/** What a flag on the path to an instance means: views have to be updated, watches looked at, inputs of async computeds looked at. */
export const VIEWS = 1;
export const WATCHES = 2;
export const ASYNCS = 4;
/** The generator puts the sum of those that the program has here. */
export const ALL = 7;

/** An instance, a block instance, a service, or a place where blocks appear. `_v` is the value it was made for. */
export const owner = (up, v) => ({
  _up: up,
  _in: undefined,       // what it owns, in tree order
  _n: undefined,        // its first node
  _e: undefined,        // its last node, when that is another
  _u: undefined,        // brings its views up to date: (changed cells, value) => void
  _v: v,
  _dirty: 0,            // changed cells
  _path: 0,             // flags: something here or below has to be done. -1 when removed
  _scope: up._scope,    //?SCOPE
  _follows: undefined,  //?SCOPE
  _subs: undefined,     //?SCOPE
  _tasks: undefined,    //?TASKS
  _watches: undefined,  //?WATCH
  _asyncs: undefined,   //?ASYNC
  _gone: undefined,     //?GONE
  _parked: undefined,   //?PARK
  _of: undefined,       //?SLOT
  _next: undefined,     //?KEYS
  _was: 0,              //?KEYS
});
/** Makes one that is always there as long as `up` is. */
export const child = (up, v) => adopt(up, owner(up, v));
export const adopt = (up, o) => ((up._in ||= []).push(o), o);

/** What everything belongs to. */
export const top = {
  _in: [],
  _path: 0,
  _dirty: 0,
  _scope: {},           //?SCOPE
};

/** Tells those that follow a service, a context or the surroundings. */
export const notify = (from, bits) => from._subs?.forEach(f => { if (bits & f._mask) mark(f._o, f._bit) });
/** Tells that cells of an instance have changed. */
export const mark = (o, bits) => {
  o._dirty |= bits;
  notify(o, bits);      //?SCOPE
  flag(o, ALL);
};
/** The path to the root is flagged up to the first one that is already. A removed owner has every flag. */
export const flag = (o, what) => {
  for (; o && (o._path & what) !== what; o = o._up) o._path |= what;
};
/** Visits what is flagged, parents first, and takes the flag away. */
export const walk = (o, bit, visit) => {
  if (o._path > 0 && o._path & bit) {
    o._path &= ~bit;
    visit(o);
    // Not `forEach`: what is visited later may be replaced by then.
    for (let i = 0; o._in && i < o._in.length; i++) walk(o._in[i], bit, visit);
  }
};
export const update = o => {
  const d = o._dirty;
  if (d) {
    o._dirty = 0;
    o._u?.(d, o._v);
  }
};
/** Properties of an instance were set by its parent, which is being updated. */
export const changed = (o, bits) => {
  if (bits) {
    o._dirty |= bits;
    notify(o, bits);    //?SCOPE
    flag(o, ALL - VIEWS); //?SETTLE
    update(o);
  }
};

/** Contents last to first and before the thing itself. Leaves nodes alone. */
export const kill = o => {
  o._path = -1;
  if (o._in) for (let i = o._in.length; i--;) kill(o._in[i]);
  if (o._tasks) while (o._tasks.length) cancel(o._tasks.at(-1));        //?TASKS
  if (o._gone) for (let i = o._gone.length; i--;) o._gone[i]();         //?GONE
  if (o._parked) while (o._parked.length) cancel(o._parked.pop());      //?PARK
  o._follows?.forEach(f => f._from._subs.delete(f));                    //?SCOPE
  o._of?._live.delete(o);                                               //?SLOT
};
/** Before the owner is removed, `f` runs: for `disappear`. The one added last runs first. */
export const gone = (o, f) => { (o._gone ||= []).push(f) };

/** The state of the program: how many watches and async computeds were started, whether a turn is running, and turns that have to wait for it to end. */
export const now = {
  _starts: 0,           //?SETTLE
  _busy: 0,
  _later: [],
  _mounts: [],          //?MOUNT
  _first: [],           //?FIRST
  _focus: undefined,    //?FOCUS
};
/** Section 3 of runtime.md. */
export const settle = () => {
  for (let round = 0; top._path || ready.length;) {
    if (round++ === 100) stop('turn.endless: watches keep changing what other watches look at');
    const starts = now._starts;                      //?SETTLE
    while (ready.length) resume(...ready.shift());   //?TASKS
    walk(top, WATCHES, runWatches);                  //?WATCH
    walk(top, ASYNCS, runAsyncs);                    //?ASYNC
    if (starts !== now._starts) continue;            //?SETTLE
    measureShared();                                 //?SHARED
    walk(top, VIEWS, update);
  }
};
/** Runs a turn, now, or after the current one: a view that is removed loses the focus at once, for example, which is an event in the middle of an update. */
export const turn = (cause, ...args) => {
  if (now._busy) return void now._later.push([cause, ...args]);
  // Stays set after an exception, so nothing runs anymore in a program that stopped.
  now._busy = 1;
  const result = cause(...args);
  settle();
  afterLayout();                                     //?AFTER
  now._busy = 0;
  if (now._later.length) turn(...now._later.shift());
  return result;
};
/** What needs the new nodes to be in the page, then `mount`s and `appear`. */
export const afterLayout = () => {
  while (now._mounts.length || now._first.length) {
    now._first.splice(0).forEach(f => f());               //?FIRST
    settle();                                             //?SIZE
    // The order of the document is that of the tree. For the same node the outer component comes first, which was the first to be added.
    now._mounts.splice(0).sort((a, b) => nodeOf(a) === nodeOf(b) ? 0 : nodeOf(a).compareDocumentPosition(nodeOf(b)) & 4 ? -1 : 1)
      .forEach(([o, f]) => o._path < 0 || f());
    settle();
  }
  playShared();                                           //?SHARED
  playMoves();                                            //?PLACES
  placeLayers();                                          //?LAYER
  if (now._focus) {                                       //?FOCUS
    const f = now._focus;                                 //?FOCUS
    now._focus = undefined;                               //?FOCUS
    f();                                                  //?FOCUS
  }                                                       //?FOCUS
  checkFocus();                                           //?FOCUS
};
export const nodeOf = ([o, , node]) => node || o._n;
/** Runs `f` after layout, unless `o` was removed by then: for the `mount` of an instance, before its views are made, and for `appear` of a node. */
export const mount = (o, f, node) => { now._mounts.push([o, f, node]) };

/** Starts the program: `make` makes the root instance. */
export const run = (make, into) => turn(() => {
  const o = make(top);
  placeNodes(o, into, null);
});
