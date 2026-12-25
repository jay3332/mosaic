// What stays in this browser: the programs that somebody has written, and how the page looks. Each program is an entry of its own. If one is open in two
// tabs, `main.js` sees to it that neither overwrites what was written in the other.
const PREFIX = 'mosaic-playground:';
/** The oldest ones go. */
const MOST = 50;

/** `isForeign`: it came from a link, and nobody has wanted to run it yet. @typedef {{ id: string, title: string, text: string, time: number, isForeign?: boolean }} Kept */

/** Where the browser forbids it, things last as long as the page. @type {Map<string, string>} */
const memory = new Map;

/** @param {string} name @returns {string | undefined} */
export const getItem = name => {
  try {
    return localStorage.getItem(PREFIX + name) ?? memory.get(name);
  } catch {
    return memory.get(name);
  }
};
/** Gives whether it stays when the page is closed. @param {string} name @param {string | undefined} value */
export const setItem = (name, value) => {
  try {
    if (value === undefined) localStorage.removeItem(PREFIX + name);
    else localStorage.setItem(PREFIX + name, value);
    memory.delete(name);
    return true;
  } catch {
    if (value === undefined) memory.delete(name);
    else memory.set(name, value);
    return false;
  }
};
export const names = () => {
  const all = new Set(memory.keys());
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const name = localStorage.key(i);
      if (name?.startsWith(PREFIX)) all.add(name.slice(PREFIX.length));
    }
  } catch {}
  return [...all];
};

/** @param {string} id @returns {Kept | undefined} */
export const getProgram = id => {
  try {
    const { title, text, time, isForeign } = JSON.parse(getItem(`program:${id}`) ?? '');
    if (typeof title === 'string' && typeof text === 'string' && Number.isFinite(time)) return { id, title, text, time, isForeign: isForeign === true || undefined };
  } catch {} // Somebody else has written it.
};
/** The newest one first. */
export const getPrograms = () => names().filter(name => name.startsWith('program:')).flatMap(name => getProgram(name.slice(8)) ?? []).sort((a, b) => b.time - a.time);
/** @param {Kept} program */
export const keepProgram = ({ id, ...rest }) => {
  const isNew = getItem(`program:${id}`) === undefined, isKept = setItem(`program:${id}`, JSON.stringify(rest));
  if (isNew) for (const old of getPrograms().slice(MOST)) dropProgram(old.id);
  return isKept;
};
/** @param {string} id */
export const dropProgram = id => setItem(`program:${id}`, undefined);
export const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
