// The colors of code, out of the grammar for Prism in `editors/prism`, which the build puts into `made/grammar.js`.
//
// Prism itself isn't here, only what this grammar needs of it. The test compares both with every Mosaic file in the repository.
import grammar from '../made/grammar.js';

/**
 * A piece of a line that has a color. What lies between the pieces has none.
 * @typedef {{ kind: string, from: number, to: number }} Piece
 */

/** One letter for each color, which is also the class in the style sheet. */
export const kinds = /** @type {Record<string, string>} */ ({
  'doc-comment': 'd', code: 'd', comment: 'c', 'triple-quoted-string': 's', string: 's', char: 's', escape: 'e', 'interpolation-punctuation': 'e',
  declaration: 't', 'class-name': 't', 'function-declaration': 'f', function: 'f', keyword: 'k', self: 'k', boolean: 'v', constant: 'v',
  argument: 'a', color: 'n', number: 'n', unit: 'n', 'enum-case': 'v', operator: 'o', punctuation: 'p', interpolation: '',
});

/** @typedef {{ kind: string, pattern: RegExp, skip: boolean, greedy: boolean, inside?: any }} Rule */
/** @type {Map<object, { greedy: Rule[], other: Rule[] }>} */
const known = new Map;
/** @param {any} from */
const rulesOf = from => {
  let rules = known.get(from);
  if (!rules) {
    const all = Object.entries({ ...from, ...from.rest, rest: undefined }).flatMap(([name, patterns]) => patterns ? [patterns].flat().map((/** @type {any} */ rule) => ({
      kind: kinds[name] ?? '',
      pattern: new RegExp(rule.pattern ?? rule, (rule.pattern ?? rule).flags.replace('g', '') + 'g'),
      skip: !!rule.lookbehind,
      greedy: !!rule.greedy,
      inside: rule.inside,
    })) : []);
    known.set(from, rules = { greedy: all.filter(rule => rule.greedy), other: all.filter(rule => !rule.greedy) });
  }
  return rules;
};

/** The next place of a rule, without what only has to be before it. @param {Rule} rule @param {string} text @param {number} at */
const find = ({ pattern, skip }, text, at) => {
  pattern.lastIndex = skip && at ? at - 1 : at;
  for (let match; (match = pattern.exec(text));) {
    const from = match.index + (skip ? match[1]?.length ?? 0 : 0), to = match.index + match[0].length;
    if (from >= at && to > from) return { from, to };
    if (!match[0]) pattern.lastIndex++;
  }
};

/**
 * Finds the pieces of a text, in order.
 * @param {string} text
 * @param {any} [from]
 * @param {number} [offset] What is added to the places.
 * @param {string} [around] The color of what has none.
 * @param {Piece[]} [pieces]
 * @param {{ from: number, to: number }[]} [whole] Gets the comments and strings as they are, with all that is in them.
 */
export const color = (text, from = grammar, offset = 0, around = '', pieces = [], whole) => {
  const { greedy, other } = rulesOf(from);
  // Comments and strings: whichever begins first has everything up to its end.
  const next = greedy.map(rule => find(rule, text, 0));
  let at = 0;
  for (;;) {
    let first = -1;
    next.forEach((place, i) => {
      if (place && place.from < at) place = next[i] = find(greedy[i], text, at);
      if (place && (first < 0 || place.from < /** @type {any} */ (next[first]).from)) first = i;
    });
    const place = next[first];
    split(text.slice(at, place ? place.from : text.length), other, 0, offset + at, around, pieces);
    if (!place) return pieces;
    whole?.push(place);
    inside(text.slice(place.from, place.to), greedy[first], offset + place.from, around, pieces);
    at = place.to;
  }
};

/** The other rules get what the ones before them have left. @param {string} text @param {Rule[]} rules @param {number} i @param {number} offset @param {string} around @param {Piece[]} pieces */
const split = (text, rules, i, offset, around, pieces) => {
  if (!text) return;
  for (; i < rules.length; i++) {
    const place = find(rules[i], text, 0);
    if (!place) continue;
    // What is before it has already been looked through with this rule.
    split(text.slice(0, place.from), rules, i + 1, offset, around, pieces);
    inside(text.slice(place.from, place.to), rules[i], offset + place.from, around, pieces);
    offset += place.to;
    text = text.slice(place.to);
    if (!text) return;
    i--;
  }
  if (around) pieces.push({ kind: around, from: offset, to: offset + text.length });
};

