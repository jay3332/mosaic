// What each character of a source is, in terms that every highlighter can be reduced to, so that they can be compared:
// `c` for comments, `s` for strings, `k` for keywords, `n` for names and a space for the rest.

import { globSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tokenize } from './tokenize.mjs';

export const root = fileURLToPath(new URL('../../../', import.meta.url));

/** Mosaic in the repository, by path from its root. */
export const files = ['std/**/*.mos', 'examples/**/*.mos', 'editors/textmate/test/fixtures/*.mos'].flatMap(pattern => {
  const found = globSync(pattern, { cwd: root }).sort();
  if (found.length === 0) throw new Error(`nothing matches ${pattern}`);
  return found;
});

export const read = (/** @type {string} */ file) => readFileSync(join(root, file), 'utf8');

/** Words that some call keywords and others constants. */
const LITERALS = new Set(['true', 'false', 'none', 'self']);

export const isWord = (/** @type {string} */ text) => /^[\p{L}_]\w*$/u.test(text) && !LITERALS.has(text);

/** What the TextMate grammar says. */
export async function textmateKinds(/** @type {string} */ text) {
  const starts = [0];
  for (const line of text.split('\n')) starts.push(starts.at(-1) + line.length + 1);
  const kinds = Array(text.length).fill(' ');
  for (const token of await tokenize(text)) {
    const scopes = token.scopes;
    const inner = scopes.findLastIndex(s => s.startsWith('meta.template.expression'));
    const around = scopes.slice(inner + 1).find(s => /^(comment|string)\b/.test(s));
    const last = scopes.at(-1) ?? '';
    const kind = around ? around[0]
      : !isWord(token.text.trim()) ? ' '
      : /^(keyword|storage)\./.test(last) && !/\.unit$/.test(last) ? 'k' : 'n';
    kinds.fill(kind, starts[token.line] + token.start, starts[token.line] + token.end);
  }
  return kinds;
}

/** The first difference on each line, as text. */
export function differences(name, text, actual, expected, same = (a, b) => a === b) {
  const found = [];
  for (let i = 0; i < text.length; i++) {
    if (/\s/.test(text[i]) || same(actual[i], expected[i], text[i])) continue;
    const start = text.lastIndexOf('\n', i) + 1;
    const end = (text.indexOf('\n', i) + 1 || text.length + 1) - 1;
    const line = text.slice(0, start).split('\n').length;
    found.push(`${name}:${line}:${i - start + 1}: ${actual[i]} instead of ${expected[i]} in ${text.slice(start, end).trim()}`);
    i = end;
  }
  return found;
}
