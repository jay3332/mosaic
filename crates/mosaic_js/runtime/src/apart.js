// Works in the background that run in workers, and what runs there. README.md, "Workers", says how the two scripts belong together.
import { askCard, beginCard, gpu } from './card.js';
import { stopped } from './stop.js';
import { clock, wait } from './task.js';
import { share } from './value.js';

/** Where the script for workers is, with a number for what is in it. The generator puts it here. */
export const WORKS_AT = '';
/**
 * `_all`: the workers, `_waiting`: works that wait for one, `_off`: there can't be any, `_ids`: a number for each long list that was sent, `_gone`: hears of
 * lists that nobody has any more. `_cuts`: the parts of lists that several workers go through.
 */
export const crew = { _all: [], _waiting: [], _off: false, _ids: new WeakMap, _last: 0, _gone: undefined, _cuts: new WeakMap };

/**
 * `in_background` for a work that reaches nothing of the page: steps that give what `f(...args)` gives. `n` is its number in the other script. `nests` if there
 * can be collections in collections among the values. Where no worker can do it, it runs here. So does a work that stops, once more, and then it stops
 * with the same words and at the same place as all code.
 */
export function* workApart(n, f, args, nests) {
  args.forEach(share);
  const found = yield wait(done => {
    const job = newJob(n, args, nests, done);
    crew._waiting.push(job);
    clock._set(hire, 0);
    return () => dropWork(job);
  });
  if (!found) return f(...args);
  found[1].forEach(line => console.log(line));
  return found[0];
}
/**
 * A work, or a piece of a loop of another one. `_done` gets the value and the lines that it has printed, or nothing if it has to be done here. `_isRaw`: gets
 * everything as it came, for another worker. `_said` and `_parts`: what is known about its loops when it runs once more, see `inPieces`. `_pieces`: who does
 * one of them.
 */
