// The TextMate grammar sees one line at a time and guesses; the tree-sitter grammar parses. On all the Mosaic there is
// in the repository they have to agree on what is a comment, a string and a keyword.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { globSync } from 'node:fs';
import { join } from 'node:path';
import { before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { loadLanguage } from '../../tree-sitter-mosaic/test/language.mjs';
import { snippets } from '../../tree-sitter-mosaic/test/sources.mjs';
import { differences, files, isWord, read, root, textmateKinds } from './kinds.mjs';

let parser;

before(async () => {
  ({ parser } = await loadLanguage());
});

/** What tree-sitter says. */
function parsedKinds(text) {
  const kinds = Array(text.length).fill(' ');
  const visit = (node, around) => {
    const kind = /comment$/.test(node.type) ? 'c'
      : /^(string|multiline_string|character)$/.test(node.type) ? 's'
      : node.type === 'interpolation' ? '' : around;
    if (node.childCount > 0 && kind !== 'c') {
      // Text of a string has no node where it is a quote or an escape, so it is painted first.
      kinds.fill(kind || ' ', node.startIndex, node.endIndex);
      for (const child of node.children) visit(child, kind);
      return;
    }
    const leaf = kind || (!isWord(node.text) ? ' ' : node.isNamed && !/_statement$/.test(node.type) ? 'n' : 'k');
    kinds.fill(leaf, node.startIndex, node.endIndex);
  };
  const tree = parser.parse(text);
  visit(tree.rootNode, '');
  tree.delete();
  return kinds;
}

const compare = async (name, text) =>
  assert.deepEqual(differences(name, text, await textmateKinds(text), parsedKinds(text)), []);

test('agrees with tree-sitter', async t => {
  for (const file of files) await t.test(file, () => compare(file, read(file)));
});

test('agrees with tree-sitter on the examples in the documentation', async () => {
  // Reports of work may show what isn't Mosaic, or not yet.
  const paths = globSync('docs/**/*.md', { cwd: root }).filter(path => !/^docs.work./.test(path));
  for (const path of paths.sort()) {
    for (const { line, text } of snippets(join(root, path))) await compare(`${path}, block at line ${line}`, text);
  }
});

test('the grammar is up to date', () => {
  execFileSync(process.execPath, [fileURLToPath(new URL('../build.mjs', import.meta.url)), '--check'], { stdio: 'inherit' });
});
