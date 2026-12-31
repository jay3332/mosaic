// Services of the platform. What takes time is a generator, used as `yield* send(request)`; cancelling its task stops the operation.
import { isPng } from './bytes.js';
import { setContext } from './env.js';
import { isExternal, isInternal } from './router.js';
import { resting, stopped } from './stop.js';
import { wait } from './task.js';
import { fromBytes, toBytes } from './text.js';
import { top, turn } from './tree.js';
import { share } from './value.js';
import { unknown } from './watch.js';

/** Waits for a promise. */
export function* settled(promise) {
  const [ok, value] = yield wait(done => { promise.then(value => done([true, value]), error => done([false, error])) });
  return ok ? { _tag: 0, _0: value } : { _tag: 1, _0: value };
}

/** `random.float`, from a source that nobody can predict, because identifiers are made of it. */
export const randomFloat = () => {
  // Asking for many at once is much faster.
  if (!random._left) random._left = crypto.getRandomValues(random._of).length;
  return (random._of[--random._left] * 2097152 + (random._of[--random._left] >>> 11)) / 2 ** 53;
};
export const random = { _of: new Uint32Array(256), _left: 0 };
/** `random.fresh`: a secret of so many bytes, at most 1024, in the signs of an address. */
export const randomSecret = bytes => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(bytes))))
  .replace(/[+/=]/g, sign => ({ '+': '-', '/': '_' })[sign] ?? '');
/** `random.float` of `TestRandom(seed: …)`: SplitMix64, whose numbers are the same everywhere. */
export const randomFrom = seed => {
  const wrap = x => BigInt.asUintN(64, x);
  let state = BigInt(seed);
  return () => {
    let x = state = wrap(state + 0x9e3779b97f4a7c15n);
    x = wrap((x ^ x >> 30n) * 0xbf58476d1ce4e5b9n);
    x = wrap((x ^ x >> 27n) * 0x94d049bb133111ebn);
    return Number((x ^ x >> 31n) >> 11n) / 2 ** 53;
  };
};

/** The first bytes of an answer, as many as are wanted. The rest isn't loaded. */
const firstBytes = async (answer, most) => {
  const reader = answer.body?.getReader(), parts = [];
  let count = 0;
  for (let part; count < most && (part = (await reader?.read())?.value); count += part.length) parts.push(part);
  if (count >= most) reader?.cancel();
  const all = new Uint8Array(Math.min(count, most));
  let at = 0;
  for (const part of parts) all.set(part.subarray(0, most - at), at), at += part.length;
  return all;
};
/** By the numbers of the std's `Method`. */
export const methods = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];
/** The headers of a request. A browser sends each character as one byte, and refuses others: with one for each byte of UTF-8, it sends UTF-8. */
export const headersOf = request => [...request.$headers].map(([name, value]) => [name, String.fromCharCode(...toBytes(value))]);
/** Sends a request of `http`, bytes for bytes. */
export const askServer = async (request, signal) => fetch(request.$url, {
  method: methods[request.$method],
  headers: headersOf(request),
  body: request.$body.length ? request.$body : undefined,
  redirect: request.$redirects ? 'follow' : 'manual',
  signal,
});
/** An answer with any status. Of one that leads elsewhere and isn't followed, a page is told nothing: its status is 0. */
export const received = (answer, body) => ({ $status: answer.status, $headers: new Map(answer.headers), $body: body, $url: answer.url, $took: 0 });
/** Cases of the std's `HttpError`: 0 offline, 1 timeout, 3 failed */
export const whyNoAnswer = error => error.name === 'TimeoutError' ? { _tag: 1 } : navigator.onLine ? { _tag: 3, _0: error.message } : { _tag: 0 };
/** `http.exchange` */
export function* send(request) {
  const abort = new AbortController, read = async () => {
    const answer = await askServer(request, AbortSignal.any([abort.signal, AbortSignal.timeout(Math.min(Math.max(request.$timeout, 0), 4294967295))]));
    return received(answer, await firstBytes(answer, request.$most));
  };
  const result = yield wait(done => {
    read().then(value => done({ _tag: 0, _0: value }), error => done({ _tag: 1, _0: error }));
    return () => abort.abort();
  });
  if (result._tag) result._0 = whyNoAnswer(result._0);
  return result;
}

