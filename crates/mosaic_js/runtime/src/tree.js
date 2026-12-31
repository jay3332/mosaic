// Instances, marking and turns.
//
// A line that ends in `//?NAME` belongs to the program only when it uses that part; names.js lists the parts. With all lines these files are valid too.
import { stop } from './stop.js';
import { placeNodes } from './block.js';
import { measureShared, freshNodes, playNow } from './motion.js';
import { layers } from './layer.js';
import { checkFocus, checkKeys } from './focus.js';
import { sayChosen } from './field.js';
import { checkPresses } from './event.js';
import { carrying, checkCarry } from './carry.js';
import { cancel, letGo, ready, resume } from './task.js';
import { runWatches, runAsyncs, isLate, startLate } from './watch.js';
import { sayTitle, titles } from './service.js';
import { partsFailed } from './part.js';

/** What a flag on the path to an instance means: views have to be updated, watches looked at, inputs of async computeds looked at. */
export const VIEWS = 1;
export const WATCHES = 2;
export const ASYNCS = 4;
/** The generator puts the sum of those that the program has here. */
export const ALL = 7;
/** Together with VIEWS: something inside of the instance has to be updated, and not only the instance itself. */
export const BELOW = 8;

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
  _undo: undefined,     //?UNDO
  _parked: undefined,   //?PARK
  _memos: undefined,    //?MEMO
  _of: undefined,       //?SLOT
  _next: undefined,     //?KEYS
  _was: 0,              //?KEYS
  _id: undefined,       //?EXIT
  _born: now._pass,     //?ORDER
});
/** Makes one that is always there as long as `up` is. */
export const child = (up, v) => adopt(up, owner(up, v));
export const adopt = (up, o) => ((up._in ||= []).push(o), o);

/** What everything belongs to. */
export const top = {
  _root: undefined,     // the instance of the component that everything else is in
  _in: [],
  _path: 0,
  _dirty: 0,
  _scope: {},           //?SCOPE
  _made: {},            //?SCOPE
  _services: 0,         //?SCOPE
};

/** Tells those that follow a service, a context or the surroundings. */
export const notify = (from, bits) => from._subs?.forEach(f => { if (bits & f._mask) mark(f._o, f._bit) });
/** Tells that cells of an instance have changed. */
export const mark = (o, bits) => {
  o._dirty |= bits;
  titles._look = true;   //?TITLE
  carrying._stale = true;   //?CARRY
  notify(o, bits);      //?SCOPE
  if (now._at && !isAhead(o)) return void now._late.push(o);   //?ORDER
  flag(o, ALL);
};
/** The path to the root is flagged up to the first one that is already. A removed owner has every flag. */
export const flag = (o, what) => {
  for (; o && (o._path & what) !== what; o = o._up) {
    o._path |= what;
    if (what & VIEWS) what |= BELOW;                  //?ORDER
  }
};
/** Visits what is flagged, parents first, and takes the flag away. */
export const walk = (o, bit, visit) => {
  if (o._path > 0 && o._path & bit) {
    o._path &= ~bit;
    visit(o);
    // Not `forEach`: what is visited later may be replaced by then.
    for (let i = 0; o._in && i < o._in.length; i++) {
      const services = o._services;                            //?SCOPE
      walk(o._in[i], bit, visit);
      // A service that was made meanwhile stands before everything but other services. What was just visited has moved on, and isn't visited again.
      if (i >= services) i += o._services - services;          //?SCOPE
    }
    // An update flags what is below, and with that `o` again. A `watch` can flag what comes before.
    if (bit & VIEWS) o._path &= ~(VIEWS | BELOW);              //?ORDER
  }
};
export const update = o => {
  const d = o._dirty, outer = now._inner;
  now._inner = o;                                     //?ORDER
  if (d) {
    o._dirty = 0;
    o._memos?.forEach(m => { if (d & m._bits) m._ok = false });   //?MEMO
    o._u?.(d, o._v);
  }
  o._path &= ~BELOW;                                  //?ORDER
  now._inner = outer;                                 //?ORDER
};
/**
 * Brings up to date what comes before `x` in the instance that is being updated, because `x` is about to be updated, or to make or remove something.
 * `d` is -1 while `x` is new.
 */
