// Which entries of a list fit what somebody types. The language server has the same rules in `fuzzy.rs`, so the list doesn't change when its answer comes.

/** @param {string} letter */
const isBetween = letter => letter === '_' || letter === ' ' || letter === '.';

/**
 * Finds the typed letters in a name: each has to be at the start of a word, or right after the one before. Gives the places of them, or nothing if they aren't there.
 * @param {string} typed @param {string} name
 * @returns {number[] | undefined}
 */
export const lettersIn = (typed, name) => {
  if (!typed) return [];
  const small = name.toLowerCase(), wanted = [...typed.toLowerCase()].filter(letter => !isBetween(letter));
  if (small.length === name.length && small.startsWith(typed.toLowerCase())) return Array.from(typed, (_, i) => i);
  /** What is there without the letters between words, and whether a word begins with it. */
  const letters = /** @type {{ letter: string, at: number, isStart: boolean }[]} */ ([]);
  for (let at = 0, before = '_'; at < name.length; before = name[at++]) {
    const letter = name[at];
    if (isBetween(letter)) continue;
    const isStart = isBetween(before) || /\p{Lu}/u.test(letter) && !/\p{Lu}/u.test(before) || /\p{N}/u.test(letter) && !/\p{N}/u.test(before);
    letters.push({ letter: letter.toLowerCase(), at, isStart });
  }
  /** Places that lead to nothing, so that nobody looks twice. @type {Set<number>} */
  const vain = new Set;
  /** The best way from here on: letters in a row say more than the same ones here and there. @param {number} i In `wanted`. @param {number} from In `letters`. @returns {{ worth: number, places: number[] } | undefined} */
  const best = (i, from) => {
    if (i === wanted.length) return { worth: 0, places: [] };
    const key = i * (letters.length + 1) + from;
    if (vain.has(key)) return;
    let found;
    for (let j = from; j < letters.length; j++) {
      const isNext = i > 0 && j === from;
      if (letters[j].letter !== wanted[i] || !letters[j].isStart && !isNext) continue;
      const rest = best(i + 1, j + 1), worth = (isNext ? 15 : j ? 5 : 30) + (rest?.worth ?? 0);
      if (rest && (!found || worth > found.worth)) found = { worth, places: [letters[j].at, ...rest.places] };
    }
    if (!found) vain.add(key);
    return found;
  };
  return wanted.length > 40 ? undefined : best(0, 0)?.places;
};

/**
 * The entries that fit, in the order of the server: those that begin with what is typed, then those that begin with its other case, then the rest.
 * @template {{ searched: string }} T
 * @param {T[]} entries @param {string} typed
 * @returns {{ entry: T, places: number[] }[]}
 */
export const fitting = (entries, typed) => {
  const small = typed.toLowerCase(), groups = /** @type {{ entry: T, places: number[] }[][]} */ ([[], [], []]);
  for (const entry of entries) {
    const places = lettersIn(typed, entry.searched);
    if (places) groups[entry.searched.startsWith(typed) ? 0 : entry.searched.toLowerCase().startsWith(small) ? 1 : 2].push({ entry, places });
  }
  return groups.flat();
};
