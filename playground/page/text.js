// What the editor does to texts, without anything of the browser.

/**
 * A replacement in a text, and what is selected after it.
 * @typedef {{ from: number, to: number, text: string, start: number, end: number }} Change
 */

/** Spaces of one level. The formatter uses as many. */
export const STEP = 2;
const pairs = /** @type {Record<string, string>} */ ({ '(': ')', '[': ']', '{': '}', '"': '"' });

/**
 * What is between two texts: the smallest piece that is different. Between equal letters nobody can see which one is new, but the caret is right behind it.
 * @param {string} old @param {string} now @param {number} [caret] In the new text.
 */
export const difference = (old, now, caret = now.length) => {
  const most = Math.min(old.length, now.length), after = now.length - caret;
  let from = 0, same = after <= most && old.endsWith(now.slice(caret)) ? after : 0;
  while (from < most - same && old.charCodeAt(from) === now.charCodeAt(from)) from++;
  while (same < most - from && old.charCodeAt(old.length - 1 - same) === now.charCodeAt(now.length - 1 - same)) same++;
  return { from, to: old.length - same, text: now.slice(from, now.length - same) };
};

/** Where the line of a place begins. @param {string} text @param {number} at */
export const lineStart = (text, at) => text.lastIndexOf('\n', at - 1) + 1;
/** Where it ends, before the line break. @param {string} text @param {number} at */
export const lineEnd = (text, at) => {
  const end = text.indexOf('\n', at);
  return end < 0 ? text.length : end;
};
/** @param {string} line */
const indentOf = line => /^[ \t]*/.exec(line)?.[0] ?? '';

/**
 * Changes each line that is touched by the selection, and keeps the same text selected.
 * @param {string} text @param {number} start @param {number} end
 * @param {(line: string, i: number) => { at: number, drop: number, put: string } | undefined} change Where in the line something goes away, how much, and what comes there.
 * @returns {Change | undefined}
 */
const changeLines = (text, start, end, change) => {
  // A selection that ends at the beginning of a line doesn't touch it.
  const from = lineStart(text, start), to = lineEnd(text, end > start && text[end - 1] === '\n' ? end - 1 : end);
  let place = from, first = start, last = end, isDifferent = false;
  const lines = text.slice(from, to).split('\n').map((line, i) => {
    const what = change(line, i), at = place + (what?.at ?? 0);
    place += line.length + 1;
    if (!what) return line;
    isDifferent = true;
    const { drop, put } = what;
    /** @param {number} old @param {number} now */
    const move = (old, now) => old < at || old === at && !put ? now : now - Math.min(drop, old - at) + put.length;
    // At the very beginning of the first line the selection keeps what is put there.
    if (start !== end && start === at) last = move(end, last);
    else [first, last] = [move(start, first), move(end, last)];
    return line.slice(0, what.at) + put + line.slice(what.at + drop);
  });
  if (isDifferent) return { from, to, text: lines.join('\n'), start: first, end: last };
};

/** Tab. @param {string} text @param {number} start @param {number} end @returns {Change | undefined} */
export const indent = (text, start, end) => {
  if (text.slice(start, end).includes('\n')) return changeLines(text, start, end, line => line.trim() ? { at: 0, drop: 0, put: ' '.repeat(STEP) } : undefined);
  const put = ' '.repeat(STEP - (start - lineStart(text, start)) % STEP);
  return { from: start, to: end, text: put, start: start + put.length, end: start + put.length };
};

/** Shift and Tab. @param {string} text @param {number} start @param {number} end */
export const outdent = (text, start, end) => changeLines(text, start, end, line => {
  const drop = line[0] === '\t' ? 1 : Math.min(indentOf(line).length, STEP);
  return drop ? { at: 0, drop, put: '' } : undefined;
});

/** Makes comments of the lines, or code again if all of them are comments. @param {string} text @param {number} start @param {number} end */
export const comment = (text, start, end) => {
  const lines = text.slice(lineStart(text, start), lineEnd(text, end > start && text[end - 1] === '\n' ? end - 1 : end)).split('\n'), full = lines.filter(line => line.trim());
  if (!full.length) return;
  if (full.every(line => /^\s*\/\/(?![/!])/.test(line))) return changeLines(text, start, end, line => {
    const at = indentOf(line).length;
    return line.trim() ? { at, drop: line[at + 2] === ' ' ? 3 : 2, put: '' } : undefined;
  });
  const at = Math.min(...full.map(line => indentOf(line).length));
  return changeLines(text, start, end, line => line.trim() ? { at, drop: 0, put: '// ' } : undefined);
};

