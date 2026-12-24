// Checks that every Mosaic file in the repository and every complete example in the design documents parses without a
// syntax error, using the `tree-sitter` command.
//
//   node test/sources.mjs [file or folder…]

import { spawnSync } from 'node:child_process';
import { globSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const grammar = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const root = resolve(grammar, '../..');

/** Documents about syntax that is planned, but not part of the grammar yet. */
const PLANNED = new Set(['additions.md']);

/** The fenced `mosaic` blocks of a Markdown file. Those with `…` are sketches, not code. */
export function snippets(path) {
  const found = [];
  let block = null;
  readFileSync(path, 'utf8').split('\n').forEach((line, i) => {
    if (block) {
      if (line.trimEnd() === block.fence) {
        if (!block.lines.some(l => l.includes('…'))) found.push(block);
        block = null;
      } else {
        block.lines.push(line.slice(block.indent));
      }
      return;
    }
    const open = /^( *)```mosaic\s*$/.exec(line);
    if (open) block = { fence: `${open[1]}\`\`\``, indent: open[1].length, line: i + 1, lines: [] };
  });
  return found.map(b => ({ line: b.line, text: `${b.lines.join('\n')}\n` }));
}

/** Whether the examples of a document, by its path from the root, are Mosaic of today. Reports show mistakes, too, and plans what isn't there yet. */
export const isCurrent = (/** @type {string} */ path) =>
  !/^docs[\\/](?:work[\\/]|design[\\/]additions\.md$)/.test(path);

function main(args) {
  const inputs = args.length > 0 ? args.map(a => resolve(a)) : ['std', 'examples', 'docs/design'].map(d => join(root, d));
  const files = inputs.flatMap(path => statSync(path).isDirectory()
    ? globSync('**/*.{mos,md}', { cwd: path }).filter(name => !PLANNED.has(name)).map(name => join(path, name))
    : [path]).sort();
  const scratch = mkdtempSync(join(tmpdir(), 'mosaic-snippets-'));
  try {
    /** @type {Map<string, string>} */
    const labels = new Map();
    for (const file of files) {
      const label = relative(root, file);
      if (file.endsWith('.mos')) {
        labels.set(file, label);
        continue;
      }
      if (args.length === 0 && !isCurrent(label)) continue;
      for (const { line, text } of snippets(file)) {
        const copy = join(scratch, `${labels.size}.mos`);
        writeFileSync(copy, text);
        labels.set(copy, `${label}, block at line ${line}`);
      }
    }
    const list = join(scratch, 'paths');
    writeFileSync(list, [...labels.keys()].join('\n'));
    const { stdout, stderr, error } = spawnSync(
      'tree-sitter',
      ['parse', '--grammar-path', grammar, '--quiet', '--stat', '--paths', list],
      { cwd: scratch, encoding: 'utf8', maxBuffer: 1 << 28 },
    );
    if (error) throw error;
    const failures = stdout.split('\n').filter(l => l.includes('\t'));
    for (const line of failures) {
      const [path, ...rest] = line.split('\t');
      console.error(`${labels.get(path.trim()) ?? path.trim()}: ${rest.join(' ').replace(/^.*?\(/, '(')}`);
    }
    const total = /Total parses: (\d+)/.exec(stdout)?.[1];
    if (total !== String(labels.size)) {
      console.error(stderr);
      throw new Error(`parsed ${total ?? 'no'} of ${labels.size} sources`);
    }
    console.log(`${labels.size - failures.length} of ${labels.size} sources parse`);
    return failures.length === 0;
  } finally {
    rmSync(scratch, { recursive: true });
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2)) ? 0 : 1;
}
