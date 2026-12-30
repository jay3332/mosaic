// `files`: folders, parts of files, and what the person chooses or drops. `service.js` has the functions for whole files, and `outside.js` what tests have.
import { noBytes } from './bytes.js';
import { foldersAbove, altered, hasPath, fileResult, finish, inside, isFolder, later, noFile, pathOf } from './outside.js';
import { changing, fileChanged, fileError, chosenHere, inFolder, isGiven, nextTurn, removeFile, settled, stepsOf, withFile, wroteFile } from './service.js';
import { wait } from './task.js';
import { compareText } from './text.js';
import { share } from './value.js';

/** A `File` of the std. A folder has no time on the web, and `a/..` no name. */
export const fileOf = (path, size, time) => ({ $path: path, $name: path.split('/').findLast(step => step && step !== '.')?.replace(/^\.\.$/, '') ?? '', $size: BigInt(size ?? 0), $changed: time === undefined ? undefined : { $ms: time }, $is_folder: size === undefined });
export const describeFile = async (path, handle) => {
  const file = handle.kind === 'file' ? await handle.getFile() : undefined;
  return fileOf(path, file?.size, file?.lastModified);
};
/** The path of something in a folder. Where paths begin, that is its name. */
export const childPath = (folder, name) => stepsOf(folder).length || folder[0] === '/' ? folder.replace(/\/?$/, '/') + name : name;
export const byName = (a, b) => compareText(a.$name, b.$name);
/** Something at its place: the handle of a file or a folder. */
export const handleIn = (folder, name) => name ? folder.getFileHandle(name).catch(e => {
  if (e.name === 'TypeMismatchError') return folder.getDirectoryHandle(name);
  throw e;
}) : folder;
export const failedWith = message => ({ message });
export const TOO_LARGE = 'a part of a file can have 2 GB at most';
export const LARGEST = 2147483647;