/** Moves the lines up (-1) or down (1). @param {string} text @param {number} start @param {number} end @param {-1 | 1} by @returns {Change | undefined} */
export const move = (text, start, end, by) => {
  const from = lineStart(text, start), to = lineEnd(text, end > start && text[end - 1] === '\n' ? end - 1 : end), lines = text.slice(from, to);
  if (by < 0 ? !from : to === text.length) return;
  if (by < 0) {
    const before = lineStart(text, from - 1), other = text.slice(before, from - 1), way = from - before;
    return { from: before, to, text: `${lines}\n${other}`, start: start - way, end: end - way };
  }
  const after = lineEnd(text, to + 1), other = text.slice(to + 1, after), way = other.length + 1;
  return { from, to: after, text: `${other}\n${lines}`, start: start + way, end: Math.min(end + way, from + way + lines.length + (after < text.length ? 1 : 0)) };
};

/** Enter: the new line is as far in as the one before it, and further after an opening bracket. @param {string} text @param {number} start @param {number} end @returns {Change} */
export const newLine = (text, start, end) => {
  const from = lineStart(text, start), before = text.slice(from, start), space = indentOf(before), deeper = space + ' '.repeat(STEP);
  // Spaces before the caret would be left at the end of the line.
  const kept = before.trimEnd().length, cut = kept ? from + kept : from;
  const opens = /[([{]$|=>$/.exec(before.trimEnd())?.[0], after = text.slice(end, lineEnd(text, end)).trimStart()[0];
  const skipped = kept ? end + (/^[ \t]*/.exec(text.slice(end))?.[0].length ?? 0) : end;
  if (opens && opens !== '=>' && after === pairs[opens]) {
    const at = cut + 1 + deeper.length;
    return { from: cut, to: skipped, text: `\n${deeper}\n${space}`, start: at, end: at };
  }
  const put = `\n${opens ? deeper : space}`, at = cut + put.length;
  return { from: cut, to: skipped, text: put, start: at, end: at };
};

/**
 * A key that has to do with brackets or quotes: puts both of a pair, goes over the second one, or puts a pair around the selection.
 * @param {string} text @param {number} start @param {number} end @param {string} key
 * @param {boolean} isText The caret is in a string or a comment.
 * @returns {Change | undefined}
 */
export const typeBracket = (text, start, end, key, isText) => {
  const close = pairs[key], next = text[end] ?? '';
  if (close && start !== end) return { from: start, to: end, text: key + text.slice(start, end) + close, start: start + 1, end: end + 1 };
  if (start !== end) return;
  if (next === key && (key === '"' ? isText : ')]}'.includes(key)) && !isAlone(text, start, key)) return { from: start, to: start, text: '', start: start + 1, end: start + 1 };
  if (key === '}' || key === ']' || key === ')') {
    // On a line of its own it belongs one level further out.
    const from = lineStart(text, start), before = text.slice(from, start);
    if (before.trim() || before.length < STEP) return;
    const at = start - STEP + 1;
    return { from: start - STEP, to: start, text: key, start: at, end: at };
  }
  if (!close || isText || !/^[\s)\]},;]?$/.test(next) || key === '"' && /[\p{L}\p{N}_"]/u.test(text[start - 1] ?? '')) return;
  return { from: start, to: start, text: key + close, start: start + 1, end: start + 1 };
};

/** Whether the closing bracket at a place is needed: there are more opening ones before it on its line than closing ones. @param {string} text @param {number} at @param {string} key */
const isAlone = (text, at, key) => {
  if (key === '"') return false;
  const open = Object.keys(pairs).find(open => pairs[open] === key) ?? '', line = text.slice(lineStart(text, at), lineEnd(text, at));
  return line.split(open).length > line.split(key).length;
};

/** Backspace between the two of an empty pair, or in the space at the beginning of a line. @param {string} text @param {number} at @returns {Change | undefined} */
export const deleteBack = (text, at) => {
  const before = text[at - 1];
  if (pairs[before] && pairs[before] === text[at]) return { from: at - 1, to: at + 1, text: '', start: at - 1, end: at - 1 };
  const column = at - lineStart(text, at), space = text.slice(at - column, at);
  if (column > 1 && /^ +$/.test(space)) {
    const from = at - ((column - 1) % STEP + 1);
    return { from, to: at, text: '', start: from, end: from };
  }
};

const LETTER = /[\p{L}\p{N}_]/u;
/** Whether a letter can be in a name. @param {string | undefined} letter */
export const isLetter = letter => !!letter && LETTER.test(letter);
/** The name around a place, which is empty if there is none. @param {string} text @param {number} at */
export const wordAt = (text, at) => {
  let from = at, to = at;
  while (isLetter(text[from - 1])) from--;
  while (isLetter(text[to])) to++;
  return { from, to };
};
