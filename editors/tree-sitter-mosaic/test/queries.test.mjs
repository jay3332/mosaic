// The queries compile, are the same for every editor, and find what they are for. Colors and tags are tested by
// `tree-sitter test`, in highlight/ and tags/.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { globSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Query } from 'web-tree-sitter';
import { loadLanguage } from './language.mjs';

const grammar = fileURLToPath(new URL('..', import.meta.url));
const editors = join(grammar, '..');

let language;
let parser;

before(async () => {
  ({ language, parser } = await loadLanguage());
});

const read = path => readFileSync(join(editors, path), 'utf8');

/** What a query captures in a text, as `name: first line of the text`, with `…` for more lines. */
function captured(file, text, only) {
  const tree = parser.parse(text);
  assert.ok(!tree.rootNode.hasError, tree.rootNode.toString());
  const query = new Query(language, read(file));
  const found = query.captures(tree.rootNode)
    .filter(c => !only || only.includes(c.name))
    .map(c => `${c.name}: ${c.node.text.trimEnd().replace(/\n[^]*/, ' …')}`);
  query.delete();
  tree.delete();
  return found;
}

test('src/parser.c is what grammar.js says', () => {
  const folder = mkdtempSync(join(tmpdir(), 'mosaic-parser-'));
  try {
    execFileSync('tree-sitter', ['generate', '--output', folder], { cwd: grammar });
    const same = readFileSync(join(folder, 'parser.c')).equals(readFileSync(join(grammar, 'src/parser.c')));
    assert.ok(same, 'run npm run generate');
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test('every query fits the grammar', async t => {
  const files = globSync(['tree-sitter-mosaic/queries/*.scm', '{neovim,helix,zed}/**/*.scm'], { cwd: editors }).sort();
  assert.ok(files.length >= 17, `only ${files.length} files`);
  for (const file of files) await t.test(file, () => new Query(language, read(file)).delete());
});

test('the editors have the current queries', () => {
  execFileSync(process.execPath, [join(grammar, 'scripts/port-queries.mjs'), '--check'], { stdio: 'inherit' });
});

const COMPONENT = `
/// One.
/// Two.
component A {
  state n = 0
  Row(
    gap: 4px,
    on click => { n += 1 },
  ) {
    if n > 0 { Text("many") }
  }
}
`;

test('folds', () => {
  assert.deepEqual(captured('tree-sitter-mosaic/queries/folds.scm', COMPONENT), [
    'fold: /// One.',
    'fold: /// Two.',
    'fold: { …',
    'fold: ( …',
    'fold: { n += 1 }',
    'fold: { …',
    'fold: { Text("many") }',
    'fold: ("many")',
  ]);
});

test('text objects', () => {
  const file = 'tree-sitter-mosaic/queries/textobjects.scm';
  assert.deepEqual(captured(file, COMPONENT, ['class.outer', 'class.inner', 'conditional.outer', 'function.inner']), [
    'class.outer: component A { …',
    'class.inner: { …',
    'function.inner: { n += 1 }',
    'conditional.outer: if n > 0 { Text("many") }',
  ]);
  assert.deepEqual(captured(file, 'const a = f(x, y: 2)\n', ['parameter.inner', 'parameter.outer', 'call.outer']), [
    'call.outer: f(x, y: 2)',
    'parameter.inner: x',
    'parameter.outer: x',
    'parameter.outer: ,',
    'parameter.outer: ,',
    'parameter.inner: y: 2',
    'parameter.outer: y: 2',
  ]);
});

test('documentation is Markdown', () => {
  assert.deepEqual(captured('tree-sitter-mosaic/queries/injections.scm', COMPONENT), [
    'injection.content:  One.',
    'injection.content:  Two.',
  ]);
});

test('names of a component are found in its scope', () => {
  assert.deepEqual(captured('tree-sitter-mosaic/queries/locals.scm', COMPONENT, ['local.definition']), [
    'local.definition: A',
    'local.definition: n',
  ]);
});
