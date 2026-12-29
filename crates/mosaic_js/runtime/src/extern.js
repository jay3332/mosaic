// Calls of JavaScript that wasn't generated: what goes there is made for the call, and what comes back is checked and copied.
import { roomIn } from './arrange.js';
import { stop, stopped } from './stop.js';
import { wait } from './task.js';
import { undo, turn } from './tree.js';
import { holds } from './value.js';

/** What a `take…` throws for a value that isn't of the type. */
export const refused = {};
export const refuse = () => { throw refused };
export const takeBool = v => typeof v === 'boolean' ? v : refuse();
export const takeInt = (v, least, greatest) => typeof v === 'number' && v % 1 === 0 && v >= least && v <= greatest ? v + 0 : refuse();
export const takeBig = (v, least, greatest) => typeof v === 'bigint' && v >= least && v <= greatest ? v : refuse();
export const takeNumber = v => typeof v === 'number' ? v : refuse();
export const takeNarrow = v => typeof v === 'number' && Object.is(Math.fround(v), v) ? v : refuse();
export const takeText = v => typeof v === 'string' ? v.toWellFormed() : refuse();
export const takeChar = v => [...takeText(v)].length === 1 ? takeText(v).codePointAt() : refuse();
export const takeBytes = v => new Uint8Array(v instanceof Uint8Array ? v : takeList(v, x => takeInt(x, 0, 255)));
export const takeList = (v, take) => Array.isArray(v) ? Array.from(v, x => take(x)) : refuse();
export const takeTuple = (v, n) => Array.isArray(v) && v.length === n ? v : refuse();
export const takeSet = (v, take) => v instanceof Set ? Array.from(v, x => take(x)) : refuse();
export const takeMap = (v, takeKey, take) => v instanceof Map ? Array.from(v, ([key, x]) => [takeKey(key), take(x)]) : refuse();
export const takeObject = v => v && typeof v === 'object' ? v : refuse();
export const takeCase = (v, names) => names.includes(v) ? names.indexOf(v) : refuse();
export const takeFunction = v => typeof v === 'function' ? v : refuse();
/** `v` if the condition of its refinement type is true. */
export const takeIf = (v, test) => holds(test, v) ? v : refuse();
export const takeThing = v => v === undefined || v === null ? refuse() : v;
/**
 * What is open, the oldest first: `_of` is the foreign value, `_above` are the handles that it needs, and `_below` counts those that need it. The program holds
 * an object around it, and it is closed when that isn't there any more. As it has the objects of what it needs, those are closed later.
 */
export const opened = new Set;
export const isOpen = handle => opened.has(handle._it);
export const shut = it => {
  if (!opened.delete(it)) return;
  unused.unregister(it);
  for (const one of it._above) one._it._below--;
  it._close?.(it._of);
};
export const unused = new FinalizationRegistry(it => { stopped._by || shut(it) });
export const needed = { _above: [] };
/** `take` for the result of a call that was given some handles: the handles in it need these. */
export const needing = (handles, take) => v => {
  needed._above = handles;
  try { return take(v) } finally { needed._above = [] }
};
/** For a type with `close:`. Without `close`, for one whose values only need others. */
export const takeHandle = (v, close) => {
  const above = needed._above, it = { _of: takeThing(v), _close: close, _above: above, _below: 0 }, handle = { _it: it };
  opened.add(it), unused.register(handle, it, it);
  for (const one of above) one._it._below++;
  // While an async call ran, the program has closed what this needs.
  above.every(isOpen) || shut(it);
  return handle;
};
export const giveHandle = handle => isOpen(handle) ? handle._it._of : stop('extern.closed', 'a closed handle was given to a foreign function');
/** For the function that closes a handle: before it, everything is closed that needs the handle, the newest first. */
export const endHandle = handle => {
  const v = giveHandle(handle), { _it: it } = handle, found = new Set([it]);
  if (it._below) for (const other of opened) if (other._above.some(one => found.has(one._it))) found.add(other);
  found.delete(it), [...found].reverse().forEach(shut);
  it._close = undefined, shut(it);
  return v;
};

/** The object for a struct, without the fields that are `none`: in `{ ...defaults, ...options }`, an `undefined` would win. */
export const withoutNone = o => {
  for (const name in o) if (o[name] === undefined) delete o[name];
  return o;
};
/** The arguments up to the last one that isn't `none`, for functions that look at how many they get. */
export const withoutLastNone = (...all) => {
  while (all.length && all.at(-1) === undefined) all.pop();
  return all;
};

