// Tries the setup in a real Neovim. Set NVIM_PROGRAM if it is not in PATH. Without one the test is skipped.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { delimiter } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = path => fileURLToPath(new URL(path, import.meta.url));
const nvim = process.env.NVIM_PROGRAM ?? 'nvim';
const missing = spawnSync(nvim, ['--version']).error;

test('colors, folds, indentation, language server and preview', { skip: missing && 'Neovim is not installed' }, () => {
  execFileSync('tree-sitter', ['build', '--output', here('../parser/mosaic.so'), here('../../tree-sitter-mosaic')]);
  const { status, stderr } = spawnSync(
    nvim,
    ['--headless', '--clean', '--cmd', `set runtimepath^=${here('..')}`, '-l', here('check.lua'), here('../../..')],
    { encoding: 'utf8', timeout: 120_000, env: { ...process.env, PATH: here('bin') + delimiter + process.env.PATH } },
  );
  assert.equal(status, 0, stderr);
});
