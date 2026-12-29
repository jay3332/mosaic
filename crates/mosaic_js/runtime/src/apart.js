// Works in the background that run in workers, and what runs there. README.md, "Workers", says how the two scripts belong together.
import { stopped } from './stop.js';
import { clock, wait } from './task.js';
import { share } from './value.js';

/** Where the script for workers is, with a number for what is in it. The generator puts it here. */
export const WORKS_AT = '';
/**
 * `_all`: the workers, `_waiting`: works that wait for one, `_off`: there can't be any, `_ids`: a number for each long list that was sent, `_gone`: hears of
 * lists that nobody has any more.
 */
export const crew = { _all: [], _waiting: [], _off: false, _ids: new WeakMap, _last: 0, _gone: undefined };

/**
 * `in_background` for a work that reaches nothing of the page: steps that give what `f(...args)` gives. `n` is its number in the other script. `nests` if there
 * can be collections in collections among the values. Where no worker can do it, it runs here. So does a work that stops, once more, and then it stops
 * with the same words and at the same place as all code.
 */
export function* workApart(n, f, args, nests) {
  args.forEach(share);
  const lists = [], short = args.map((x, i) => takeLong(x, nests, lists, [i]));
  const found = yield wait(done => {
    const job = { _n: n, _args: short, _long: lists, _nests: nests, _done: done, _lists: [], _over: false };
    crew._waiting.push(job);
    clock._set(hire, 0);
    return () => dropWork(job);
  });
  if (!found) return f(...args);
  found[1].forEach(line => console.log(line));
  return found[0];
}
/** Gives works that wait to workers, the first ones first. */
export const hire = () => {
  const { _all: all, _waiting: waiting } = crew;
  while (waiting.length) {
    let own;
    if (!crew._off) {
      const free = all.filter(own => !own._job), lists = waiting[0]._long;
      // One that has the lists already.
      own = free.find(own => lists.every(([, list]) => own._has.has(crew._ids.get(list)))) || free[0];
      if (!own && all.length >= Math.min(Math.max((navigator.hardwareConcurrency || 4) - 1, 2), 8)) {
        // Nobody waits for what this one does.
        own = all.find(own => own._job._over);
        if (!own) return;
        end(own), own = undefined;
      }
      own ||= newWorker();
    }
    const job = waiting.shift();
    own ? give(own, job) : setTimeout(job._done);
  }
};
/** A worker with what the page knows about it, or nothing if there can't be any. */
export const newWorker = () => {
  const own = { _worker: undefined, _job: undefined, _has: new Set, _rest: undefined, _up: false };
  try {
    own._worker = new Worker(WORKS_AT);
  } catch {
    crew._off = true;
    return;
  }
  const fail = () => {
    if (!crew._all.includes(own)) return;
    // The script isn't there, or a policy forbids it.
    crew._off ||= !own._up;
    end(own);
  };
  own._worker.onmessage = ({ data }) => {
    const job = own._job;
    // It has begun.
    if (data === undefined) own._up = true;
    // What was on the way when the worker was ended.
    else if (!job) return;
    // A piece of a long list.
    else if (data.length === 2) job._lists[data[1]] = grown(job._lists[data[1]], data[0]);
    else {
      release(own);
      data && data[2].forEach((path, i) => putBack(data[0], path, job._lists[i]));
      job._done(data && [data[0][0], data[1]]);
    }
  };
  own._worker.onerror = e => { e.preventDefault(), fail() };
  own._worker.onmessageerror = fail;
  setTimeout(() => own._up || fail(), 5000);
  crew._all.push(own);
  return own;
};
/** Sends a work, and before it the long lists that the worker doesn't have. The page can do other things in between. */
export const give = async (own, job) => {
  const lists = [];
  own._job = job;
  clearTimeout(own._rest);
  try {
    for (const [path, list] of job._long) {
      let id = crew._ids.get(list), start = performance.now();
      if (!id) {
        crew._ids.set(list, id = ++crew._last);
        crew._gone ||= new FinalizationRegistry(id => crew._all.forEach(own => own._has.delete(id) && own._worker.postMessage([id])));
        crew._gone.register(list, id);
      }
      lists.push([path, id]);
      if (!own._has.has(id)) {
        own._has.add(id);
        for (const _ of pieces(list, job._nests, piece => own._worker.postMessage([id, piece], blockOf(piece)))) if (performance.now() - start > 4) {
          await new Promise(done => setTimeout(done));
          if (own._job !== job) return;
          start = performance.now();
        }
      }
    }
    if (job._nests) loosen(job._args);
    job._over ? release(own) : own._worker.postMessage([job._n, job._args, lists, job._nests]);
  } catch {
    // Something in it can't be copied, such as a value that is a thousand times in itself.
    if (own._job === job) end(own);
  }
};
/** A worker has nothing to do now. It ends if that stays so. */
export const release = own => {
  own._job = undefined;
  own._rest = setTimeout(end, 30000, own);
  hire();
};
/** Ends a worker. What it was doing runs here. */
export const end = own => {
  const job = own._job, i = crew._all.indexOf(own);
  if (i < 0) return;
  crew._all.splice(i, 1);
  own._job = undefined;
  clearTimeout(own._rest);
  own._worker.terminate();
  if (job) setTimeout(job._done);
  setTimeout(hire);
};
/** Nobody waits for a work any more. One that runs may go on for a second, because another worker would have to get the lists again. */
export const dropWork = job => {
  const i = crew._waiting.indexOf(job);
  job._over = true;
  if (i >= 0) crew._waiting.splice(i, 1);
  else setTimeout(() => crew._all.forEach(own => own._job === job && end(own)), 1000);
};