/** @param {string} text @param {Rule} rule @param {number} offset @param {string} around @param {Piece[]} pieces */
const inside = (text, { kind, inside }, offset, around, pieces) => {
  if (inside) color(text, inside, offset, kind, pieces);
  else pieces.push({ kind: kind || around, from: offset, to: offset + text.length });
};

/** Longer lines have no colors. Nobody writes them, the rules need long for them, and each color is an element. */
const LONGEST = 2000;

/** What can reach from one line into others: comments between `/*` and its end, and strings between `"""`. */
const reaches = /\/\*|\*\/|"""/;

/** Whether the lines can be colored one by one. @param {string} text */
export const isPlain = text => !reaches.test(text);

/**
 * The pieces of each line, with places in their line. A line is `inside` if a comment or a string goes on in it that began before it.
 * @typedef {Piece[] & { inside?: boolean }} Line
 */

/** @param {string[]} lines @returns {Line[]} */
export const colorLines = lines => {
  const text = lines.join('\n');
  // The line break is part of what the rules see before a line.
  if (isPlain(text) || lines.some(line => line.length > LONGEST)) return lines.map(line => line.length > LONGEST ? [] : color(`\n${line}`).map(({ kind, from, to }) => ({ kind, from: Math.max(from - 1, 0), to: to - 1 })));
  /** @type {Line[]} */
  const all = lines.map(() => []), whole = /** @type {{ from: number, to: number }[]} */ ([]), pieces = color(text, grammar, 0, '', [], whole);
  /** Goes through places line by line. @param {{ from: number, to: number }[]} places @param {(i: number, line: number, from: number, to: number) => void} each */
  const divide = (places, each) => {
    let line = 0, start = 0;
    places.forEach(({ from, to }, i) => {
      // An empty last line has nothing of a comment that isn't closed, but is in it.
      while (from <= to) {
        while (from > start + lines[line].length) start += lines[line++].length + 1;
        const end = Math.min(to, start + lines[line].length);
        each(i, line, from - start, end - start);
        from = end + 1;
      }
    });
  };
  divide(pieces, (i, line, from, to) => {
    if (to > from) all[line].push({ kind: pieces[i].kind, from, to });
  });
  let last = -1;
  divide(whole, (i, line) => {
    if (i === last) all[line].inside = true;
    last = i;
  });
  return all;
};

/**
 * The same again after some lines were replaced: `count` lines from `first` are new, and `old` are the pieces that were there, of at least one line.
 * Gives the lines that have other pieces now, from the first to the last of them.
 * @param {string[]} lines @param {Line[]} pieces Those of all lines, which this changes.
 * @param {number} first @param {number} count @param {Line[]} old @param {string} oldText
 */
export const colorAgain = (lines, pieces, first, count, old, oldText) => {
  const now = lines.slice(first, first + count), isInside = old.some(line => line.inside) || pieces[first + old.length]?.inside;
  // There can be more lines than a function takes arguments.
  const after = pieces.splice(first).slice(old.length);
  for (const line of [...now.map(() => []), ...after]) pieces.push(line);
  let from = first, to = first + count;
  const both = `${oldText}\n${now.join('\n')}`;
  // Something may begin or end here that reaches into other lines. A string between `"""` is only one if all that is open in it is closed too.
  if (isInside || !isPlain(both) || /["{}$\\]/.test(both) && lines.some(line => line.includes('"""'))) {
    // This is rare, and even 2000 lines take only about 30 ms.
    from = 0;
    to = lines.length;
  }
  const made = colorLines(from || to < lines.length ? lines.slice(from, to) : lines);
  let top = first, bottom = first + count;
  made.forEach((line, i) => {
    const at = from + i;
    if (at < first && at < top && !isSame(line, pieces[at])) top = at;
    if (at >= bottom && !isSame(line, pieces[at])) bottom = at + 1;
    pieces[at] = line;
  });
  return { from: top, to: bottom };
};

/** @param {Piece[]} a @param {Piece[]} b */
const isSame = (a, b) => a.length === b.length && a.every(({ kind, from, to }, i) => kind === b[i].kind && from === b[i].from && to === b[i].to);
