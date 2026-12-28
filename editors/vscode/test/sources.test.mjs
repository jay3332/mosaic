// The parts of the extension that work without the editor. Node reads the types away.

import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { after, before, test } from 'node:test';
import { page } from '../src/page.ts';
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

test('the page of the panel loads its own files and nothing else', () => {
  const html = page({ script: 'https://a/panel.js?a=1&b="2"', style: 'https://a/panel.css', module: 'https://a/<show>.wasm', all: "'self' https://*.a" }, 'N');
  const [, rules] = /Content-Security-Policy" content="([^"]*)"/.exec(html);
  assert.equal(rules.replaceAll('&#39;', "'"), "default-src 'none'; script-src 'nonce-N' 'wasm-unsafe-eval'; style-src 'nonce-N'; connect-src 'self' https://*.a; worker-src blob:");
  assert.match(html, /<script type="module" nonce="N" src="https:\/\/a\/panel\.js\?a=1&#38;b=&#34;2&#34;">/);
  assert.match(html, /data-module="https:\/\/a\/&#60;show&#62;\.wasm"/);
  // Neither has a nonce, so neither would work.
  assert.doesNotMatch(html, / on\w+=| style=/);
});
