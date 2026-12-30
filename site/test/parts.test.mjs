// The parts of the generator that can be wrong without anybody noticing.

import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { missing, named } from '../lib/content.mjs';
import { highlighter, lines } from '../lib/highlight.mjs';
import { icons } from '../lib/icons.mjs';
import { inlines, parse, plain } from '../lib/markdown.mjs';
import { html, markdown } from '../lib/render.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const context = { link: href => href, code: text => text, href: path => path };
const page = source => html(parse(source).blocks, context).replace(/^<section class="t topic">\n<div class=c>\n|\n<\/div>\n<\/section>$/g, '');

test('emphasis, code and links', () => {
  assert.equal(page('A **bold** and *soft* `a < b` [link](x.md#y).'), '<p>A <strong>bold</strong> and <em>soft</em> <code>a &lt; b</code> <a href="x.md#y">link</a>.</p>');
  assert.equal(page('snake_case_name and 2 * 3 * 4'), '<p>snake_case_name and 2 * 3 * 4</p>');
  assert.equal(page('**If you know `a*b`:** no'), '<p><strong>If you know <code>a*b</code>:</strong> no</p>');
  assert.equal(page('\\*not soft\\* <https://a.b/c>'), '<p>*not soft* <a href="https://a.b/c">https://a.b/c</a></p>');
  assert.equal(plain(inlines('[`x[0]`](a)')), 'x[0]');
});

test('lists in lists, with programs in them', () => {
  const { blocks } = parse('1. one\n   - a\n   - b\n\n   ```sh\n   ls\n   ```\n2. two\n   goes on');
  assert.equal(blocks.length, 1);
  const [list] = blocks;
  assert.deepEqual(list.items.map(i => i.map(b => b.type)), [['paragraph', 'list', 'code'], ['paragraph']]);
  assert.equal(list.items[0][2].text, 'ls');
  assert.equal(plain(list.items[1][0].inline), 'two goes on');
});

test('tables with bars in code', () => {
  const [table] = parse('| a | b |\n| --- | ---: |\n| `x \\|\\| y` | 2 |').blocks;
  assert.deepEqual(table.rows[0].map(plain), ['x || y', '2']);
  assert.deepEqual(table.align, ['', 'end']);
});

test('commands that a page uses and `mosaic` does not have', () => {
  const { blocks } = parse('Try `mosaic run` or `mosaic check`.\n\n```sh\nmosaic new a\n$ mosaic test --watch\n```\n\n```text\nmosaic lost\n```\n');
  assert.deepEqual(missing(blocks, ['check', 'new']).sort(), ['run', 'test']);
});

test('a name that two types have leads to the one that a program means', () => {
  const known = { page: { path: 'reference/File' } };
  const second = { page: { path: 'reference/markdown.File', module: 'markdown' } };
  const site = { reference: new Map([['File', known]]), modules: new Map([['File', [second]]]) };
  const at = (programs, before = '', page = {}) => named(site, { path: 'guide/x', blocks: programs.map(text => ({ type: 'code', text })), ...page }, 'File', programs[0], before);
  assert.equal(at(['let a: File = b']), known);
  assert.equal(at(['import markdown.{File, Markdown}\nlet a: File = b']), second);
  assert.equal(at(['import std.markdown.{\n  File,\n}']), second);
  assert.equal(at(['import std.files.{File}']), known);
  assert.equal(at(['let a: File = b', 'import markdown.{File}']), second);
  assert.equal(at(['let a: markdown.File = b'], 'let a: markdown.'), second);
  assert.equal(at(['struct File(name: string)', 'import markdown.{File}']), undefined);
  assert.equal(at(['import shelf.{File}']), undefined);
  assert.equal(at(['let a: File = b'], '', { path: 'reference/markdown.files', module: 'markdown' }), second);
  assert.equal(at(['let a: File = b'], '', { path: 'reference/files' }), known);
});

test('a heading of the second level begins a part, and everything up to the next lies in it', () => {
  const parts = html(parse('one\n\n```sh\nls\n```\n\ntwo\n\n## A\n\nthree').blocks, context).split('<section class="t topic">').slice(1);
  assert.equal(parts.length, 2);
  assert.match(parts[0], /one[^]*<figure class=code>[^]*two/);
  assert.match(parts[1], /<h2 id="a">[^]*three/);
});

test('two headings with one name have two addresses', () => {
  assert.deepEqual(parse('## A b\n\n## A b').blocks.map(b => b.id), ['a-b', 'a-b-1']);
});

test('writing Markdown and reading it again changes nothing', () => {
  for (const file of globSync('{docs/guide,skills,docs/design}/**/*.md', { cwd: root })) {
    const once = parse(readFileSync(join(root, file), 'utf8').replace(/^---\n[^]*?\n---\n/, '')).blocks;
    const drop = blocks => JSON.stringify(blocks, (key, value) => (key === 'tight' || (Array.isArray(value) && value.length === 0) ? undefined : value));
    const twice = parse(markdown(once.filter(b => b.type !== 'image'), context)).blocks;
    assert.equal(drop(twice), drop(once.filter(b => b.type !== 'image')), file);
  }
});

test('colors keep every character of a program', () => {
  const highlight = highlighter(root);
  const text = value => value.replace(/<[^>]*>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');
  for (const file of globSync('{std,examples}/**/*.mos', { cwd: root })) {
    if (file.includes('icons')) continue;
    const source = readFileSync(join(root, file), 'utf8');
    assert.equal(text(highlight(source, 'mosaic')), source, file);
  }
  assert.equal(highlight('state n = 1 // "a"', 'mosaic'), '<i class=k>state</i> n = <i class=n>1</i> <i class=r>// "a"</i>');
  assert.equal(highlight('url = "https://a.b"', 'toml'), '<i class=a>url</i> = <i class=s>"https://a.b"</i>');
});

test('every icon of the library is read', () => {
  const one = '  /// remove, throw away\n  const trash: IconData = IconData("trash", path: "M3 6h18")\n';
  assert.deepEqual(icons(`export extend IconData {\n${one}}`), [{ name: 'trash', words: 'remove, throw away', path: 'M3 6h18' }]);
  assert.throws(() => icons(`${one}  const other: IconData = made("other")\n`), /1 of them/);
});

test('each line of a program is an element of its own that knows its indent', () => {
  assert.equal(lines('a\n  <i class=k>b</i>\n\n                c'), '<span class=l0>a\n</span><span class=l2>  <i class=k>b</i>\n</span><span class=l0>\n</span><span class=l12>                c\n</span>');
  // Texts and notes can go over several lines, and are closed and opened again.
  assert.equal(lines('<i class=s>"a\n b"</i>'), '<span class=l0><i class=s>"a</i>\n</span><span class=l0><i class=s> b"</i>\n</span>');
});
