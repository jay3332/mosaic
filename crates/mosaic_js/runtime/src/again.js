// What a page keeps while its program is written: `mosaic run` loads it anew, and the state that still has a place goes on. Only pages of that command have it.
import { top, run, now } from './tree.js';
import { cancel } from './task.js';
import { stopped } from './stop.js';
import { decode } from './json.js';

/** `cells` has the state of the page before, by the path of each instance: a list for each path, since several can have the same. */
export const stateBefore = { _cells: undefined };
export const stateKey = 'mosaic.state';

/** A value as JSON has it. Whatever isn't in JSON is a list that begins with a number. A function has no form outside of its program, and throws. */
export const writeValue = x => {
  if (x === undefined) return [0];
  if (typeof x === 'bigint') return [1, `${x}`];
  if (typeof x === 'number' && (!isFinite(x) || Object.is(x, -0))) return [2, Object.is(x, -0) ? '-0' : `${x}`];
  if (x === null || typeof x !== 'object' && typeof x !== 'function') return x;
  if (Array.isArray(x)) return [3, ...Array.from(x, writeValue)];
  if (x instanceof Map) return [4, ...Array.from(x, writeValue)];
  if (x instanceof Set) return [5, ...Array.from(x, writeValue)];
  if (x instanceof Uint8Array) return [6, ...x];
  if (Object.getPrototypeOf(x) !== Object.prototype) throw TypeError('it belongs to the program');
  return Object.fromEntries(Object.entries(x).filter(([name]) => name !== '_own').map(([name, part]) => [name, writeValue(part)]));
};
export const readValue = x => {
  if (x === null || typeof x !== 'object') return x;
  if (!Array.isArray(x)) return Object.fromEntries(Object.entries(x).map(([name, part]) => [name, readValue(part)]));
  const [kind, ...parts] = x;
  return [() => undefined, () => BigInt(parts[0]), () => Number(parts[0]), () => parts.map(readValue), () => new Map(parts.map(readValue)),
    () => new Set(parts.map(readValue)), () => Uint8Array.from(parts)][kind]();
};

/** Components around an instance with their names, and the keys of the items that they are in: `Main/["a"]/Row`. */
export const statePath = o => {
  const steps = [];
  for (; o && o !== top; o = o._up) {
    if (o._name) steps.push(o._name);
    else if (o._up?._key) steps.push(JSON.stringify([writeValue(o._up._key(o._v))]));
  }
  return steps.reverse().join('/');
};

/** Gives an instance its name, and the state that is there for it. */
export const withName = (o, name, hasState) => {
  o._name = name;
  if (hasState) {
    o._states = [];
    o._before = stateBefore._cells?.[statePath(o)]?.shift();
  }
  return o;
};
/**
 * The first value of a state: the one that it had before, if it has the same name and type, or a new one. `now` reads it later. `shape` is all that the type
 * consists of. If that is another now, `read` takes from the JSON of `text` what still fits, by its names, with the defaults of what is new.
 */
export const keptState = (o, name, type, shape, make, now, text, read) => {
  o._states.push([name, type, shape, now, text]);
  const old = o._before?.[name];
  if (!old || old[0] !== type) return make();
  if (old[1] === shape) return readValue(old[2]);
  const found = old[3] && read && decode(old[3], read);
  return found && !found._tag ? found._0 : make();
};

/** Every instance by its path and its number among those with the same, in the order of the tree. */
export const allInstances = () => {
  const found = new Map, counts = {};
  const look = o => {
    if (o._name) {
      const path = statePath(o), number = counts[path] = (counts[path] ?? -1) + 1;
      found.set(`${number} ${path}`, o);
    }
    o._in?.forEach(look);
  };
  look(top);
  return found;
};
/** Where a node is: the innermost instance around it, the way from there, and what it is, so that another one there isn't taken for it. */
export const placeInPage = (node, all) => {
  let name, from = document;
  for (const [key, o] of all) if (o._n && from.contains(o._n) && o._n.contains(node)) name = key, from = o._n;
  const steps = [];
  for (let at = node; at !== from; at = at.parentNode) steps.push([...at.parentNode.childNodes].indexOf(at));
  return [name, steps.reverse(), node.localName];
};
export const nodeInPlace = ([name, steps, kind], all) => {
  const node = steps.reduce((at, i) => at?.childNodes[i], name === undefined ? document : all.get(name)?._n);
  return node?.localName === kind ? node : undefined;
};

/**
 * Whether a state or a message has what somebody has typed into a field for passwords, also while the field shows it. The storage of a page is no place for
 * that: it stays there if the page never comes back. Something shorter than four characters is in too many other values, so only a text that is no more than
 * that counts.
 */