export const upTo = (x, d) => {
  if (d !== -1 && now._inner?._path & BELOW) updateBefore(x);
  now._at &&= x;
};
/** Whether an update of the views that has come to `now._at` will come to `o`. If not, `o` is updated in the next round. */
export const isAhead = o => {
  const passed = [];
  for (let x = now._at; x; x = x._up) passed.push(x);
  let up = o, last, i;
  for (; (i = passed.indexOf(up)) < 0; up = up._up) {
    if (up._born === now._pass) return false;
    last = up;
  }
  return !!last && (!i || up._in.indexOf(last) > up._in.indexOf(passed[i - 1]));
};
export const updateBefore = x => {
  if (x === now._inner) return;
  updateBefore(x._up);
  for (const o of x._up._in) {
    if (o === x) break;
    walk(o, VIEWS, update);
  }
};
/** A `computed` that is worth remembering: gives a function for its value, which runs `f` again after one of the cells `bits` has changed. */
export const memo = (o, bits, f) => {
  const m = { _bits: bits, _ok: false, _v: undefined };
  (o._memos ||= []).push(m);
  return () => {
    // While the cells are marked, they may change again.
    if (!m._ok || o._dirty & bits) {
      m._v = f();
      m._ok = !(o._dirty & bits);
    }
    return m._v;
  };
};
/**
 * A `let` in views that nobody may need, and that could stop the program: gives a function for its value, which runs `f` when somebody asks for the first time,
 * and again after it was called with `true`.
 */
export const whenAsked = f => {
  let v, ok = false;
  return isOld => {
    if (isOld) ok = false;
    else if (!ok) v = f(), ok = true;
    return v;
  };
};
/** Properties of an instance were set by its parent, which is being updated. */
export const changed = (o, bits) => {
  if (bits) {
    o._dirty |= bits;
    notify(o, bits);    //?SCOPE
    flag(o, ALL - VIEWS); //?SETTLE
    upTo(o);            //?ORDER
    o._path |= VIEWS;   //?ORDER
    return walk(o, VIEWS, update);   //?ORDER
    update(o);
  }
};

/** Sends an event of a component to whoever uses it. One that was removed is not heard anymore. */
export const emit = (o, f, ...args) => o._path < 0 || f?.(...args);

/** Contents last to first and before the thing itself. Leaves nodes alone. No code of the program runs here: that is for `endRemoved`. */
export const kill = o => {
  o._path = -1;
  if (o._in) for (let i = o._in.length; i--;) kill(o._in[i]);
  if (o._tasks?.length || o._gone || o._parked) now._ended.push(o);     //?ENDS
  if (o._undo) for (let i = o._undo.length; i--;) o._undo[i]();         //?UNDO
  o._follows?.forEach(f => f._from._subs.delete(f));                    //?SCOPE
  o._sizes?.forEach(check => now._sizes.delete(check));                 //?FIRST
  o._of?._live.delete(o);                                               //?FRESH
};
/** Runs what the program does when something is removed: when the views are up to date, in the order in which it was removed. */
export const endRemoved = () => {
  for (let o; o = now._ended.shift();) {
    if (o._tasks) while (o._tasks.length) cancel(o._tasks.at(-1));      //?TASKS
    if (o._gone) for (let i = o._gone.length; i--;) o._gone[i]();       //?GONE
    if (o._parked) while (o._parked.length) cancel(o._parked.pop());    //?PARK
  }
};
/** After the owner was removed, `f` runs: for `disappear`. The one added last runs first. */
export const gone = (o, f) => { (o._gone ||= []).push(f) };
/** `f` runs at once when the owner is removed. It takes back what this runtime has done, and runs no code of the program. */
export const undo = (o, f) => { (o._undo ||= []).push(f) };

/**
 * The state of the program: how many watches and async computeds were started, whether a turn is running, and turns that have to wait for it to end. `_ended` was
 * removed, and its code hasn't run yet. `_off` is what this round has put off, `_isLate` says that nothing else is left, and `_force` is the one that starts all the
 * same. `_inner` is
 * what is being updated, `_at` how far an update of the views has come, `_pass` its number, and `_late` what has changed behind it. `_sizes` are the checks of
 * all that hears of its size, and `_turn` is the number of the turn for them.
 */