/** The `id` of the app. The generator puts the one of the program here. */
export const PROGRAM = 'app.main';
/** What the browser calls something of this program. All pages of a site have one storage, whichever program they belong to. */
export const ownName = name => `${PROGRAM}:${name}`;

// `storage`. What is written goes to the browser once for many changes in a row: after the event, when something is read, or when the page is left. Nobody can
// tell. Where the browser forbids it, values last as long as the page.
export const kept = new Map;
/**
 * `_known` is what the program has read or written last. `_v` is the cell of `storage.problem`: a case of the std's `StorageProblem`, 0 full or 1 refused.
 * `_problem` is what is so already, before the turn.
 */
export const keeping = { _timer: 0, _known: new Map, _v: undefined, _subs: undefined, _problem: undefined };
export const storageHere = () => keeping;
export const getKept = key => {
  if (keeping._timer) keepNow();
  // What is still in there couldn't be written.
  let value = kept.get(key);
  try {
    if (!kept.has(key)) value = localStorage.getItem(ownName(key)) ?? undefined;
  } catch {}
  keeping._known.set(key, value);
  return value;
};
export const setKept = (key, value) => {
  // In the order in which they were written last.
  kept.delete(key), kept.set(key, value);
  keeping._known.set(key, value);
  if (!keeping._timer) keeping._timer = setTimeout(keepNow), addEventListener('pagehide', keepNow);
};
export const removeKept = key => setKept(key);
export const keepNow = () => {
  clearTimeout(keeping._timer);
  keeping._timer = 0;
  const before = keeping._problem;
  kept.forEach((value, key) => {
    try {
      value === undefined ? localStorage.removeItem(ownName(key)) : localStorage.setItem(ownName(key), value);
      keeping._problem = undefined;
    } catch (e) {
      if (e.name !== 'QuotaExceededError') return keeping._problem = 1;
      keeping._problem = 0;
      console.warn(`storage.full: the value for "${key}" doesn't fit and is dropped`);
    }
    kept.delete(key);
  });
  if (keeping._problem === before) return;
  if (keeping._problem) console.warn('storage.refused: the browser keeps nothing for this page, so values last as long as the page');
  // This can be in the middle of a turn that reads something.
  queueMicrotask(() => turn(() => setContext(keeping, keeping._problem)));   //?PROBLEM
};

/** Waits until another page of the site has changed a value. */
export function* keptChanged(key) {
  const before = keeping._known.get(key), isKnown = keeping._known.has(key);
  if (getKept(key) !== before && isKnown) return;
  yield wait(done => {
    // Without a key, everything was removed.
    const heard = e => { (e.key === ownName(key) || e.key === null) && e.storageArea === localStorage && done() };
    addEventListener('storage', heard);
    return () => removeEventListener('storage', heard);
  });
  getKept(key);
}

