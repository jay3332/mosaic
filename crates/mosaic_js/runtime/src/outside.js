// What the services have in tests in place of the outside: storage, files and the clipboard are in memory, and nobody answers.
import { stop } from './stop.js';
import { task, wait, wake } from './task.js';
import { fromBytes, toBytes } from './text.js';
import { turn } from './tree.js';
import { share } from './value.js';

/**
 * Files are bytes by their paths. `_done` has the operations that are finished, each as a function that makes the turn for it, and `_open` counts foreign ones.
 * `_works` are those in the background, which arrive when nothing else is finished.
 * `_moves` is the setting `motion`, `_motion` has what the windows of a test do when time passes, `_clocks` are the `TestClock`s with the moment at which each
 * starts, and `_passed` is the time that has passed while there was none. `_waits` is what views wait for, as `[due, f]`, by the time of `hands`.
 */
export const inside = {
  _kept: new Map, _files: new Map, _copied: undefined, _done: [], _works: [], _open: 0, _moves: false, _motion: undefined, _clocks: new Map, _passed: 0,
  _waits: [], _tapes: new Map,
};
/** As it is when a test begins. */
export const emptyInside = () => {
  inside._kept = new Map;
  inside._files = new Map;
  inside._copied = undefined;
  inside._done = [];
  inside._works = [];
  inside._moves = false;
  inside._motion = undefined;
  inside._clocks = new Map;
  inside._passed = 0;
  inside._waits = [];
  inside._tapes = new Map;
};
/** Lets the program go on with what is ready, one turn after the other. */
export const untilIdle = () => {
  turn(idle);
  for (let n = 0; inside._done.length || inside._works.length;) {
    if (n++ === 10000) stop('turn.endless', 'the program starts one operation after the other, without an end');
    (inside._done.length ? inside._done : inside._works).shift()();
  }
};
export const idle = () => {};
export const finish = (f, list = inside._done) => {
  list.push(f);
  return () => {
    const i = list.indexOf(f);
    if (i >= 0) list.splice(i, 1);
  };
};
/** Gives a value in a turn of its own, like the outside. */
export const later = value => wait(done => finish(() => done(value)));
/** Steps that wait for foreign functions. The test knows of them, and goes on with their results only when nothing else runs. */
export function* counted(steps) {
  let r = steps.next();
  while (!r.done) {
    const start = r.value;
    r = steps.next(yield t => {
      let drop;
      const stopWaiting = start(standIn(value => {
        inside._open--;
        drop = finish(() => wake(t, value));
      }));
      inside._open++;
      return () => drop ? drop() : (inside._open--, stopWaiting?.());
    });
  }
  return r.value;
}
/** What waits for something in place of a task: `take` gets the result. */
export const standIn = take => task({}, { next: value => (take(value), { value: idle }), return: idle });

export const testGet = key => inside._kept.get(key);
export const testSet = (key, value) => { inside._kept.set(key, value) };
export const testRemove = key => { inside._kept.delete(key) };

export const pathOf = path => {
  const steps = [];
  for (const step of path.split('/')) step === '..' ? steps.pop() : step && step !== '.' && steps.push(step);
  return steps.join('/');
};
/** Names of everything below a folder. */
export const below = path => {
  const paths = [...inside._files.keys()];
  return path ? paths.filter(p => p.startsWith(path + '/')).map(p => p.slice(path.length + 1)) : paths;
};
export const isFolder = path => !path || below(path).length > 0;
/** Cases of the std's `FileError`: 0 not_found, 2 failed, 3 already_exists */
export const noFile = path => ({ _tag: 1, _0: isFolder(path) ? { _tag: 2, _0: `"${path}" is a folder` } : { _tag: 0 } });
export const fileResult = value => ({ _tag: 0, _0: value });
export function* testReadBytes(path) {
  const data = inside._files.get(path = pathOf(path));
  return yield later(data ? fileResult(data) : noFile(path));
}
export function* testRead(path) {
  const data = inside._files.get(path = pathOf(path)), text = data && fromBytes(data);
  return yield later(!data ? noFile(path) : text === undefined ? { _tag: 1, _0: { _tag: 2, _0: 'the file is not text' } } : fileResult(text));
}
/** `data` is text or bytes. */
export function* testWrite(path, data, overwrite) {
  path = pathOf(path);
  if (!overwrite && (inside._files.has(path) || isFolder(path))) return yield later({ _tag: 1, _0: { _tag: 3 } });
  const steps = path.split('/'), file = steps.map((_, i) => steps.slice(0, i).join('/')).find(p => inside._files.has(p));
  if (isFolder(path)) return yield later(noFile(path));
  if (file !== undefined) return yield later({ _tag: 1, _0: { _tag: 2, _0: `"${file}" is a file, not a folder` } });
  inside._files.set(path, typeof data === 'string' ? toBytes(data) : share(data));
  return yield later(fileResult());
}
export function* testRemoveFile(path) {
  return yield later(inside._files.delete(path = pathOf(path)) ? fileResult() : noFile(path));
}
export function* testList(path) {
  path = pathOf(path);
  const names = new Set(below(path).map(p => p.split('/')[0]));
  return yield later(isFolder(path) ? fileResult([...names].sort((a, b) => a < b ? -1 : 1))
    : inside._files.has(path) ? { _tag: 1, _0: { _tag: 2, _0: `"${path}" is a file` } } : noFile(path));
}
export function* testChoose() { return yield later([]) }
/** Whoever is asked for something says no. */
export function* testRefuse() { return yield later(false) }
/** Nobody else is there who could change something. */
export function* testNever() { yield wait(() => {}) }
export function* testNextTurn() { yield later() }
/** `window.closing()`: tasks that keep the window of a test open. */
export const closing = new Set;
export function* testClosing() { yield t => (closing.add(t), () => closing.delete(t)) }
export function* testShare() { return yield later(2) }
export function* testPaste() { return yield later(inside._copied) }
export function* testCopy(text) {
  inside._copied = text;
  return yield later(true);
}
export const testSend = request => stop('test.outside', `${['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'][request.$method]} ${request.$url} needs the network, which isn't there. Give \`http\` a service that answers itself`);
export const testSocket = (line, url) => stop('test.outside', `a socket for ${url} needs the network, which isn't there. Give \`socket\` a service that answers itself, for example with \`with { socket: TestSocket() }\``);
export const testVolume = () => true;
const tapeInside = id => {
  if (!inside._tapes.has(id)) inside._tapes.set(id, { _news: [], _told: undefined });
  return inside._tapes.get(id);
};
/** Nothing is heard, and the player is told so. Then it goes by the clock. `$what` is the case `silent` of `What` in std/core/media.mos. */
export const testLoad = (id, number, address) => {
  if (!address) return;
  const tape = tapeInside(id), news = { $what: 9, $number: number, $place: 0, $width: 0, $height: 0, $text: '' }, told = tape._told;
  tape._told = undefined;
  told ? finish(() => told(news)) : tape._news.push(news);
};
export function* testNews(id) {
  const tape = tapeInside(id);
  return tape._news.shift() ?? (yield wait(done => {
    tape._told = done;
    return () => { tape._told = undefined };
  }));
}
export function* testPlace() { return 0 }
/** Nothing is recorded, and `microphone` is told so, with the case `silent` of `Sense`. Then it goes by the clock. */
export function* testMicrophone() { return yield later({ $what: 8, $level: 0, $place: 0, $data: new Uint8Array, $text: '' }) }
export const testLanguage = () => 'en-US';