export const hasPassword = (value, text) => {
  const fields = document.querySelectorAll('input[type=password], input[autocomplete$=-password]'), all = [JSON.stringify(value), text ?? ''];
  return [...fields].some(({ value: word }) => {
    const quoted = JSON.stringify(word), part = word.length < 4 ? quoted : quoted.slice(1, -1);
    return word && all.some(json => json.includes(part));
  });
};

/**
 * Ends all code, as if everything was removed: tasks are cancelled, `disappear` is told, and `defer`s run. So the state has nothing of what was under way. The
 * instances stay, because the state is theirs. Gives why something has stopped here, which keeps no other `defer` from running.
 */
export const endCode = () => {
  const stops = [], note = error => { stops.includes(error) || stops.push(error) };
  let last;
  // A stop is noted where it happens. No code hears of it, so the `defer`s further out run all the same.
  const hears = error => {
    // Something was only tried, and has stopped.
    if (!error && last) stops.splice(stops.indexOf(last), 1);
    last = error;
    if (error) note(error);
  };
  Object.defineProperties(stopped, { _by: { get: () => undefined, set: hears } });
  const attempt = f => {
    last = undefined;
    try { f() } catch (error) { note(error) }
  };
  now._ends = attempt;
  // There are no turns any more.
  now._busy = 1;
  now._clock = undefined;                                                   //?TASKS
  now._timed = false;                                                       //?TIME
  // The services are in front, and are still there for the others.
  for (const one of top._in.slice().reverse()) {
    const all = [], look = o => { o._path = -1, o._in?.slice().reverse().forEach(look), all.push(o) };
    look(one);
    for (const o of all) {
      while (o._tasks?.length) cancel(o._tasks.at(-1));                     //?TASKS
      if (o._gone) for (let i = o._gone.length; i--;) attempt(o._gone[i]);  //?GONE
      while (o._parked?.length) cancel(o._parked.pop());                    //?PARK
    }
  }
  return stops.map(error => error.message);
};

/** Writes down what there is, but no passwords: their states start again. The messages say why code has stopped when it was ended, for the next page. */
export const writeState = messages => {
  const cells = {}, all = allInstances();
  for (const o of all.values()) if (o._states?.length) {
    const own = {};
    for (const [name, type, shape, now, text] of o._states) try {
      const cell = [type, shape, writeValue(now()), text?.()];
      if (!hasPassword(cell[2], cell[3])) own[name] = cell;
    } catch { /* It starts again. */ }
    (cells[statePath(o)] ||= []).push(own);
  }
  const stops = messages.map(why => hasPassword(why) ? 'a `defer` or `disappear` has stopped, and its message has what stands in a field for passwords' : why);
  const scrolled = [...document.querySelectorAll('*')].filter(node => node.scrollTop || node.scrollLeft)
    .map(node => [placeInPage(node, all), node.scrollLeft, node.scrollTop]);
  const node = document.activeElement;
  let caret;
  try { caret = [node.selectionStart, node.selectionEnd] } catch { /* Not every field has one. */ }
  const focus = node && node !== document.body && [placeInPage(node, all), caret];
  // A browser has room for some megabytes. If that isn't enough, what is large starts again.
  for (const limit of [Infinity, 1e5, 1e3]) try {
    const fits = ([, cell]) => limit === Infinity || JSON.stringify(cell).length < limit;
    for (const path in cells) cells[path] = cells[path].map(own => Object.fromEntries(Object.entries(own).filter(fits)));
    return sessionStorage.setItem(stateKey, JSON.stringify({ cells, scrolled, focus, stops }));
  } catch { /* Once more, with less. */ }
};

/** Instead of `run`. */
export const runAgain = (make, into) => {
  let old;
  try {
    old = JSON.parse(sessionStorage.getItem(stateKey));
    sessionStorage.removeItem(stateKey);
  } catch { /* There is no storage, or somebody else has written there. */ }
  addEventListener('mosaic:leave', () => writeState(endCode()));
  old?.stops?.forEach(why => console.error('When the page before the change ended:', why));
  stateBefore._cells = old?.cells;
  try {
    run(make, into);
  } catch (error) {
    // What the changed program can't go on with may be the state. It is gone from the storage now.
    if (old && stopped._by) return location.reload();
    throw error;
  }
  stateBefore._cells = undefined;
  if (!old) return;
  const all = allInstances();
  for (const [place, x, y] of old.scrolled) nodeInPlace(place, all)?.scrollTo({ left: x, top: y, behavior: 'instant' });
  const node = old.focus && nodeInPlace(old.focus[0], all);
  if (node && node !== document.activeElement) {
    node.focus({ preventScroll: true });
    if (old.focus[1]?.[0] != null) try { node.setSelectionRange(...old.focus[1]) } catch { /* It has none any more. */ }
  }
};
