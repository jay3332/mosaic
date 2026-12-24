// Highlights Mosaic with Typst, whose engine for Sublime syntaxes is stricter than the one of Sublime Text, and compares
// what is a comment and what is a string with the TextMate grammar. Needs the Python package `typst`.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { differences, files, read, textmateKinds } from '../../textmate/test/kinds.mjs';

const here = path => fileURLToPath(new URL(path, import.meta.url));
const python = process.platform === 'win32' ? 'python' : 'python3';
const missing = spawnSync(python, ['-c', 'import typst']).status !== 0;

/** Colors of Typst's own theme. The second for comments is for `code` in them, and escapes share theirs with labels. */
const KINDS = { '#74747c': 'c', '#6b6b6f': 'c', '#198810': 's', '#1d6c76': 'e' };

/** Whether a color fits. `$name` keeps the color of its string here, and keywords share theirs with units. */
const fits = (actual, expected, character) => expected === 'c' ? actual === 'c'
  : expected === 's' ? actual === 's' || actual === 'e'
  : actual !== 'c' && (actual !== 's' || expected === 'n' || character === '$');

const ENTITIES = { '&lt;': '<', '&gt;': '>', '&amp;': '&', '&quot;': '"' };

let folder;
before(() => {
  folder = mkdtempSync(join(tmpdir(), 'mosaic-typst-'));
  copyFileSync(here('../mosaic.sublime-syntax'), join(folder, 'mosaic.sublime-syntax'));
});
after(() => rmSync(folder, { recursive: true }));

/** The characters of the page and the color of each. */
function colored(text) {
  writeFileSync(join(folder, 'source.mos'), text);
  writeFileSync(join(folder, 'page.typ'), [
    '#set raw(syntaxes: "/mosaic.sublime-syntax")',
    '#raw(read("/source.mos"), lang: "mosaic", block: true)',
  ].join('\n'));
  const script = "import sys, typst; sys.stdout.buffer.write(typst.compile('page.typ', root='.', format='html'))";
  const html = execFileSync(python, ['-c', script], { cwd: folder, encoding: 'utf8', maxBuffer: 1 << 28 });
  const [, code] = /<code[^>]*>([^]*)<\/code>/.exec(html);
  const found = [];
  let color = '';
  for (const [part, opened] of code.matchAll(/<span style="color: (#\w+)[^>]*>|<\/span>|<[^>]*>|&[#\w]+;|[^]/g)) {
    if (part === '</span>') color = '';
    else if (opened) color = opened;
    else if (!/^<./.test(part)) found.push({ text: ENTITIES[part] ?? part, color });
  }
  return found;
}

test('comments and strings are what they are elsewhere', { skip: missing && 'Typst is not installed' }, async t => {
  for (const file of files) {
    await t.test(file, async () => {
      const text = read(file).trimEnd();
      const found = colored(text);
      assert.equal(found.map(c => c.text).join(''), text);
      // Characters beyond the 16-bit ones count as two, as in the text.
      const kinds = found.flatMap(c => Array(c.text.length).fill(KINDS[c.color] ?? ' '));
      assert.deepEqual(differences(file, text, kinds, await textmateKinds(text), fits), []);
    });
  }
});

test('the files are up to date', () => {
  execFileSync(process.execPath, [here('../build.mjs'), '--check'], { stdio: 'inherit' });
});