export const describeAt = path => inFolder(path, false, async (folder, name) => describeFile(path, await handleIn(folder, name)));
export function* fileEntry(path) {
  const file = yield* settled(describeAt(path));
  // What seems to be in a file isn't there.
  if (file._tag) file._0 = file._0.name === 'TypeMismatchError' ? { _tag: 0 } : fileError(file._0);
  return file;
}
/** `files.whole_path` */
export function* noWholePath() {
  yield* nextTurn();
  return { _tag: 1, _0: { _tag: 2, _0: 'a page has no paths that other code can open' } };
}
export const fileEntries = path => withFile(path, false, async (folder, name) => {
  const place = await handleIn(folder, name), all = [];
  if (place.kind === 'file') throw failedWith("this isn't a folder");
  for await (const [name, handle] of place.entries()) all.push(describeFile(childPath(path, name), handle).catch(() => {}));
  // One that is gone meanwhile isn't there.
  return (await Promise.all(all)).filter(file => file).sort(byName);
});
/** `from` and `to` are BigInts. With `whole`, the part ends behind its last line break, or behind the next one when there is none. */
export const readPartOf = (path, from, to, whole) => withFile(path, false, async (folder, name) => {
  const file = await (await folder.getFileHandle(name)).getFile(), start = Math.max(Number(from), 0), count = Number(to) - start;
  if (count > LARGEST) throw failedWith(TOO_LARGE);
  if (count <= 0) return noBytes;
  const read = async (from, to) => new Uint8Array(await file.slice(from, to).arrayBuffer());
  const part = await read(start, start + count), last = part.lastIndexOf(10) + 1;
  if (!whole || !last && part.length < count) return part;
  if (last) return part.subarray(0, last);
  const parts = [part];
  for (let at = start + count, end = 0, more; !end && (more = await read(at, at += 65536)).length;) parts.push((end = more.indexOf(10) + 1) ? more.subarray(0, end) : more);
  return new Uint8Array(await new Blob(parts).arrayBuffer());
});
/** Only one page of the site at a time does this, so that nobody else changes the same in between. */
export const oneAtATime = f => navigator.locks.request('new files', f);
export function* appendFile(path, data) {
  // As in `writeFile`.
  share(data);
  return yield* withFile(path, true, (folder, name) => oneAtATime(async () => {
    const handle = await folder.getFileHandle(name, { create: true }), { size } = await handle.getFile(), file = await handle.createWritable({ keepExistingData: true });
    await file.write({ type: 'write', position: size, data });
    await file.close();
    wroteFile(path, await handle.getFile());
  }));
}
export const copyInto = async (from, folder, name) => {
  if (from.kind === 'file') {
    const file = await (await folder.getFileHandle(name, { create: true })).createWritable();
    await file.write(await from.getFile());
    return file.close();
  }
  const to = await folder.getDirectoryHandle(name, { create: true });
  for await (const [name, handle] of from.entries()) await copyInto(handle, to, name);
};
/** This page has changed what is at a path and in it, so what it knew of files there is old. */
export const forget = path => {
  const place = stepsOf(path).join('/');
  for (const known of changing._known.keys()) if (known === place || known.startsWith(place + '/')) changing._known.delete(known);
};
/** Makes a folder, moves, copies, or moves over a file: 0, 1, 2 and 3. */
export function* alterFiles(change, from, to) {
  if (!change) return yield* withFile(from, true, async (folder, name) => {
    if (name) await folder.getDirectoryHandle(name, { create: true }).catch(e => { throw e.name === 'TypeMismatchError' ? { name: 'AlreadyExists' } : e });
  });
  const source = yield* fileEntry(from);
  if (source._tag) return source;
  const place = yield* fileEntry(to), isFolder = source._0.$is_folder, old = stepsOf(from), steps = stepsOf(to);
  const replaces = change === 3 && !place._tag && !isFolder && !place._0.$is_folder;
  if (!place._tag && !replaces) return { _tag: 1, _0: { _tag: 3 } };
  if (replaces && old.join('/') === steps.join('/')) return { _tag: 0, _0: undefined };
  const intoItself = `a folder can't be ${change === 2 ? 'copied' : 'moved'} into itself`;
  if (isFolder && old.every((step, i) => step === steps[i])) return { _tag: 1, _0: { _tag: 2, _0: intoItself } };
  const done = yield* withFile(to, true, (folder, name) => oneAtATime(async () => {
    // Another page may have been faster.
    if (!replaces && await handleIn(folder, name).then(() => true, e => e.name !== 'NotFoundError')) throw { name: 'AlreadyExists' };
    const there = await inFolder(from, false, handleIn);
    // One folder has several paths when the person has chosen it and one around it. Handles that can't tell are never written to.
    if (isFolder && await there.resolve?.(folder)) throw failedWith(intoItself);
    // A file is there when all of it is written. Others see a folder while it is copied, because not every browser can give one another name when it is complete.
    try {
      await copyInto(there, folder, name);
    } catch (e) {
      if (!replaces) await folder.removeEntry(name, { recursive: true }).catch(() => {});
      throw e;
    }
    wroteFile(to), forget(to);
  }));
  if (done._tag || change === 2) return done;
  // The old one goes only when the new one is complete.
  let why;
  const remove = path => withFile(path, false, async (folder, name) => {
    await folder.removeEntry(name, { recursive: true }).catch(e => { throw why = e });
    wroteFile(path), forget(path);
  });
  const gone = isFolder ? yield* remove(from) : yield* removeFile(from);
  if (!gone._tag) return gone;
  // Without permission nothing was removed, so all is as it was. Otherwise a part of the old folder can be gone.
  if (isFolder && why?.name !== 'NotAllowedError') return { _tag: 1, _0: { _tag: 2, _0: `the folder was copied, but the old one can't be removed: ${why?.message}` } };
  if (!replaces) yield* remove(to);
  return gone;
}
/** Waits until a file has another size or time. Of what the person has chosen nobody tells a page, so it looks once a second. */
export function* fileDiffers(path, isKnown, size, time) {
  if (!isKnown && !isGiven(path)) return yield* fileChanged(path);
  const place = stepsOf(path).join('/'), known = changing._known;
  // As `knowFile` has it.
  const look = () => describeAt(path).then(file => `${file.$changed?.$ms ?? -Infinity} ${file.$size}`, () => '');
  yield wait(done => {
    let timer;
    const again = async () => {
      const now = await look();
      if (timer === null) return;
      if (!isKnown && !known.has(place)) known.set(place, now);
      if (now === (isKnown ? `${time} ${size}` : known.get(place))) return timer = setTimeout(again, isGiven(path) ? 1000 : 250);
      known.set(place, now), done();
    };
    again();
    return () => { clearTimeout(timer), timer = null };
  });
}