/** A value for people. */
export const looks = v => {
  try { return typeof v === 'string' ? JSON.stringify(v) : typeof v === 'function' ? 'a function' : Array.isArray(v) || Object(v) === v && v.constructor === Object ? JSON.stringify(v) : String(v) } catch { return 'an object' }
};
/** Something from outside as a value of a type. */
export const admit = (name, type, v, take) => {
  try { return take(v) } catch (e) {
    if (e !== refused) throw e;
    stop('extern.result', `the foreign function \`${name}\` gave ${looks(v)}, which isn't a \`${type}\``);
  }
};
/** What `Result` gets of an exception. */
export const reason = e => String(e?.message ?? e).toWellFormed();
/**
 * Calls a foreign function. `call` gets `lend`, for the functions among the arguments: they are a part of the turn during the call, and later each call is a turn
 * of its own. Without `take`, the result doesn't matter. `fallible` if an exception is an error of the result.
 */
export const foreign = (name, type, call, take, fallible) => {
  let going = true, v;
  try {
    v = call(lending(name, () => going));
  } catch (e) {
    return failed(name, e, fallible);
  } finally {
    going = false;
  }
  v = take && admit(name, type, v, take);
  return fallible ? { _tag: 0, _0: v } : v;
};
export const failed = (name, e, fallible) => {
  // A function of the program has stopped it.
  if (stopped._by) throw stopped._by;
  return fallible ? { _tag: 1, _0: reason(e) } : stop('extern.failed', `the foreign function \`${name}\` failed: ${reason(e)}`);
};
export const lending = (name, isGoing) => (f, gives) => (...args) =>
  isGoing() ? f(...args) : gives ? stop('extern.callback', `\`${name}\` called a function that gives a result after its own call`) : void turn(f, ...args);
/** The same for an async one. It is started at once, and nobody tells it when the task is cancelled: then its result is dropped, and handles in it are closed. */
export function* foreignLater(name, type, call, take, fallible) {
  let going = true, wanted = true;
  const drop = v => { try { take?.(v) } catch {} }, steps = async () => {
    try { return call(lending(name, () => going)) } finally { going = false }
  };
  const [failure, v] = yield wait(done => {
    steps().then(v => wanted ? done([, v]) : drop(v), e => done([{ _of: e }]));
    return () => { wanted = false };
  });
  if (failure) return failed(name, failure._of, fallible);
  const taken = take && admit(name, type, v, take);
  return fallible ? { _tag: 0, _0: taken } : taken;
}

/**
 * A view that a class from outside shows in `el`. It is made in the first frame, and hears of changes in the frame after them. `give(bits)` has the properties
 * that some bits stand for, and `events` a function for each event. Gives what `o` does when properties have changed.
 */
export const platformView = (o, el, name, Class, give, events) => {
  const box = document.createElement('div'), sizer = document.createElement('i'), line = sizer.appendChild(document.createElement('b'));
  let made, changed = -1, asked = 0, width, height;
  const ask = f => {
    try { return f() } catch (e) { failed(name, e) }
  };
  const measure = () => {
    if (!made.measure) return;
    const { natural, least, height, baseline } = ask(() => made.measure(width)), px = x => Math.max(0, x || 0) + 'px';
    sizer.style.gridTemplate = `${px(height)}/minmax(${px(least)},${px(natural)})`;
    line.style.height = px(baseline ?? height);
  };
  const fit = () => {
    const [w, h] = roomIn(el), isWider = w !== width;
    [width, height] = [w, h];
    box.style.width = w + 'px';
    box.style.height = h + 'px';
    return isWider;
  };
  const run = () => {
    asked = 0;
    if (o._path < 0) return;
    const bits = changed;
    changed = 0;
    if (made) {
      const news = give(bits);
      if (Object.keys(news).length) ask(() => made.update?.(news));
    } else {
      fit();
      made = ask(() => new Class(box, give(-1), (event, ...values) => {
        if (!Object.hasOwn(events, event)) stop('extern.result', `\`${name}\` sent ${looks(event)}, which isn't one of its events`);
        if (o._path >= 0) turn(events[event], ...values);
      }));
      // One of its events can have removed it already.
      if (o._path < 0) return ask(() => made.remove?.());
      new ResizeObserver(() => { if (made && fit()) measure(), fit() }).observe(el);
    }
    measure();
    fit();
  };
  // Without a place of its own, it stands where the content begins. What is behind it has the size of the content, but shows nothing.
  box.style.cssText = 'position:absolute';
  sizer.style.cssText = 'display:grid;visibility:hidden;font-size:0;line-height:0';
  line.style.cssText = 'display:inline-block';
  el.append(box, sizer);
  undo(o, () => {
    cancelAnimationFrame(asked);
    if (made) ask(() => made.remove?.());
    made = undefined;
  });
  const again = bits => {
    changed |= bits;
    asked ||= requestAnimationFrame(run);
  };
  again(-1);
  return again;
};