/** Whether a value is a list that goes in pieces, and stays in the worker. */
export const isLong = x => (Array.isArray(x) || ArrayBuffer.isView(x)) && x.length > 1000;
/**
 * A value with 0 where long lists are, also in fields of structs and in tuples. `lists` gets them, each with its path. What is on the path is copied. Lists in
 * maps, sets and long lists stay where they are.
 */
export const takeLong = (x, nests, lists, path) => {
  if (isLong(x)) {
    x._own &&= 0;
    lists.push([path, x]);
    return 0;
  }
  if (!nests || !x || typeof x !== 'object' || path.length > 4 || (Array.isArray(x) ? x.length > 8 : x.forEach)) return x;
  x._own &&= 0;
  let y = x;
  for (const key in x) {
    const part = takeLong(x[key], nests, lists, [...path, key]);
    if (part !== x[key]) {
      if (y === x) y = Array.isArray(x) ? x.slice() : { ...x };
      y[key] = part;
    }
  }
  return y;
};
/** Puts a list to its place again. */
export const putBack = (x, path, list) => {
  path.slice(0, -1).forEach(key => { x = x[key] });
  x[path.at(-1)] = list;
};
/** A list with one more piece of it. The first one of an array is the list. */
export const grown = (list, piece) => {
  if (!list && (Array.isArray(piece) || piece instanceof Uint8Array)) return piece;
  list ||= [];
  for (let i = 0; i < piece.length; i++) list.push(piece[i]);
  return list;
};
/** Numbers as a block of memory, which goes to the other side ten times faster. Everything else stays an array. */
export const packed = list => {
  if (typeof list[0] !== 'number') return list;
  const all = new Float64Array(list.length);
  let isWhole = true;
  for (let i = 0; i < list.length; i++) {
    const x = list[i];
    if (typeof x !== 'number') return list;
    all[i] = x;
    isWhole &&= Object.is(x | 0, x);
  }
  return isWhole ? new Int32Array(all) : all;
};
/** The memory of a copy of bytes, which goes to the other side without another copy. */
export const blockOf = piece => ArrayBuffer.isView(piece) ? [piece.buffer] : [];
/**
 * Posts a list in pieces that take about a millisecond each, and waits after each. Clocks of some browsers only have whole milliseconds, so a
 * piece has a most. Bytes go as a whole: a copy of a megabyte takes less than a millisecond.
 */
export function* pieces(list, nests, post) {
  if (ArrayBuffer.isView(list)) return post(list.slice());
  for (let i = 0, count = 100; i < list.length;) {
    const start = performance.now(), piece = packed(list.slice(i, i += count));
    if (nests && Array.isArray(piece)) loosen(piece);
    post(piece);
    count = performance.now() - start < 1 ? Math.min(count * 2, Array.isArray(piece) ? 20000 : 200000) : Math.ceil(count / 2);
    yield;
  }
}
/** Takes all owners out of a value. They can be older collections, and those would be copied too. */
export const loosen = value => {
  const all = new Set([value]);
  for (const x of all) if (x && typeof x === 'object' && !ArrayBuffer.isView(x)) {
    x._own &&= 0;
    (x.forEach ? x : Object.values(x)).forEach(part => { if (typeof part === 'object') all.add(part) });
  }
};

/** The whole script for workers: does what the page asks for, one work at a time. */
export const serveWorks = works => {
  // A page that was loaded before the program was replaced has other names for everything.
  if (!WORKS_AT.endsWith(location.search) || !location.search) throw Error('this is another version');
  const lists = new Map;
  let lines;
  console.log = line => { lines.push(line) };
  onmessage = ({ data: [n, args, long, nests] }) => {
    if (!args) lists.delete(n);
    else if (!long) lists.set(n, grown(lists.get(n), args));
    else try {
      lines = [];
      stopped._by = undefined;
      long.forEach(([path, id]) => putBack(args, path, lists.get(id)));
      const found = [], value = [takeLong(works[n](...args), nests, found, [0])];
      found.forEach(([, list], k) => { for (const _ of pieces(list, nests, piece => postMessage([piece, k], blockOf(piece)))) ; });
      if (nests) loosen(value);
      postMessage([value, lines, found.map(([path]) => path)]);
    } catch {
      postMessage(0);
    }
  };
  onmessageerror = e => { throw e };
  postMessage(undefined);
};
