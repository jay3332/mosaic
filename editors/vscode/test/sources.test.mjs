// The parts of the extension that work without the editor. Node reads the types away.

import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { after, before, test } from 'node:test';
import { message, page } from '../src/page.ts';
import { findProgram } from '../src/program.ts';

let root;
before(() => {
  root = mkdtempSync(join(tmpdir(), 'mosaic-vscode-'));
  for (const path of [
    'bin/mosaic', 'home/tools/mosaic', 'home/.cargo/bin/mosaic', 'folder/target/mosaic', 'win/mosaic.exe',
    'new/.local/bin/mosaic', 'new/.cargo/bin/mosaic', 'new/AppData/Local/Programs/mosaic/mosaic.exe',
  ]) {
    mkdirSync(join(root, path, '..'), { recursive: true });
    writeFileSync(join(root, path), '');
    chmodSync(join(root, path), 0o755);
  }
  mkdirSync(join(root, 'decoy/mosaic'), { recursive: true });
  mkdirSync(join(root, 'plain'));
  writeFileSync(join(root, 'plain/mosaic'), '', { mode: 0o644 });
});
after(() => rmSync(root, { recursive: true }));

const find = (setting, { path = [], windows = false, home = 'home' } = {}) => {
  const found = findProgram(setting, {
    folder: join(root, 'folder'),
    home: join(root, home),
    path: path.map(p => join(root, p)).join(delimiter),
    windows,
  });
  return found?.slice(root.length + 1).replaceAll('\\', '/');
};

test('a name is looked up in PATH, then where the scripts and Cargo install', () => {
  assert.equal(find('mosaic', { path: ['bin'] }), 'bin/mosaic');
  assert.equal(find('  ', { path: ['bin'] }), 'bin/mosaic');
  assert.equal(find('mosaic'), 'home/.cargo/bin/mosaic');
  assert.equal(find('mosaic', { home: 'new' }), 'new/.local/bin/mosaic');
  assert.equal(find('mosaic', { home: 'new', windows: true }), 'new/AppData/Local/Programs/mosaic/mosaic.exe');
  assert.equal(find('other', { path: ['bin'] }), undefined);
});

test('folders, and files that are not programs, are passed over', { skip: process.platform === 'win32' }, () => {
  assert.equal(find('mosaic', { path: ['decoy', 'plain', 'bin'] }), 'bin/mosaic');
});

test('a path is taken as it is', () => {
  assert.equal(find('~/tools/mosaic'), 'home/tools/mosaic');
  assert.equal(find('${workspaceFolder}/target/mosaic'), 'folder/target/mosaic');
  assert.equal(find('./target/mosaic'), 'folder/target/mosaic');
  assert.equal(find('./missing/mosaic', { path: ['bin'] }), undefined);
});

test('.exe is added on Windows', () => {
  assert.equal(find('mosaic', { path: ['win'], windows: true }), 'win/mosaic.exe');
  assert.equal(find('mosaic.exe', { path: ['win'], windows: true }), 'win/mosaic.exe');
});

test('the panel may only show the address of the server', () => {
  const html = page('http://127.0.0.1:4100/p?a=1&b="2"', 'N');
  assert.match(html, /frame-src http:\/\/127\.0\.0\.1:4100;/);
  assert.match(html, /<iframe src="http:\/\/127\.0\.0\.1:4100\/p\?a=1&#38;b=&#34;2&#34;"/);
  assert.match(html, /default-src 'none'/);
});

test('messages are text', () => {
  assert.match(message('<b>&</b>', 'N'), /<p>&#60;b&#62;&#38;&#60;\/b&#62;<\/p>/);
});
