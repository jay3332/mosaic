// The TextMate grammar sees one line at a time and guesses; the tree-sitter grammar parses. On all the Mosaic there is
// in the repository they have to agree on what is a comment, a string and a keyword.

import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { loadLanguage } from '../../tree-sitter-mosaic/test/language.mjs';
import { snippets } from '../../tree-sitter-mosaic/test/sources.mjs';
import { tokenize } from './tokenize.mjs';

const root = resolve(fileURLToPath(import.meta.url), '../../../..');

let parser;

before(async () => {
  ({ parser } = await loadLanguage());
});

const LITERALS = new Set(['true', 'false', 'none', 'self']);

/** What tree-sitter says about each character: ` ` for white space, `c`, `s`, `k` for keywords or `n` for names. */
function parsed(text) {
  const kinds = Array(text.length).fill(' ');
  const visit = (node, around) => {
    const kind = /comment$/.test(node.type) ? 'c'
      : /^(string|multiline_string|character)$/.test(node.type) ? 's'
      : node.type === 'interpolation' ? '' : around;
    if (node.childCount > 0 && kind !== 'c') {
      // Text of a string has no node where it is a quote or an escape, so it is painted first.
      if (kind) kinds.fill(kind, node.startIndex, node.endIndex);
      else kinds.fill(' ', node.startIndex, node.endIndex);
      for (const child of node.children) visit(child, kind);
      return;
    }
    const word = /^[a-z_]+$/.test(node.text) && !LITERALS.has(node.text);
    const leaf = kind || (!word ? ' ' : node.isNamed && !/_statement$/.test(node.type) ? 'n' : 'k');
    kinds.fill(leaf, node.startIndex, node.endIndex);
  };
  const tree = parser.parse(text);
  visit(tree.rootNode, '');
  tree.delete();
  return kinds;
}

/** What the TextMate grammar says, in the same terms. */
async function guessed(text) {
  const starts = [0];
  for (const line of text.split('\n')) starts.push(starts.at(-1) + line.length + 1);
  const kinds = Array(text.length).fill(' ');
  for (const token of await tokenize(text)) {
    const scopes = token.scopes;
    const inner = scopes.findLastIndex(s => s.startsWith('meta.template.expression'));
    const around = scopes.slice(inner + 1).find(s => /^(comment|string)\b/.test(s));
    const last = scopes.at(-1) ?? '';
    const word = /^[a-z_]+$/.test(token.text.trim()) && !LITERALS.has(token.text.trim());
    const kind = around ? around[0]
      : !word ? ' '
      : /^(keyword|storage)\./.test(last) && !/\.unit$/.test(last) ? 'k' : 'n';
    kinds.fill(kind, starts[token.line] + token.start, starts[token.line] + token.end);
  }
  return kinds;
}

async function compare(name, text) {
  const [expected, actual] = [parsed(text), await guessed(text)];
  const differences = [];
  for (let i = 0; i < text.length; i++) {
    if (/\s/.test(text[i]) || expected[i] === actual[i]) continue;
    const start = text.lastIndexOf('\n', i) + 1;
    const end = (text.indexOf('\n', i) + 1 || text.length + 1) - 1;
    const line = text.slice(0, start).split('\n').length;
    differences.push(`${name}:${line}:${i - start + 1}: ${actual[i]} instead of ${expected[i]} in ${text.slice(start, end).trim()}`);
    i = end;
  }
  assert.deepEqual(differences, []);
}

for (const [folder, pattern] of [['std', '**/*.mos'], ['examples', '**/*.mos'], ['editors/textmate/test/fixtures', '*.mos']]) {
  test(`agrees with tree-sitter on ${folder}`, async t => {
    const files = globSync(pattern, { cwd: join(root, folder) }).sort();
    assert.notEqual(files.length, 0);
    for (const file of files) {
      await t.test(file, () => compare(join(folder, file), readFileSync(join(root, folder, file), 'utf8')));
    }
  });
}

test('agrees with tree-sitter on the examples in the documentation', async () => {
  for (const path of globSync('docs/**/*.md', { cwd: root }).sort()) {
    for (const { line, text } of snippets(join(root, path))) {
      await compare(`${relative(root, join(root, path))}, block at line ${line}`, text);
    }
  }
});