// `files`: a folder for each program in the private file system of the site. Cases of the std's `FileError`: 0 not_found, 1 denied, 2 failed, 3 already_exists
export const fileError = e => {
  const tag = { NotFoundError: 0, NotAllowedError: 1, NoModificationAllowedError: 1, SecurityError: 1, AlreadyExists: 3 }[e.name];
  return tag >= 0 ? { _tag: tag } : { _tag: 2, _0: { TypeMismatchError: 'a file is where a folder should be, or a folder where a file should be', NotReadableError: 'the file has changed: choose it again' }[e.name] ?? e.message };
};
export const stepsOf = path => {
  const steps = [];
  for (const step of path.split('/')) step === '..' ? steps.pop() : step && step !== '.' && steps.push(step);
  return steps;
};
/** What the person has given to this page: folders with one thing in them, by the number in its path `chosen/3/cat.png`. `files.js` puts them here. */
export const chosenHere = new Map;
export const isGiven = path => {
  const [first, number, name] = stepsOf(path);
  return !!name && first === 'chosen' && chosenHere.has(number);
};
/** Pages of the site tell each other what they have written. `_known` has how files were when this page read or wrote them last. */
export const changing = { _pages: undefined, _known: new Map, _waiting: new Set };
export const otherPages = () => {
  if (!changing._pages) {
    changing._pages = new BroadcastChannel(ownName('files'));
    changing._pages.onmessage = ({ data }) => {
      // It is different now from everything that this page has seen. A folder takes all that is in it along.
      const is = path => path === data || path.startsWith(data + '/');
      for (const path of changing._known.keys()) is(path) && changing._known.set(path, 0);
      changing._waiting.forEach(w => is(w._path) && w._done());
    };
  }
  return changing._pages;
};
/** Remembers how a file is, or that there is none. */
export const knowFile = (path, file) => { changing._known.set(stepsOf(path).join('/'), file ? file.lastModified + ' ' + file.size : '') };
export const wroteFile = (path, file) => (knowFile(path, file), isGiven(path) || otherPages().postMessage(stepsOf(path).join('/')));
export const fileNow = path => withFile(path, false, async (folder, name) => (await folder.getFileHandle(name)).getFile());
/** Waits until another page of the site has changed a file. */
export function* fileChanged(path) {
  const plain = stepsOf(path).join('/'), known = changing._known;
  otherPages();
  let before = known.get(plain);
  const look = function* () {
    const now = yield* fileNow(path);
    knowFile(path, now._tag ? undefined : now._0);
  };
  yield* look();
  if (before === undefined || before === known.get(plain)) {
    yield wait(done => {
      const waiting = { _path: plain, _done: done };
      changing._waiting.add(waiting);
      return () => changing._waiting.delete(waiting);
    });
    yield* look();
  }
}
/** Where the files of this program are. */
export const homeFolder = async () => (await navigator.storage.getDirectory()).getDirectoryHandle(PROGRAM, { create: true });
/** Runs `f(folder, name)` with the folder that holds something. */
export const inFolder = async (path, create, f) => {
  const steps = stepsOf(path), name = steps.pop();
  let folder = isGiven(path) ? chosenHere.get(steps.splice(0, 2)[1]) : await homeFolder();
  for (const step of steps) folder = await folder.getDirectoryHandle(step, { create });
  return f(folder, name);
};
/**
 * The same for what comes in the order of the calls, also of those whose task has ended meanwhile: removing a file comes after what is still added to it. Only one
 * page of the site at a time does this, so that nobody else changes the same in between.
 */
