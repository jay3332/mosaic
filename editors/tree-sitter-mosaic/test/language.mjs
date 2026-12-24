// Loads the grammar as WebAssembly, built from the sources beside this file.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Language, Parser } from 'web-tree-sitter';

const grammar = fileURLToPath(new URL('..', import.meta.url));

/** @returns {Promise<{ language: Language, parser: Parser }>} */
export async function loadLanguage() {
  const scratch = mkdtempSync(join(tmpdir(), 'mosaic-grammar-'));
  try {
    const wasm = join(scratch, 'mosaic.wasm');
    execFileSync('tree-sitter', ['build', '--wasm', '--output', wasm, grammar], { stdio: ['ignore', 'ignore', 'inherit'] });
    await Parser.init();
    const language = await Language.load(readFileSync(wasm));
    const parser = new Parser();
    parser.setLanguage(language);
    return { language, parser };
  } finally {
    rmSync(scratch, { recursive: true });
  }
}
