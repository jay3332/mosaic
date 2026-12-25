// Bundles the extension into dist/, and copies the grammar, which the other editors share, into syntaxes/, and the guides for
// agents into agents/, which has the form of a plugin for Cursor.
//
//   node esbuild.mjs [--production | --watch]

import { copyFileSync, cpSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { context } from 'esbuild';

const production = process.argv.includes('--production');
const here = path => fileURLToPath(new URL(path, import.meta.url));

copyFileSync(here('../textmate/mosaic.tmLanguage.json'), here('syntaxes/mosaic.tmLanguage.json'));

const guides = here('../../skills/');
rmSync(here('agents/mosaic/skills'), { recursive: true, force: true });
for (const name of readdirSync(guides).filter(name => existsSync(join(guides, name, 'SKILL.md')))) {
  cpSync(join(guides, name), here(`agents/mosaic/skills/${name}`), { recursive: true });
}

/** Writes the licenses of the packages in the bundle beside it, which they ask for. */
const licenses = {
  name: 'licenses',
  setup: build => build.onEnd(({ metafile }) => {
    const folders = Object.keys(metafile?.inputs ?? {}).flatMap(path => /^.*node_modules\/(?:@[^/]+\/)?[^/]+/.exec(path) ?? []);
    const texts = [...new Set(folders)].sort().map(folder => {
      const { name, version, license } = JSON.parse(readFileSync(here(join(folder, 'package.json')), 'utf8'));
      const file = readdirSync(here(folder)).find(f => /^licen[cs]e/i.test(f));
      if (!file) throw new Error(`${name} has no license file`);
      return `${name} ${version} (${license})\n\n${readFileSync(here(join(folder, file)), 'utf8').trim()}\n`;
    });
    writeFileSync(here('dist/licenses.txt'), texts.join(`\n${'-'.repeat(80)}\n\n`));
  }),
};

const build = await context({
  absWorkingDir: here('.'),
  entryPoints: ['src/extension.ts'],
  outfile: 'dist/extension.js',
  bundle: true,
  // Given by the editor.
  external: ['vscode'],
  format: 'cjs',
  platform: 'node',
  target: 'node20',
  // The packages come both as CommonJS and as modules, and bundle to half the size as modules.
  mainFields: ['module', 'main'],
  minify: production,
  sourcemap: !production,
  metafile: true,
  plugins: [licenses],
  logLevel: 'info',
});

if (process.argv.includes('--watch')) {
  await build.watch();
} else {
  await build.rebuild();
  await build.dispose();
}
