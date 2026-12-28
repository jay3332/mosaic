// Finds the program for tests: the newest one in target/, or MOSAIC_PROGRAM.
import { spawnSync } from 'node:child_process';
import { statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

function find() {
  if (process.env.MOSAIC_PROGRAM) return process.env.MOSAIC_PROGRAM;
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const built = ['debug', 'release']
    .map(kind => fileURLToPath(new URL(`../../../target/${kind}/mosaic${suffix}`, import.meta.url)))
    .map(path => ({ path, stats: statSync(path, { throwIfNoEntry: false }) }))
    .filter(({ stats }) => stats?.isFile())
    .sort((a, b) => b.stats.mtimeMs - a.stats.mtimeMs);
  return built[0]?.path;
}

export const program = find();
/** Why there is no language server, or false. A program without one ends at once. With one, it ends because there is no input. */
export const missing = !program ? 'mosaic is not built'
  : /no command/.test(spawnSync(program, ['lsp'], { input: '', encoding: 'utf8', timeout: 10_000 }).stderr) && 'mosaic has no language server yet';
