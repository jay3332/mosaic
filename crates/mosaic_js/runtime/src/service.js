// Services of the platform. What takes time is a generator, used as `yield* send(request)`; cancelling its task stops the operation.
import { setContext } from './env.js';
import { isExternal } from './router.js';
import { wait } from './task.js';
import { fromBytes } from './text.js';
import { turn } from './tree.js';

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

/** `http.send`, with cases of the std's `HttpError`: 0 offline, 1 timeout, 2 status, 3 failed */
export function* send(request) {
  const abort = new AbortController, read = async () => {
    const method = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD'][request.$method];
    const answer = await fetch(request.$url, {
      method,
      headers: [...request.$headers],
      body: request.$body && method !== 'GET' && method !== 'HEAD' ? request.$body : undefined,
      signal: AbortSignal.any([abort.signal, AbortSignal.timeout(Math.min(Math.max(request.$timeout, 0), 4294967295))]),
    });
    return [answer, await answer.text()];
  };
  const { _tag: failed, _0: value } = yield wait(done => {
    read().then(value => done({ _tag: 0, _0: value }), error => done({ _tag: 1, _0: error }));
    return () => abort.abort();
  });
  if (failed) return { _tag: 1, _0: value.name === 'TimeoutError' ? { _tag: 1 } : navigator.onLine ? { _tag: 3, _0: value.message } : { _tag: 0 } };
  const [answer, body] = value;
  return answer.ok ? { _tag: 0, _0: { $status: answer.status, $headers: new Map(answer.headers), $body: body } } : { _tag: 1, _0: { _tag: 2, _0: answer.status, _1: body } };
}

// `storage`. What is written goes to the browser once for many changes in a row: after the event, when something is read, or when the page is left. Nobody can
// tell. Where the browser forbids it, values last as long as the page.
export const kept = new Map;
/** `_v` is the cell of `storage.problem`: a case of the std's `StorageProblem`, 0 full or 1 refused. `_problem` is what is so already, before the turn. */
export const keeping = { _timer: 0, _v: undefined, _subs: undefined, _problem: undefined };
export const storageHere = () => keeping;
export const getKept = key => {
  if (keeping._timer) keepNow();
  try {
    return localStorage.getItem(key) ?? undefined;
  } catch {
    return kept.get(key);
  }
};
export const setKept = (key, value) => {
  kept.set(key, value);
  if (!keeping._timer) keeping._timer = setTimeout(keepNow), addEventListener('pagehide', keepNow);
};
export const removeKept = key => setKept(key);
export const keepNow = () => {
  clearTimeout(keeping._timer);
  keeping._timer = 0;
  const before = keeping._problem;
  keeping._problem = undefined;
  kept.forEach((value, key) => {
    try {
      value === undefined ? localStorage.removeItem(key) : localStorage.setItem(key, value);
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
  queueMicrotask(() => turn(() => setContext(keeping, keeping._problem)));
};

// `files`: the private file system of the site. Cases of the std's `FileError`: 0 not_found, 1 denied, 2 failed
export const fileError = e => e.name === 'NotFoundError' || e.name === 'TypeMismatchError' ? { _tag: 0 } : e.name === 'NotAllowedError' || e.name === 'NoModificationAllowedError' ? { _tag: 1 } : { _tag: 2, _0: e.message };
/** Runs `f(folder, name)` with the folder that holds something, and gives a `Result`. */
export function* withFile(path, create, f) {
  const steps = path.split('/').filter(s => s && s !== '.'), name = steps.pop();
  const result = yield* settled((async () => {
    let folder = await navigator.storage.getDirectory();
    for (const step of steps) folder = await folder.getDirectoryHandle(step, { create });
    return f(folder, name);
  })());
  if (result._tag) result._0 = fileError(result._0);
  return result;
}
export const readBytes = path => withFile(path, false, async (folder, name) => [...new Uint8Array(await (await (await folder.getFileHandle(name)).getFile()).arrayBuffer())]);
export function* readText(path) {
  const result = yield* readBytes(path);
  if (result._tag) return result;
  const text = fromBytes(result._0);
  return text === undefined ? { _tag: 1, _0: { _tag: 2, _0: 'the file is not text' } } : { _tag: 0, _0: text };
}
/** `data` is text or bytes. */
export const writeFile = (path, data) => withFile(path, true, async (folder, name) => {
  const file = await (await folder.getFileHandle(name, { create: true })).createWritable();
  await file.write(typeof data === 'string' ? data : new Uint8Array(data));
  await file.close();
});
export const removeFile = path => withFile(path, false, (folder, name) => folder.removeEntry(name, { recursive: true }));
/** Names in a folder, in order. */
export const listFiles = path => withFile(path, false, async (folder, name) => {
  const names = [];
  for await (const entry of (name ? await folder.getDirectoryHandle(name) : folder).keys()) names.push(entry);
  return names.sort();
});
/** What is in files, as the std's `DropItem`. */
export const readFiles = files => Promise.all(Array.from(files, async file => ({ _tag: 1, _0: file.name, _1: [...new Uint8Array(await file.arrayBuffer())] })));
/** Lets the user choose files. `types` are endings of names, without the dot. */
export function* openFiles(types, many) {
  const input = document.createElement('input');
  Object.assign(input, { type: 'file', accept: types.map(t => '.' + t).join(), multiple: many });
  const files = yield wait(done => {
    input.onchange = () => done(input.files);
    input.oncancel = () => done([]);
    input.click();
  });
  const read = yield* settled(readFiles(files));
  return read._tag ? [] : read._0;
}
/** Hands a file to the user, who gets it in the folder for downloads or is asked where to put it. The page isn't told. */
export const saveFile = (name, data, type = 'application/octet-stream') => {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([typeof data === 'string' ? data : new Uint8Array(data)], { type }));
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
/** Opens the system's sheet for sharing, or copies the text where there is none. False when the user changed their mind. */
export function* shareWith(text, title, url) {
  const done = yield* settled((async () => navigator.share ? navigator.share({ title, text, url: url || undefined }) : navigator.clipboard.writeText([text, url].filter(s => s).join('\n')))());
  return !done._tag;
}

/** `log.info` and `print` */
export const print = message => console.log(message);
/** `system.language`, `system.platform` */
export const language = () => navigator.language;
export const platform = () => 'web';
/** `clock.utc_offset`, in ms, for a moment in ms since 1970. */
export const utcOffset = ms => 0 - new Date(ms).getTimezoneOffset() * 60000;
/** `window` */
export const setTitle = title => { document.title = title };
export const openUrl = url => { if (isExternal(url)) open(url, '_blank', 'noopener') };
export const closeWindow = () => close();
/** `image.bytes`: an address for a picture, the same for the same bytes, which nobody has to give back. Browsers look at the bytes to find out what it is; only SVG needs its name. */
export const imageFrom = bytes => `data:image/${bytes[0] === 60 ? 'svg+xml' : 'png'};base64,${btoa(bytes.reduce((s, b) => s + String.fromCharCode(b), ''))}`;