export const inOrderOfCalls = async (...all) => navigator.locks.request(ownName('new files'), () => inFolder(...all));
/** One of the two, and gives a `Result`. */
export function* withFile(path, create, f, open = inFolder) {
  const result = yield* settled(open(path, create, f));
  if (result._tag) result._0 = fileError(result._0);
  return result;
}
export function* readBytes(path) {
  const result = yield* withFile(path, false, async (folder, name) => {
    const file = await (await folder.getFileHandle(name)).getFile();
    knowFile(path, file);
    return new Uint8Array(await file.arrayBuffer());
  });
  if (result._tag && !result._0._tag) knowFile(path);
  return result;
}
export function* readText(path) {
  const result = yield* readBytes(path);
  if (result._tag) return result;
  const text = fromBytes(result._0);
  return text === undefined ? { _tag: 1, _0: { _tag: 2, _0: "The file isn't text in UTF-8" } } : { _tag: 0, _0: text };
}
/** `data` is text or bytes. */
export function* writeFile(path, data, overwrite) {
  // Another turn could change them while the file is opened.
  share(data);
  return yield* withFile(path, true, async (folder, name) => {
    // Two can't both find that there is none.
    if (!overwrite && await folder.getFileHandle(name).then(() => true, e => e.name !== 'NotFoundError')) throw { name: 'AlreadyExists' };
    const handle = await folder.getFileHandle(name, { create: true }), file = await handle.createWritable();
    await file.write(data);
    await file.close();
    wroteFile(path, await handle.getFile());
  }, overwrite ? inFolder : inOrderOfCalls);
}
export const removeFile = path => withFile(path, false, async (folder, name) => {
  // Not a whole folder: that could be one that the person has chosen.
  await folder.getFileHandle(name);
  await folder.removeEntry(name);
  wroteFile(path);
}, inOrderOfCalls);
/** Hands a file to the user, who gets it in the folder for downloads or is asked where to put it. The page isn't told. */
export const saveFile = (name, data, type = 'application/octet-stream') => {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([data], { type }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  return true;
};

// `clipboard`
export function* readClipboard() {
  const result = yield* settled((async () => navigator.clipboard.readText())());
  return result._tag ? undefined : result._0;
}
/** Gives whether it worked. Browsers only allow it right after a press, and pages without HTTPS have no clipboard. */
export function* writeClipboard(text) {
  const done = yield* settled((async () => navigator.clipboard.writeText(text))());
  if (done._tag) console.warn(`clipboard.refused: the browser didn't take the text. It does right after a press: ${done._0.message}`);
  return !done._tag;
}

/** The PNG file on the clipboard. There is none if the browser or the person says no, too. */
export function* readPicture() {
  const type = 'image/png', result = yield* settled((async () => {
    const item = (await navigator.clipboard.read()).find(item => item.types.includes(type));
    return item && new Uint8Array(await (await item.getType(type)).arrayBuffer());
  })());
  return result._tag ? undefined : result._0;
}
/** The same as `writeClipboard`, for a PNG file. */
export function* writePicture(data) {
  if (!isPng(data)) return false;
  const type = 'image/png', done = yield* settled((async () => navigator.clipboard.write([new ClipboardItem({ [type]: new Blob([data], { type }) })]))());
  if (done._tag) console.warn(`clipboard.refused: the browser didn't take the picture. It does right after a press: ${done._0.message}`);
  return !done._tag;
}

/** Asks whether the page may show notifications, and gives the answer. */
export function* askToNotify() {
  const pressed = navigator.userActivation?.isActive !== false, answer = yield* settled((async () => Notification.requestPermission())());
  if (answer._0 === 'default' && !pressed) console.warn("notifications.refused: the browser didn't ask. It does right after a press");
  return answer._0 === 'granted';
}
/** Shows a notification of the system, after asking for permission. Gives whether it was shown. */
export function* showNotice(title, body) {
  const shown = yield* settled((async () => await Notification.requestPermission() === 'granted' && !!new Notification(title, { body }))());
  return !shown._tag && shown._0;
}
/**
 * A click on a message shows the page, and the place that the message is about. `go` tells the program the place, and is `undefined` if it has none.
 * `then` comes after it. Gives the message.
 */
const leads = (notice, to, go, then) => {
  notice.onclick = () => {
    globalThis.focus();
    if (go && to[0] === '/' && isInternal(to)) turn(go, top._root, to);
    then?.();
    notice.close();
  };
  return notice;
};
/** `showNotice` for a message that leads to a place in the program. */
export function* noticeTo(title, body, to, go) {
  const shown = yield* settled((async () => await Notification.requestPermission() === 'granted' && !!leads(new Notification(title, { body }), to, go))());
  return !shown._tag && shown._0;
}
/** `notifications.ask`. Pages have no buttons: only a service worker could show them. Gives -1 for a click, -2 for a message that is gone and -3 for none. */
export function* askNotice(title, body, to, id, go) {
  let notice, tell, isOver = false;
  const take = () => { isOver = true, tell?.(-2) };
  if (id) withdrawNotice(id), notices.set(id, take);
  try {
    const may = yield* settled((async () => await Notification.requestPermission() === 'granted')());
    if (isOver) return -2;
    if (may._tag || !may._0) return -3;
    // Chrome on phones stops here: it only shows messages of a service worker.
    notice = new Notification(title, { body, tag: id });
    return yield wait(done => {
      tell = done;
      leads(notice, to, go, () => done(-1)).onclose = () => done(-2);
    });
  } catch { return -3 } finally {
    notice?.close();
    if (notices.get(id) === take) notices.delete(id);
  }
}
/** Messages for later and those that were shown, by their names: a function for each that takes it back. */
const notices = new Map;
/** `notifications.withdraw` */
export const withdrawNotice = id => { notices.get(id)?.(), notices.delete(id) };
/** `notifications.schedule`, as long as the page is open. `at` is in ms since 1970. Cases of the std's `Scheduled`: 1 while_running, 2 refused */
export function* planNotice(title, body, at, id
  , to, go   //?LEADS
) {
  let timer, shown, isOver = false;
  withdrawNotice(id), notices.set(id, () => { isOver = true, clearTimeout(timer), shown?.close() });
  const may = yield* settled((async () => await Notification.requestPermission() === 'granted')());
  // Another one may have taken its place while somebody was asked.
  if (isOver) return 2;
  // Chrome on phones only shows messages of a service worker, and says so when it is too late.
  if (may._tag || !may._0 || /Android.*Chrome/.test(navigator.userAgent)) return notices.delete(id), 2;
  const look = () => {
    const left = at - Date.now();
    // Browsers have no longer timers than 24 days, and a computer may sleep.
    if (left > 0) return timer = setTimeout(look, Math.min(left, 60000));
    try { shown = new Notification(title, { body, tag: id }) } catch { return false }
    leads(shown, to, go);   //?LEADS
    return true;
  };
  return look() ? 1 : (notices.delete(id), 2);
}
/** Opens the system's sheet for sharing, or copies the text where there is none. Cases of the std's `ShareResult`: 0 shared, 1 copied, 2 cancelled */
export function* shareWith(text, title, url) {
  const sheet = navigator.share, done = yield* settled((async () => sheet ? navigator.share({ title, text, url: url || undefined }) : navigator.clipboard.writeText([text, url].filter(s => s).join('\n')))());
  return done._tag ? 2 : sheet ? 0 : 1;
}

/** `log.info` and `print` */
export const print = message => console.log(message);
/** What the library says to whoever writes the program, once. Only in development builds. */
export const advised = new Set;
export const advise = words => { advised.has(words) || (advised.add(words), console.warn(words)) };
// `cli`. A page has no command line, so there are no arguments and no input, and what is written goes where `print` writes.
export const noWords = () => [];
export const notInLine = () => false;
export const writeLine = text => print(text.replace(/\n$/, ''));
export function* noInput() {}
export const noEnd = () => {};
/** `doorway.open`: a page can't listen, so there is no port. */
export const noDoor = () => 0;
/** `system.language`, `system.platform` */
export const language = () => navigator.language;
export const platform = () => 'web';
/** `zone_offset`, in ms, for a moment in ms since 1970: 0 for one that no calendar has. */
export const utcOffset = ms => 0 - (new Date(ms).getTimezoneOffset() || 0) * 60000;
/** `zone_offset_in`: the same for the clocks of a place, `Europe/Vienna`. Not a number where nobody knows it. */
export const zoneOffset = (zone, ms) => {
  try {
    // `12/28/2026, GMT+01:00`, and `GMT` alone for 0. Browsers also take `+01:00` as a place, and the tables of other systems don't.
    const [, sign, h, m, s] = /GMT(?:(.)(\d+):(\d+):?(\d*))?$/.exec(new Intl.DateTimeFormat('en', { timeZone: /^[a-z]/i.test(zone) ? zone : '-', timeZoneName: 'longOffset' }).format(ms));
    return sign ? (sign === '+' ? 1000 : -1000) * (h * 3600 + m * 60 + +s) : 0;
  } catch { return NaN }
};
/**
 * Calls `travelled` in a turn when this place has other clocks, as after a journey, or another day. Browsers don't tell, so this looks when somebody comes
 * back to the page, and at midnight. How far the clocks are from UTC in winter and in summer tells time zones apart.
 */
export const followClocks = travelled => {
  const start = Date.now(), clocks = () => utcOffset(start) + ' ' + utcOffset(start + 182 * 864e5) + new Date().toDateString();
  let known = clocks(), timer;
  const look = () => {
    clearTimeout(timer);
    timer = setTimeout(look, new Date().setHours(24, 0, 0, 0) - Date.now());
    if (known !== (known = clocks())) turn(travelled);
  };
  for (const what of ['focus', 'visibilitychange']) addEventListener(what, look);
  look();
};
/**
 * `page(title: …)` of the components that are there. `_own` is the title that the page has without them, `_said` the one it has, and `_look` tells that
 * something has changed since then.
 */
export const titles = { _all: [], _own: '', _said: undefined, _look: false };
/** `read` gives the title, or `unknown`. */
export const titled = (o, read) => {
  titles._all.push([o, read]);
  titles._look = true;
};
/** At the end of a turn. */
export const sayTitle = () => {
  if (!titles._look) return;
  titles._look = false;
  titles._all = titles._all.filter(([o]) => o._path >= 0);
  const title = titleIn(top) ?? titles._own;
  if (title !== titles._said) document.title = titles._said = title;
};
/** The title that the components in `within` say. The last one in the order of the tree counts. What it is in comes before a component. */
export const titleIn = within => {
  const said = titles._all.map(([o, read]) => [placeInTree(o, within), read]).filter(([place]) => place).sort(([a], [b]) => byPlace(b, a));
  for (const [, read] of said) {
    const title = read();
    if (title !== unknown) return title;
  }
};
/** Where an instance is in the tree inside of `within`: its place in what it is in, after the place of that. Nothing if it isn't there. */
export const placeInTree = (o, within) => {
  if (o === within) return [];
  const place = o._path >= 0 && o._up && placeInTree(o._up, within);
  return place && [...place, o._up._in.indexOf(o)];
};
export const byPlace = (a, b) => {
  const i = a.findIndex((x, i) => x !== b[i]);
  return i < 0 ? a.length - b.length : a[i] - (b[i] ?? -1);
};
/** `window` */
export const openUrl = url => { if (isExternal(url)) open(url, '_blank', 'noopener') };
/** `haptics.tap`, with the number of a case of `Tap`: ms, with pauses in between. A browser only does it once somebody has touched the page, and complains before. */
export const tapDevice = tap => {
  if (navigator.userActivation?.hasBeenActive !== false) navigator.vibrate?.([10, 20, [15, 60, 25], [30, 60, 30], [30, 50, 30, 50, 30]][tap]);
};
/**
 * `speech.utter`, with a case of `Spoken`: 0 done, 1 unsupported, 2 refused, 3 no_voice, 4 failed. Browsers end long texts early, so they get single sentences,
 * and not every browser tells the end. Some read on when the page is left, or when the program has stopped.
 */
export function* readAloud(text, language) {
  const voices = globalThis.speechSynthesis;
  if (!voices) return 1;
  const how = navigator.userActivation?.hasBeenActive === false ? 2 : yield wait(done => {
    const said = [], main = tag => tag.split(/[-_]/)[0].toLowerCase().replace(/^no$/, 'nb'),
      fits = voice => 2 * (voice.lang.replace('_', '-').toLowerCase() === language.toLowerCase()) + voice.default,
      stop = () => {
        isOver = true, clearInterval(clock), ends.forEach(type => removeEventListener(type, leave)), voices.removeEventListener('voiceschanged', begin), said.length && voices.cancel();
        readings.delete(end);                                         //?GUEST
      },
      end = how => { isOver || (stop(), done(how)) },
      ends = ['pagehide', 'error', 'unhandledrejection'], leave = e => { (e.type === 'pagehide' || stopped._by) && end(0) },
      begin = () => {
        if (resting._speech) return end(0);                           //?GUEST
        const all = voices.getVoices();
        // Some browsers only load them when somebody asks.
        if (said.length || !all.length && !seconds) return;
        const voice = all.filter(voice => main(voice.lang) === main(language)).sort((a, b) => fits(b) - fits(a))[0];
        if (all.length && !voice) return end(3);
        for (const { segment } of Intl.Segmenter ? new Intl.Segmenter(undefined, { granularity: 'sentence' }).segment(text) : [{ segment: text }]) {
          const one = new SpeechSynthesisUtterance(segment);
          one.lang = voice?.lang ?? language, one.voice = voice ?? null;
          one.onstart = () => { hasBegun = true };
          one.onend = () => { one === said.at(-1) && end(0) };
          one.onerror = ({ error }) => end({ 'not-allowed': 2, 'language-unavailable': 3, 'voice-unavailable': 3, canceled: 0, interrupted: 0 }[error] ?? 4);
          said.push(one);
        }
        for (const one of said) voices.speak(one);
      };
    let isOver = false, hasBegun = false, seconds = 0;
    readings.add(end);                                                //?GUEST
    const clock = setInterval(() => {
      seconds++;
      said.length ? (hasBegun ? voices.speaking || voices.pending : seconds <= 10) || end(hasBegun ? 0 : 4) : begin();
    }, 1000);
    // In a turn of its own, because it may be over at once.
    ends.forEach(type => addEventListener(type, leave)), voices.addEventListener('voiceschanged', begin), queueMicrotask(() => isOver || begin());
    return stop;
  });
  if (how === 2) console.warn("speech.refused: the browser doesn't read aloud yet. It does once somebody has pressed something on the page");
  return how;
}
/** What ends each text that is being read, in parts. */
export const readings = new Set;
/** For a part, see `resting`. */
export const restSpeech = rests => {
  resting._speech = rests;
  if (rests) [...readings].forEach(end => end(0));
};
/** Goes on in a turn after this one. */
export function* nextTurn() { yield wait(queueMicrotask) }
/** `vault` of the library's `secrets`: whatever a page can read, every script in it can, so there is no place. By the numbers of its `What`, 3 is unsupported. */
export function* noVault() {
  console.warn('secrets.unsupported: a page has no place that only it can read, so nothing is kept. Let the server answer with a cookie that has `HttpOnly`');   //?DEV
  yield* nextTurn();
  return { $what: 3, $text: '' };
}
/** Tasks that wait with `window.closing()`. In a page they never go on: the browser asks the person, in its own words, as long as there is one. */
export const staying = new Set;
export const askBefore = e => { e.preventDefault(), e.returnValue = true };
export function* stayOpen() {
  yield t => {
    staying.add(t);
    addEventListener('beforeunload', askBefore);
    return () => { staying.delete(t) && !staying.size && removeEventListener('beforeunload', askBefore) };
  };
}
export const closeWindow = () => {
  // The program has decided. If the browser doesn't let it close the page, somebody else may still want to.
  removeEventListener('beforeunload', askBefore);
  close();
  setTimeout(() => staying.size && addEventListener('beforeunload', askBefore), 1000);
};
/**
 * `window.keep_awake`: waits as long as the screen stays on. A browser ends that when the page is hidden, so it is asked again when it is back. Cases of `NotAwake`:
 * 0 unsupported, 1 refused
 */
export function* keepAwake() {
  const { wakeLock } = navigator;
  if (!wakeLock) return 0;
  return yield wait(done => {
    let lock, isOver = false;
    const stop = () => { isOver = true, document.removeEventListener('visibilitychange', ask), lock?.release() },
      end = () => { document.hidden || isOver || (stop(), done(1)) },
      ask = async () => {
        if (document.hidden) return;
        try {
          const got = await wakeLock.request();
          if (isOver) return got.release();
          lock = got;
          got.addEventListener('release', end);
        } catch { end() }
      };
    document.addEventListener('visibilitychange', ask), ask();
    return stop;
  });
}
/** `open_window`: a page is one window, and shows what is in the others itself. */
export const noWindows = () => false;

/** `window.menu_choice`: the bar of the system belongs to the browser. */
export function* noMenus() {}
/** `window.set_full_screen`. Browsers only do it right after a press. */
export function* fillScreen(on) {
  const pressed = navigator.userActivation?.isActive !== false, is = () => !!document.fullscreenElement;
  if (is() !== on) {
    const done = yield* settled((async () => on ? document.documentElement.requestFullscreen() : document.exitFullscreen())());
    if (done._tag && !pressed) console.warn("window.refused: the browser didn't fill the screen. It does right after a press");
  }
  return is() === on;
}
/** Bytes as a text of as many characters. A call can't have any number of arguments. */
export const charsOf = bytes => {
  let text = '';
  for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.slice(i, i + 8192));
  return text;
};
/** `image.bytes`: an address for a picture, the same for the same bytes, which nobody has to give back. Browsers look at the bytes to find out what it is; only SVG needs its name. */
export const imageFrom = bytes => `data:image/${bytes[0] === 60 ? 'svg+xml' : 'png'};base64,${btoa(charsOf(bytes))}`;
