// Writes the highlight queries of Neovim, Helix and Zed, which name the same things differently, from
// queries/highlights.scm. Files that mean the same everywhere are copied.
//
//   node scripts/port-queries.mjs [--check]

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const grammar = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const editors = resolve(grammar, '..');

/** Patterns in which `@constant` stands for a case of an enum. */
const CASES = /\((implied_member|case_pattern|enum_case|match_arm|or_pattern)\b/;

/**
 * @typedef {object} Dialect
 * @property {string} folder
 * @property {Map<string, string | null>} names Captures with another name. `null` leaves the pattern out.
 * @property {string} [enumCase] What the editor calls a case of an enum.
 * @property {string[]} copied Other files taken as they are.
 */

/** @type {Dialect[]} */
const DIALECTS = [
  {
    folder: 'neovim/queries/mosaic',
    names: new Map([
      ['comment', 'comment @spell'],
      ['comment.documentation', 'comment.documentation @spell'],
      ['embedded', 'none'],
    ]),
    copied: ['folds.scm', 'indents.scm', 'injections.scm', 'locals.scm', 'textobjects.scm'],
  },
  {
    folder: 'helix/runtime/queries/mosaic',
    names: new Map([
      ['boolean', 'constant.builtin.boolean'],
      ['character', 'constant.character'],
      ['character.special', 'comment.unused'],
      ['comment.documentation', 'comment.line.documentation'],
      ['embedded', null],
      ['function.call', 'function'],
      ['function.method.call', 'function.method'],
      ['keyword.conditional', 'keyword.control.conditional'],
      ['keyword.coroutine', 'keyword.control'],
      ['keyword.import', 'keyword.control.import'],
      ['keyword.modifier', 'keyword.storage.modifier'],
      ['keyword.repeat', 'keyword.control.repeat'],
      ['keyword.return', 'keyword.control.return'],
      ['keyword.type', 'keyword.storage.type'],
      ['module', 'namespace'],
      ['number', 'constant.numeric'],
      ['property', 'variable.other.member'],
      ['string.escape', 'constant.character.escape'],
      ['variable.member', 'variable.other.member'],
    ]),
    enumCase: 'type.enum.variant',
    copied: ['injections.scm'],
  },
  {
    folder: 'zed/languages/mosaic',
    names: new Map([
      ['character', 'string'],
      ['character.special', 'variable.special'],
      ['comment.documentation', 'comment.doc'],
      ['function.call', 'function'],
      ['function.method.call', 'function'],
      ['keyword.conditional', 'keyword'],
      ['keyword.coroutine', 'keyword'],
      ['keyword.function', 'keyword'],
      ['keyword.import', 'keyword'],
      ['keyword.modifier', 'keyword'],
      ['keyword.operator', 'keyword'],
      ['keyword.repeat', 'keyword'],
      ['keyword.return', 'keyword'],
      ['keyword.type', 'keyword'],
      ['module', 'variable'],
      ['variable.builtin', 'variable.special'],
      ['variable.member', 'property'],
    ]),
    enumCase: 'constant @variant',
    copied: ['injections.scm'],
  },
];

/**
 * The patterns of a query file, each with the comments and blank lines before it.
 * @param {string} text
 */
function patterns(text) {
  const found = [];
  let start = 0;
  let depth = 0;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === ';') {
      // Stops at the line break, which belongs to the comment.
      i = text.indexOf('\n', i);
    } else if (text[i] === '"') {
      i = text.indexOf('"', i + 1);
    } else if (text[i] === '(' || text[i] === '[') {
      depth++;
    } else if (text[i] === ')' || text[i] === ']') {
      depth--;
    } else if (text[i] === '\n' && depth === 0 && /\S/.test(text[i - 1])) {
      found.push(text.slice(start, i + 1));
      start = i + 1;
    }
  }
  return found;
}

/**
 * @param {string} text
 * @param {Dialect} dialect
 */
export function port(text, dialect) {
  const header = '; Made from tree-sitter-mosaic/queries/highlights.scm by scripts/port-queries.mjs.\n';
  const body = text.slice(text.indexOf('\n\n') + 1);
  return header + patterns(body).filter(p => !captures(p).some(name => dialect.names.get(name) === null)).map(pattern => {
    const inPredicate = /\(#[^)]*\)/g;
    const rename = (/** @type {string} */ part) => part.replace(/@([\w.]+)/g, (_, name) => {
      if (name === 'constant' && dialect.enumCase && CASES.test(pattern)) return `@${dialect.enumCase}`;
      return `@${dialect.names.get(name) ?? name}`;
    });
    // A predicate names one capture, so only the first of several.
    let out = '';
    let last = 0;
    for (const match of pattern.matchAll(inPredicate)) {
      out += rename(pattern.slice(last, match.index)) + rename(match[0]).replace(/(@[\w.]+)( @[\w.]+)+/g, '$1');
      last = match.index + match[0].length;
    }
    return out + rename(pattern.slice(last));
  }).join('');
}

/** @param {string} pattern */
function captures(pattern) {
  return [...pattern.matchAll(/@([\w.]+)/g)].map(m => m[1]);
}

function main(check) {
  const read = (/** @type {string} */ name) => readFileSync(join(grammar, 'queries', name), 'utf8');
  let stale = 0;
  for (const dialect of DIALECTS) {
    const files = [['highlights.scm', port(read('highlights.scm'), dialect)], ...dialect.copied.map(n => [n, read(n)])];
    for (const [name, text] of files) {
      const path = join(editors, dialect.folder, name);
      if (existsSync(path) && readFileSync(path, 'utf8') === text) continue;
      if (check) {
        console.error(`${relative(editors, path)} is out of date; run node scripts/port-queries.mjs`);
        stale++;
        continue;
      }
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, text);
      console.log(`wrote ${relative(editors, path)}`);
    }
  }
  return stale === 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.includes('--check')) ? 0 : 1;
}
