// The page of packages: strangers write what is on it, and it has to find what `mosaic search` does. All packages here are made up.

import assert from 'node:assert/strict';
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { html, markdown } from '../lib/render.mjs';
import { known, packages, state } from '../lib/packages.mjs';
import { searchIndex } from '../lib/search.mjs';
import { plain } from '../lib/markdown.mjs';
import { search } from '../packages.js';

const cases = JSON.parse(readFileSync(new URL('../../crates/mosaic_package/src/tests/search.json', import.meta.url), 'utf8'));
const context = { link: href => href };
const charts = { name: 'charts', about: 'Line, bar and pie charts', git: 'https://github.com/ana/charts', words: ['graph'], license: 'MIT', version: '2.1.0' };

test('the page finds the same as the command, in the same order', () => {
  for (const { words, found } of cases.searches) assert.deepEqual(search(cases.packages, words).map(p => p.name), found, JSON.stringify(words));
});

test('what strangers write is only text', () => {
  const evil = { name: 'evil', about: '</p><script>alert(1)</script> [x](javascript:alert(1)) ![y](https://z.example/a.png) **b** | `c`', git: 'https://a.example/"onclick=alert(1)//<b>', words: ['"><img src=x onerror=alert(1)>', "'"], license: '<i>' };
  const page = html([{ type: 'packages', list: [evil] }], context);
  const tags = [...page.matchAll(/<([a-z]\w*)/g)].map(m => m[1]);
  assert.deepEqual(tags, ['ul', 'li', 'div', 'p', 'b', 'span', 'p', 'p', 'a', 'figure', 'pre', 'code']);
  assert.equal(page.match(/ href="([^"]*)"/)[1], 'https://a.example/%22onclick=alert(1)//%3Cb%3E');
  assert.doesNotMatch(page.replace(/"[^"]*"/g, '').replace(/>[^<]*</g, '><'), /onclick|onerror|javascript/);
  const text = markdown([{ type: 'packages', list: [evil] }], context);
  assert.equal(text.split('\n').length, 3);
  assert.ok(text.includes('\\<script>') && text.includes('\\[x\\](javascript') && text.includes('!\\[y\\](https') && text.includes('\\*\\*b\\*\\* \\|'), text);
});

test('only addresses with https are there', () => {
  const all = ['https://github.com/ana/charts', 'http://github.com/a/b', 'javascript:alert(1)', 'file:///srv/a', 'ssh://git@github.com/a/b', 'git@github.com:a/b', 'https://', 'https://ana@github.com/a/b'];
  assert.deepEqual(known(all.map(git => ({ ...charts, git }))).map(p => p.git), all.slice(0, 1));
});

test('what is known about a package', () => {
  const page = html([{ type: 'packages', list: [charts, { ...charts, name: 'maps', version: undefined, license: undefined }] }], context);
  assert.match(page, /<b>charts<\/b> <span>2\.1\.0 · MIT<\/span>/);
  assert.match(page, /<b>maps<\/b> <span>No license given<\/span>/);
  assert.match(page, /<code>mosaic add maps<\/code>/);
});

test('the search of the site knows each package, and where it stands on the page', () => {
  const blocks = [{ type: 'packages', list: [charts] }];
  const { sections, pages } = searchIndex({ pages: new Map([['packages', { path: 'packages', title: 'Packages', blocks }]]) });
  const [path, title, section, [[id, heading, text]]] = pages.at(-1);
  assert.deepEqual([title, sections[section], id, heading, text], ['charts', 'Packages', '', '', 'Line, bar and pie charts · graph']);
  assert.ok(html(blocks, context).includes(`<li id="${path.split('#')[1]}" `));
  assert.equal(searchIndex({ pages: new Map([['packages', { path: 'packages', title: 'Packages', blocks: [] }]]) }).pages.length, 1);
});

test('the page says from when the list is, and when there is none', () => {
  const day = new Date('2026-12-30T23:59:00Z');
  assert.equal(plain(state([charts], day)), 'This is the list of 30 December 2026.');
  assert.equal(plain(state([], day)), 'There are no packages in it yet. That was so on 30 December 2026.');
  assert.match(plain(state(undefined, day)), /^The list couldn't be reached/);
});

test('without the list, the site is built all the same', { skip: process.platform === 'win32' }, async t => {
  const warned = t.mock.method(console, 'warn', () => {});
  const folder = mkdtempSync(join(tmpdir(), 'site-packages-'));
  const command = (name, script) => {
    writeFileSync(join(folder, name), `#!/bin/sh\n${script}\n`);
    chmodSync(join(folder, name), 0o755);
    return join(folder, name);
  };
  try {
    assert.equal(await packages(command('broken', "echo 'the list can not be reached'; exit 3")), undefined);
    assert.match(warned.mock.calls[0].arguments[0], /has no list, because it can't be read: the list can not be reached/);
    assert.equal(await packages(command('odd', 'echo hello')), undefined);
    assert.deepEqual(await packages(command('empty', `echo '{"ok":true,"packages":[]}'`)), []);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
