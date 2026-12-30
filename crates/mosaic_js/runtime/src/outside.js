// What the services have in tests in place of the outside: storage, files and the clipboard are in memory, and nobody answers.
import { isPng, joinBytes, noBytes } from './bytes.js';
import { methods } from './service.js';
import { stop } from './stop.js';
import { task, wait, wake } from './task.js';
import { fromBytes, toBytes } from './text.js';
import { now, turn } from './tree.js';
import { share } from './value.js';

/**
 * Files are bytes by their paths. `_times` has when they were changed, `_folders` the folders, and `_follow` who waits for a file to be different. `_done` has the operations that are finished, each as a function that makes the turn for it, and `_open` counts foreign ones.
 * `_works` are those in the background, which arrive when nothing else is finished.
 * `_moves` is the setting `motion`, `_motion` has what the windows of a test do when time passes, `_clocks` are the `TestClock`s with the moment at which each
 * starts, and `_passed` is the time that has passed while there was none. `_waits` is what views wait for, as `[due, f]`, by the time of `hands`.
 */
export const inside = {
  _kept: new Map, _files: new Map, _copied: undefined, _picture: undefined, _done: [], _works: [], _open: 0, _moves: false, _motion: undefined, _clocks: new Map, _passed: 0,
  _waits: [], _times: new Map, _folders: new Set, _follow: new Set, _secrets: new Map, _tapes: new Map,
};
/** As it is when a test begins. */
export const emptyInside = () => {
  inside._kept = new Map;
  inside._secrets = new Map;
  inside._files = new Map;
  inside._times = new Map;
  inside._folders = new Set;
  inside._follow = new Set;
  inside._copied = undefined;
  inside._picture = undefined;
  inside._done = [];
  inside._works = [];
  inside._moves = false;
  inside._motion = undefined;
  inside._clocks = new Map;
  inside._passed = 0;
  inside._waits = [];
  inside._tapes = new Map;
};
/** Lets the program go on with what is ready, one turn after the other. In a turn, whoever looks at a view sees it as it is. */
export const untilIdle = () => {
  if (now._busy) return;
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
export function* countSteps(steps) {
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
/** What the library's `Told` is: 0 done, 1 a text, 2 nothing. */
export function* testSecret(name) {
  const text = inside._secrets.get(name);
  return yield later({ $what: text === undefined ? 2 : 1, $text: text ?? '' });
}
export function* testKeepSecret(name, text) {
  inside._secrets.set(name, text);
  return yield later({ $what: 0, $text: '' });
}
export function* testForgetSecret(name) {
  inside._secrets.delete(name);
  return yield later({ $what: 0, $text: '' });
}

export const pathOf = path => {
  const steps = [];
  for (const step of path.split('/')) step === '..' ? steps.pop() : step && step !== '.' && steps.push(step);
  return steps.join('/');
};
/** The folders that something is in, from the top. */
export const foldersAbove = path => path.split('/').map((_, i, steps) => steps.slice(0, i).join('/'));
export const isFolder = path => !path || inside._folders.has(path);
export const hasPath = path => isFolder(path) || inside._files.has(path);
/** Files have changed. Whoever waits for that hears of it after what is finished already. */
export const altered = () => { if (inside._follow.size) finish(() => { for (const look of [...inside._follow]) look() }) };
/** Cases of the std's `FileError`: 0 not_found, 2 failed, 3 already_exists */
export const noFile = path => ({ _tag: 1, _0: isFolder(path) ? { _tag: 2, _0: `"${path}" is a folder` } : { _tag: 0 } });
export const fileResult = value => ({ _tag: 0, _0: value });
export function* testReadBytes(path) {
  const data = inside._files.get(path = pathOf(path));
  return yield later(data ? fileResult(data) : noFile(path));
}
export function* testRead(path) {
  const data = inside._files.get(path = pathOf(path)), text = data && fromBytes(data);
  return yield later(!data ? noFile(path) : text === undefined ? { _tag: 1, _0: { _tag: 2, _0: "The file isn't text in UTF-8" } } : fileResult(text));
}
/** `data` is text or bytes. */
export function* testWrite(path, data, overwrite) {
  path = pathOf(path);
  if (!overwrite && hasPath(path)) return yield later({ _tag: 1, _0: { _tag: 3 } });
  const file = foldersAbove(path).find(p => inside._files.has(p));
  if (isFolder(path)) return yield later(noFile(path));
  if (file !== undefined) return yield later({ _tag: 1, _0: { _tag: 2, _0: `"${file}" is a file, not a folder` } });
  inside._files.set(path, typeof data === 'string' ? toBytes(data) : share(data));
  inside._times.set(path, inside._passed);
  for (const folder of foldersAbove(path)) inside._folders.add(folder);
  altered();
  return yield later(fileResult());
}
export function* testRemoveFile(path) {
  const isGone = inside._files.delete(path = pathOf(path));
  altered();
  return yield later(isGone ? fileResult() : noFile(path));
}
export function* testAppend(path, data) { return yield* testWrite(path, joinBytes(inside._files.get(pathOf(path)) ?? noBytes, data), true) }
export function* testChoose() { return yield later([]) }
/** Whoever is asked for something says no. */
export function* testRefuse() { return yield later(false) }
/** `speech.utter`: nobody hears it. */
export function* testSpeak() { return yield later(0) }
/** Nobody else is there who could change something. */
export function* testNever() { yield wait(() => {}) }
/** `doorway.open`: as if there were a port. The test says with `arrivals.arrive` that a browser has come. */
export const testDoor = () => 51004;
export function* testNextTurn() { yield later() }
/** `window.closing()`: tasks that keep the window of a test open. */
export const closing = new Set;
export function* testClosing() { yield t => (closing.add(t), () => closing.delete(t)) }
/** The last of three cases: `cancelled` for `share.send`, `refused` for `notifications.schedule`. */
export function* testShare() { return yield later(2) }
/** `notifications.ask`: nobody has seen it. */
export function* testAsk() { return yield later(-3) }
export function* testPaste() { return yield later(inside._copied) }
export function* testCopy(text) {
  inside._copied = text;
  inside._picture = undefined;
  return yield later(true);
}
export function* testPastePicture() { return yield later(inside._picture) }
export function* testCopyPicture(data) {
  const isOne = isPng(data);
  if (isOne) inside._picture = data, inside._copied = undefined;
  return yield later(isOne);
}
export const testSend = request => stop('test.outside', `${methods[request.$method]} ${request.$url} needs the network, which isn't there. Give \`http\` a service that answers itself`);
export const testOpen = (line, request) => testSend(request);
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
export function* testTapePlace() { return 0 }
/** A gray picture of a size, or one clear pixel. */
export const grayPicture = (width, height) => `data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='${width || 1}' height='${height || 1}'%3E${width && height ? "%3Crect width='100%25' height='100%25' fill='%23808080'/%3E" : ''}%3C/svg%3E`;
/** No camera is opened, and `camera` is told so, with the case `silent` of `Seen`. */
export function* testCamera() { return yield later({ $what: 7, $width: 0, $height: 0, $is_front: false, $has_back: false, $has_front: false, $text: '' }) }
/** Nothing is recorded, and `microphone` is told so, with the case `silent` of `Sense`. Then it goes by the clock. */
export function* testMicrophone() { return yield later({ $what: 8, $level: 0, $place: 0, $data: new Uint8Array, $text: '' }) }
export const testPlace = () => stop('test.outside', "nobody knows where a test is. Give `location` a service that says it, for example with `with { location: TestLocation() }`");
export const testLanguage = () => 'en-US';
