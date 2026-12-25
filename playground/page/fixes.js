// What a fix changes, in as few words as possible: the lines that are different, with what goes and what comes.

/** @typedef {{ from: number, to: number, text: string }} Edit */
/** @typedef {{ kind: 'same' | 'gone' | 'new', text: string }} Part */

/** Letters around a change. */
const AROUND = 28;
/** Changes that are shown. */
const MOST = 3;

/**
 * @param {string} text @param {Edit[]} edits In any order.
 * @returns {{ lines: Part[][], more: number }} `more` is how many other lines are changed.
 */
export const preview = (text, edits) => {
  /** Edits that touch the same line. @type {Edit[][]} */
  const groups = [];
  let end = -1;
  for (const edit of [...edits].sort((a, b) => a.from - b.from)) {
    if (groups.length && edit.from <= end) groups[groups.length - 1].push(edit);
    else groups.push([edit]);
    const next = text.indexOf('\n', edit.to);
    end = next < 0 ? text.length : next;
  }
  return { lines: groups.slice(0, MOST).map(group => line(text, group)), more: Math.max(groups.length - MOST, 0) };
};

/** @param {string} text @param {Edit[]} edits @returns {Part[]} */
const line = (text, edits) => {
  const parts = /** @type {Part[]} */ ([]), first = edits[0].from, last = edits[edits.length - 1].to;
  const start = text.lastIndexOf('\n', first - 1) + 1, stop = text.indexOf('\n', last);
  /** @param {Part['kind']} kind @param {string} text */
  const add = (kind, text) => {
    if (text) parts.push({ kind, text });
  };
  const before = text.slice(start, first).trimStart(), after = text.slice(last, stop < 0 ? text.length : stop).trimEnd();
  add('same', before.length > AROUND ? `…${before.slice(-AROUND)}` : before);
  let at = first;
  for (const { from, to, text: put } of edits) {
    const between = text.slice(at, from);
    add('same', between.length > 2 * AROUND ? `${between.slice(0, AROUND)}…${between.slice(-AROUND)}` : between);
    add('gone', short(text.slice(from, to)));
    add('new', short(put));
    at = to;
  }
  add('same', after.length > AROUND ? `${after.slice(0, AROUND)}…` : after);
  return parts;
};

/** One line, however many there are. @param {string} text */
const short = text => {
  const lines = text.split('\n').map(line => line.trim()).filter(Boolean), all = lines.length > 1 ? `${lines[0]} … ${lines.at(-1)}` : lines[0] ?? (text.includes('\n') ? '↵' : text);
  // Spaces at the ends matter if the change is in the middle of a line.
  const whole = lines.length > 1 || text.includes('\n') ? all : text;
  return whole.length > 80 ? `${whole.slice(0, 50)}…${whole.slice(-28)}` : whole;
};