export const newJob = (n, args, nests, done, isPiece = false, isRaw = false) => {
  const long = [], short = args.map((x, i) => takeLong(x, nests, long, [i]));
  const job = { _n: n, _args: short, _long: long, _nests: nests, _done: done, _lists: [], _over: false };
  Object.assign(job, { _isPiece: isPiece, _isRaw: isRaw, _said: [], _parts: [], _pieces: undefined });   //?CUT
  return job;
};
/** How many workers there may be. */
export const mostWorkers = () => Math.min(Math.max((navigator.hardwareConcurrency || 4) - 1, 2), 8);
/** Gives works that wait to workers, the first ones first. */
export const hire = () => {
  const { _all: all, _waiting: waiting } = crew;
  // Whole works come before pieces of others.
  waiting.sort((a, b) => a._isPiece - b._isPiece);   //?CUT
  while (waiting.length) {
    let own;
    if (!crew._off) {
      const free = all.filter(own => !own._job), lists = waiting[0]._long;
      // One that has the lists already.
      own = free.find(own => lists.every(([, list]) => own._has.has(crew._ids.get(list)))) || free[0];
      if (!own && all.length >= mostWorkers()) {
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
    else if (data.length === 2 && job._isRaw) (job._lists[data[1]] ||= []).push(data[0]);   //?CUT
    else if (data.length === 2) job._lists[data[1]] = grown(job._lists[data[1]], data[0]);
    else {
      const isCut = data && data.length > 3;   //?CUT
      if (isCut && !job._over) splitWork(job, data);   //?CUT
      release(own);
      if (isCut) return;   //?CUT
      if (data && job._isRaw) return job._done([...data, job._lists]);   //?CUT
      if (data) data[2].forEach((path, i) => putBack(data[0], path, job._lists[i]));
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
    for (const n in job._parts) for (const [i, part] of job._parts[n].entries()) {   //?CUT
      // One of a megabyte takes less than a millisecond.
      own._worker.postMessage([n, i, part]);   //?CUT
      if (i % 4 === 3) await new Promise(done => setTimeout(done));   //?CUT
      if (own._job !== job) return;   //?CUT
    }   //?CUT
    if (job._nests) loosen(job._args);
    const message = [job._n, job._args, lists, job._nests, 1];
    // Those that do nothing else can do pieces.
    if (!job._isPiece) message[4] = mostWorkers() + 1 - crew._all.filter(own => own._job).length;   //?CUT
    message.push(job._said);   //?CUT
    job._over ? release(own) : own._worker.postMessage(message);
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
  else if (job._pieces) job._pieces.forEach(dropWork);   //?CUT
  else setTimeout(() => crew._all.forEach(own => own._job === job && end(own)), 1000);
};

/**
 * A worker has left a work at a loop that others can do with it. The pieces of a list have the same places as the last time, so workers have them already if
 * the list is an old one. If that loop is the whole work, its list is put together here. If not, the work runs once more, and gets it.
 */
export const splitWork = (job, [args, lines, paths, n, flags, first, end, said]) => {
  paths.forEach(([path, id], i) => putBack(args, path, id ? job._long.find(([, list]) => crew._ids.get(list) === id)[1] : job._lists[i]));
  job._lists = [];
  const count = Math.min(end - first, mostWorkers() * 4), parts = [], isWhole = flags & 4;
  let left = count;
  const done = i => found => {
    if (job._over || !job._pieces) return;
    if (!found) {
      // It stops, or can't run there. The work does it all here.
      job._pieces.forEach(dropWork);
      job._pieces = undefined;
      return job._done();
    }
    parts[i] = found;
    if (--left) return;
    job._pieces = undefined;
    if (isWhole) return job._done([joinLists(parts.map(part => part[0])), lines.concat(...parts.map(part => part[1]))]);
    job._said = said;
    job._parts[said.length - 1] = parts;
    said[said.length - 1] = count;
    crew._waiting.unshift(job);
    hire();
  };
  job._pieces = Array.from({ length: count }, (_, i) => {
    const [from, to] = [i, i + 1].map(i => first + Math.floor((end - first) * i / count));
    const values = flags & 2 ? [listPart(args[0], from, to), ...args.slice(1), 0, to - from - 1] : [...args, from, to - 1];
    return newJob(n, values, flags & 1, done(i), true, !isWhole);
  });
  crew._waiting.push(...job._pieces);
};
/** A part of a list, which is the same one each time. */
export const listPart = (list, from, to) => {
  crew._cuts.has(list) || crew._cuts.set(list, {});
  return crew._cuts.get(list)[from + '-' + to] ||= list.slice(from, to);
};

/** Whether a value is a list that goes in pieces, and stays in the worker. */
export const isLong = x => (Array.isArray(x) || ArrayBuffer.isView(x)) && x.length > 1000;
/**
 * A value with 0 where long lists are, also in fields of structs, in tuples and in short lists. `lists` gets them, each with its path. What is on the path is
 * copied. Lists in maps, sets and long lists stay where they are.
 */
export const takeLong = (x, nests, lists, path) => {
  if (isLong(x)) {
    x._own &&= 0;
    lists.push([path, x]);
    return 0;
  }
  if (!nests || !x || typeof x !== 'object' || path.length > 4 || x.forEach && !Array.isArray(x)) return x;
  x._own &&= 0;
  let y = x;
  for (const key in x) if (typeof x[key] === 'object') {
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

/** Tests cut everything that can be cut. */
export const CUT_ALL = false;
/**
 * What a worker knows about its work. `_isOn`: the next loop can be cut. `_n`: how many loops there were that can be. `_said`: what was decided for each: 0:
 * do it at once, -1: try, or how many pieces of it others have done. The first `_told` of them are from when the work ran before. `_each`: how long an item
 * takes, in ms, for each loop of the program. `_parts`: what others have done. `_cut`: why the work was left. `_sent`: long lists that all workers have got.
 */
export const cutting = {
  _isOn: false, _n: 0, _said: [], _told: 0, _many: 1, _start: 0, _each: [], _parts: [], _lines: undefined, _cut: undefined, _sent: new WeakSet,
};
/** Whether the loop `f` with so many items is one for `inPieces`. The same work asks the same questions each time it runs. */
export const mayCut = (f, count) => {
  const c = cutting;
  if (!c._isOn) return false;
  const n = c._n++;
  if (n < c._told) return c._said[n] !== 0;
  // Others wouldn't know what the card has made.
  if (gpu._made.some(list => list)) return c._said.push(0), false;   //?CARD
  // Not for ever: all of them are sent.
  if (n > (CUT_ALL ? 6 : 999)) return c._isOn = false;
  const may = count > 1 && !(!CUT_ALL && c._each[f] * count < 10);
  c._said.push(may ? -1 : 0);
  return may;
};
/**
 * A loop that only makes a list: `work(...args, from, to)` gives the part from one item to another. The first ones are done here, to see how long they take. If
 * the others are worth it, the work is left, all pieces go to workers, and it runs once more with what they have made. Works are pure, so it comes to the same
 * place. It is only worth it if it saves more than doing everything before that again. `flags`: 1: there can be collections in collections, 2: `args[0]` is the
 * list that the loop goes through, 4: the work gives nothing but this list.
 */
export const inPieces = (f, flags, first, end, args, work) => {
  const c = cutting, n = c._n - 1, count = c._said[n], lines = c._lines.length, start = performance.now(), made = [];
  const call = (from, to) => made.push(work(...args, from, to - 1));
  if (count > 0) {
    for (const [value, printed, paths, lists] of c._parts[n].slice(0, count)) {
      // Only once: the work can run again after a card has done something.
      paths.splice(0).forEach((path, i) => putBack(value, path, lists[i].reduce((list, piece) => grown(list, piece), undefined)));
      made.push(value[0]);
      printed.forEach(line => c._lines.push(line));
    }
    return joinLists(made);
  }
  // Loops inside of this one aren't cut.
  c._isOn = false;
  if (n < c._told) call(first, end);
  else {
    let at = first, time = 0;
    for (let step = 1; !CUT_ALL && at < end && time < 4; step *= 2) {
      call(at, at = Math.min(at + step, end));
      time = performance.now() - start;
    }
    const each = c._each[f] = time / (at - first), left = (end - at) * (each || 1), some = made.length && made.at(-1)[0];
    if (at < end) {
      // What it takes to send lists, by what is in them.
      const price = x => typeof x === 'object' ? 1e-3 : 2e-5, lists = [];
      let more = 5 - left * (1 - 1 / c._many) + performance.now() - c._start;
      if (more < 0) {
        args.forEach((x, i) => takeLong(x, true, lists, [i]));
        for (const [path, list] of lists) if (!c._sent.has(list)) {
          const isCut = flags & 2 && path.length < 2 && !path[0];
          more += price(list[0]) * list.length * (isCut ? 1 : c._many - 1);
        }
        if (!(flags & 4)) more += (end - first) * price(some) * 2;
      }
      if (CUT_ALL || more < 0) {
        lists.forEach(([, list]) => c._sent.add(list));
        c._lines.length = lines;
        c._cut = [f, flags, first, end, args];
        throw c;
      }
      call(at, end);
    }
  }
  c._isOn = true;
  return joinLists(made);
};
/** Lists as one. */
export const joinLists = lists => {
  if (lists.length < 2) return lists[0];
  if (!(lists[0] instanceof Uint8Array)) return [].concat(...lists);
  const all = new Uint8Array(lists.reduce((sum, list) => sum + list.length, 0));
  let at = 0;
  for (const list of lists) all.set(list, at), at += list.length;
  return all;
};

/** Tells the page about a loop that others can do: `[args, lines, paths of long lists, …]`. `idOf` gives the number of a list that came from there. */
export const sendLoop = ([f, flags, first, end, args], lines, said, idOf, send) => {
  const found = [], short = args.map((x, i) => takeLong(x, flags & 1, found, [i])), paths = found.map(([path, list]) => [path, idOf(list)]);
  send(short, flags & 1, found.map(([path, list], i) => [path, paths[i][1] ? undefined : list]));
  postMessage([short, lines, paths, f, flags, first, end, said]);
};

/** The whole script for workers: does what the page asks for, one work at a time. */
export const serveWorks = works => {
  // A page that was loaded before the program was replaced has other names for everything.
  if (!WORKS_AT.endsWith(location.search) || !location.search) throw Error('this is another version');
  const lists = new Map, c = cutting;
  console.log = line => { c._lines.push(line) };
  const send = (values, nests, found) => {
    found.forEach(([, list], k) => { if (list) for (const _ of pieces(list, nests, piece => postMessage([piece, k], blockOf(piece)))) ; });
    if (nests) loosen(values);
  };
  onmessage = ({ data: [n, args, long, nests, many, said] }) => {
    if (args === undefined) lists.delete(n);
    else if (!long) lists.set(n, grown(lists.get(n), args));
    else if (!many) (c._parts[n] ||= [])[args] = long;   //?CUT
    else {
      beginCard(said);   //?CARD
      run(n, args, long, nests, many, said);
    }
  };
  const run = (n, args, long, nests, many, said) => {
    try {
      const lines = [];
      c._lines = lines;
      gpu._n = 0;   //?CARD
      Object.assign(c, { _isOn: many > 1, _n: 0, _said: said, _told: said.length, _many: many, _start: performance.now(), _cut: undefined });   //?CUT
      stopped._by = undefined;
      long.forEach(([path, id]) => putBack(args, path, lists.get(id)));
      const found = [];
      let value;
      try {
        value = works[n](...args);
      } catch (e) {
        if (gpu._ask) return void askCard().then(() => run(n, args, long, nests, many, said));   //?CARD
        if (c._cut) return sendLoop(c._cut, lines, said, list => long.find(([, id]) => lists.get(id) === list)?.[1], send);   //?CUT
        throw e;
      }
      value = [takeLong(value, nests, found, [0])];
      send(value, nests, found);
      postMessage([value, lines, found.map(([path]) => path)]);
    } catch {
      postMessage(0);
    }
  };
  onmessageerror = e => { throw e };
  postMessage(undefined);
};