// What the person gives to the page. It has made-up paths, `chosen/3/cat.png`, as long as the page is there. Some browsers have handles, which can be written to.
// The others only give what is there at that moment, and that gets handles which can do as much.
export const refuseToWrite = async () => { throw { name: 'NotAllowedError' } };
export const handleOf = file => ({ kind: 'file', name: file.name, getFile: async () => file, createWritable: refuseToWrite });
export const folderOf = (name, all) => {
  const find = kind => async (name, options) => {
    const handle = all.get(name);
    if (!handle) throw { name: options?.create ? 'NotAllowedError' : 'NotFoundError' };
    if (handle.kind !== kind) throw { name: 'TypeMismatchError' };
    return handle;
  };
  const removeEntry = async (name, options) => (all.get(name).remove ?? refuseToWrite).call(all.get(name), options);
  return { kind: 'directory', name, _in: all, getFileHandle: find('file'), getDirectoryHandle: find('directory'), entries: () => all, removeEntry };
};
/** Gives paths to handles, and `File`s for them. One that can't be read is left out. */
export const putChosen = async handles => (await Promise.all(handles.map(handle => {
  const number = `${chosenHere.size + 1}`;
  chosenHere.set(number, folderOf('', new Map([[handle.name, handle]])));
  return describeFile(`chosen/${number}/${handle.name}`, handle).catch(() => {});
}))).filter(file => file);
/** Asks with a dialog that gives handles. Nothing where there is none, and an empty list when the person closes it. */
export function* askFor(dialog, options) {
  if (!globalThis[dialog]) return;
  const chosen = yield* settled((async () => globalThis[dialog](options))());
  return !chosen._tag ? [chosen._0].flat() : chosen._0.name === 'AbortError' ? [] : undefined;
}
export function* askInput(options) {
  const input = document.createElement('input');
  Object.assign(input, { type: 'file' }, options);
  return yield wait(done => {
    input.onchange = () => done([...input.files]);
    input.oncancel = () => done([]);
    input.click();
  });
}
/** Lets the person choose files. `types` are endings of names, without the dot. */
export function* openFiles(types, many) {
  const endings = types.map(t => '.' + t);
  const handles = yield* askFor('showOpenFilePicker', { multiple: many, types: endings.length ? [{ accept: { '*/*': endings } }] : [] });
  return (yield* settled(putChosen(handles ?? (yield* askInput({ accept: endings.join(), multiple: many })).map(handleOf))))._0;
}
/** Lets the person choose a folder, or where a file is to be. */
export function* pickPlace(name, isFolder) {
  const handles = isFolder ? (yield* askFor('showDirectoryPicker', {})) ?? foldersFrom(yield* askInput({ webkitdirectory: true })) : yield* askFor('showSaveFilePicker', { suggestedName: name });
  return (yield* settled(putChosen(handles ?? [])))._0;
}
/** The folder with these files, whose paths begin with its name. */
export const foldersFrom = files => {
  const top = new Map;
  for (const file of files) {
    let at = top;
    for (const step of file.webkitRelativePath.split('/').slice(0, -1)) {
      if (!at.has(step)) at.set(step, folderOf(step, new Map));
      at = at.get(step)._in;
    }
    at.set(file.name, handleOf(file));
  }
  return [...top.values()];
};
/** Everything in something that was dropped, for browsers without handles. */
export const handleFrom = async entry => {
  const ask = (of, what) => new Promise((done, refused) => of[what](done, refused));
  if (entry.isFile) return handleOf(await ask(entry, 'file'));
  const all = new Map, reader = entry.createReader();
  // It gives some of them each time, and none at the end. What can't be read is left out.
  for (let some; (some = await ask(reader, 'readEntries')).length;) for (const one of some) await handleFrom(one).then(handle => all.set(one.name, handle), () => {});
  return folderOf(entry.name, all);
};
/** What is dropped, as the std's `DropItem`. Browsers only tell what it is during the event. */
export const droppedItems = async data => {
  const text = data.getData('text/plain'), handles = [];
  for (const item of data.items) if (item.kind === 'file') {
    const file = item.getAsFile(), entry = item.webkitGetAsEntry?.(), plain = async () => entry?.isDirectory ? handleFrom(entry) : file && handleOf(file);
    handles.push((item.getAsFileSystemHandle ? item.getAsFileSystemHandle().then(handle => handle ?? plain(), plain) : plain()).catch(() => {}));
  }
  const files = (await putChosen((await Promise.all(handles)).filter(handle => handle))).map(file => ({ _tag: 1, _0: file }));
  return text ? [{ _tag: 0, _0: text }, ...files] : files;
};