export const now = {
  _starts: 0,           //?SETTLE
  _off: [],             //?OFF
  _isNone: false,       //?OFF
  _isLate: false,       //?OFF
  _force: undefined,    //?OFF
  _busy: 0,
  _later: [],
  _ended: [],           //?ENDS
  _mounts: [],          //?MOUNT
  _first: [],           //?AFTER
  _sizes: new Set,      //?FIRST
  _turn: 0,             //?FIRST
  _inner: undefined,    //?ORDER
  _at: undefined,       //?ORDER
  _pass: 0,             //?ORDER
  _late: [],            //?ORDER
  _focus: undefined,    //?FOCUS
  _auto: undefined,     //?FOCUS
  _clock: undefined,    //?TASKS
  _freed: 0,            //?UNTIL
  _isTest: false,       //?TESTED
  _time: -Infinity,     //?TIME
  _timed: false,        //?TIME
  _ends: undefined,     //?AGAIN
  _along: false,        //?ALONG
};
export const endless = () => stop('turn.endless', 'changes cause each other without an end');
/** Section 3 of runtime.md. When nothing but events changes cells, one look at the views is enough. */
export const settle = () => {
  now._freed = 0;                                     //?UNTIL
  for (let round = 0; top._path || ready.length       //?LOOP
    || now._ended.length                              //?ENDS
    || letGo()                                        //?UNTIL
    || isLate()                                       //?OFF
  ;) {                                                //?LOOP
    if (round++ === 100) endless();                             //?LOOP
    startLate();                                      //?OFF
    const starts = now._starts;                       //?SETTLE
    endRemoved();                                     //?ENDS
    while (ready.length) resume(...ready.shift());    //?TASKS
    while (letGo()) while (ready.length) resume(...ready.shift());   //?UNTIL
    walk(top, WATCHES, runWatches);                   //?WATCH
    walk(top, ASYNCS, runAsyncs);                     //?ASYNC
    if (starts !== now._starts) continue;             //?SETTLE
    measureShared();                                  //?SHARED
    now._pass++;                                      //?ORDER
    now._at = top;                                    //?ORDER
    walk(top, VIEWS, update);
    now._at = undefined;                              //?ORDER
    now._late.splice(0).forEach(o => flag(o, ALL));   //?ORDER
  }                                                   //?LOOP
};
/** Runs a turn, now, or after the current one: a view that is removed loses the focus at once, for example, which is an event in the middle of an update. */
export const turn = (cause, ...args) => {
  if (now._busy) return void now._later.push([cause, ...args]);
  // Stays set after an exception, so nothing runs anymore in a program that stopped.
  now._busy = 1;
  now._clock = undefined;                            //?TASKS
  now._timed = false;                                //?TIME
  now._turn++;                                       //?FIRST
  try {                                              //?GUEST
  const result = cause(...args);
  settle();
  afterLayout();                                     //?AFTER
  sayTitle();                                        //?TITLE
  now._busy = 0;
  if (now._later.length
    && !now._along                                   //?ALONG
  ) turn(...now._later.shift());
  return result;
  } catch (e) { partsFailed(e) }                     //?GUEST
};
/** A turn from inside of a `ResizeObserver`: what it shows is painted right after it. */
export const turnInFrame = (cause, ...args) => {
  turn(cause, ...args);
  playNow();                                         //?SHOW
};
/**
 * What needs the new nodes to be in the page, by rank: 0 changes how they are laid out, 1 is `self.width` and `self.height`, 2 is `resize`. Then `mount`s and
 * `appear`. The browser tells what was there before of its new size when it paints. That is too late if something is mounted, so all are asked before.
 */
export const afterLayout = () => {
  let ask = true;                                         //?FIRST
  for (let round = 0; now._first.length
    || now._mounts.length                                 //?MOUNT
  ;) {
    if (round++ === 100) endless();
    const all = ask && now._mounts?.length ? now._sizes : [];                    //?FIRST
    if (now._first.length || all.size) {                  //?FIRST
      const list = [...new Set([...now._first.splice(0), ...all])].sort((a, b) => a[0] - b[0] || a[0] && inOrder(a[2], b[2]));   //?FIRST
      ask = list.filter(([, f]) => f()).length > 0;       //?FIRST
      settle();                                           //?FIRST
      continue;                                           //?FIRST
    }                                                     //?FIRST
    ask = true;                                           //?FIRST
    // Nodes that aren't in the page have no order.
    const list = now._mounts.splice(0).filter(m => m[0]._path >= 0), act = m => m[0]._path < 0 || m[1]();   //?MOUNT
    // Services have no node. They come first.
    list.filter(m => !nodeOf(m)).forEach(act);            //?MOUNT
    // For the same node the outer component comes first, which was the first to be added.
    list.filter(nodeOf).sort((a, b) => inOrder(nodeOf(a), nodeOf(b))).forEach(act);   //?MOUNT
    settle();                                             //?MOUNT
  }
  if (layers.length) freshNodes();                        //?LAYER
  // A key goes on to the views around this one first.
  if (now._along) return;                                 //?ALONG
  if (now._focus || now._auto) {                          //?FOCUS
    const { _focus: f, _auto: auto } = now;               //?FOCUS
    now._focus = now._auto = undefined;                   //?FOCUS
    // What the program asks for counts, unless there is no such view.
    f?.() || auto?.();                                    //?FOCUS
  }                                                       //?FOCUS
  checkFocus();                                           //?FOCUS
  sayChosen();                                            //?CHOSEN
  checkKeys();                                            //?RELEASE
  checkPresses();                                         //?LOST
  checkCarry();                                           //?CARRY
};
export const nodeOf = ([o, , node]) => node || o._n;
/** For sorting nodes. The order of the document is that of the tree. */
export const inOrder = (a, b) => a === b ? 0 : a.compareDocumentPosition(b) & 4 ? -1 : 1;
/** Runs `f` after layout, unless `o` was removed by then: for `mount`, to be called before the instance makes its views, and for `appear` of a node. */
export const mount = (o, f, node) => { now._mounts.push([o, f, node]) };

/** Starts the program: `make` makes the root instance. */
export const run = (make, into) => turn(() => {
  const o = top._root = make(top);
  freshNodes().add(into);                                 //?ENTER
  placeNodes(o, into, null);
});