// In tests
export const testFile = path => {
  const place = pathOf(path), data = inside._files.get(place);
  return fileOf(path, data?.length, data && inside._times.get(place));
};
export function* testEntry(path) { return yield later(hasPath(pathOf(path)) ? fileResult(testFile(path)) : { _tag: 1, _0: { _tag: 0 } }) }
export function* testWholePath(path) {
  const place = pathOf(path), above = foldersAbove(place), file = above.find(p => inside._files.has(p));
  if (file !== undefined) return yield later({ _tag: 1, _0: { _tag: 2, _0: `"${file}" is a file, not a folder` } });
  for (const folder of above) inside._folders.add(folder);
  return yield later(fileResult('/' + place));
}
export function* testEntries(path) {
  const place = pathOf(path);
  if (inside._files.has(place)) return yield later({ _tag: 1, _0: { _tag: 2, _0: `"${path}" is a file` } });
  if (!isFolder(place)) return yield later(noFile(place));
  const names = [...inside._folders, ...inside._files.keys()].filter(p => p && foldersAbove(p).at(-1) === place).map(p => p.split('/').pop());
  return yield later(fileResult(names.map(name => testFile(childPath(path, name))).sort(byName)));
}
export function* testReadPart(path, from, to, whole) {
  const data = inside._files.get(path = pathOf(path)), start = Math.max(Number(from), 0);
  if (!data) return yield later(noFile(path));
  if (Number(to) - start > LARGEST) return yield later({ _tag: 1, _0: { _tag: 2, _0: TOO_LARGE } });
  let end = Math.min(Math.max(Number(to), 0), data.length);
  if (whole && start < end) {
    const last = data.lastIndexOf(10, end - 1);
    end = last < start ? data.indexOf(10, end) + 1 || data.length : last + 1;
  }
  return yield later(fileResult(data.slice(start, end)));
}
export function* testAlter(change, from, to) {
  const old = pathOf(from), place = change ? pathOf(to) : old, no = (tag, why) => ({ _tag: 1, _0: { _tag: tag, _0: why } });
  if (!change && isFolder(old)) return yield later(fileResult());
  if (change && !hasPath(old)) return yield later(no(0));
  if (change === 3 && place === old && !isFolder(old)) return yield later(fileResult());
  if (hasPath(place) && (change !== 3 || isFolder(place) || isFolder(old))) return yield later(no(3));
  if (change && isFolder(old) && (place + '/').startsWith(old + '/')) return yield later(no(2, `a folder can't be ${change === 2 ? 'copied' : 'moved'} into itself`));
  const file = foldersAbove(place).find(p => inside._files.has(p));
  if (file !== undefined) return yield later(no(2, `"${file}" is a file, not a folder`));
  for (const p of foldersAbove(place)) inside._folders.add(p);
  if (!change) inside._folders.add(place);
  const isIn = p => change && (p === old || p.startsWith(old + '/')), there = p => place + p.slice(old.length);
  for (const p of [...inside._folders].filter(isIn)) {
    inside._folders.add(there(p));
    if (change !== 2) inside._folders.delete(p);
  }
  for (const [p, data] of [...inside._files].filter(([p]) => isIn(p))) {
    inside._files.set(there(p), data), inside._times.set(there(p), change === 2 ? inside._passed : inside._times.get(p));
    if (change !== 2) inside._files.delete(p);
  }
  altered();
  return yield later(fileResult());
}
export function* testDiffers(path, isKnown, size, time) {
  const isSame = () => {
    const place = pathOf(path), file = testFile(path);
    return hasPath(place) && file.$size === size && (file.$changed?.$ms ?? -Infinity) === time;
  };
  // Nobody else is there who could change something.
  if (isKnown && !isSame()) return yield later();
  yield wait(done => {
    const look = () => { isSame() || (inside._follow.delete(look), finish(done)) };
    if (isKnown) inside._follow.add(look);
    return () => inside._follow.delete(look);
  });
}
