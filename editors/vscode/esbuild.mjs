// Bundles the extension and the page of its panel into dist/, and copies what is shared with others: the grammar into
// syntaxes/, show.wasm, which runs programs in the panel, into dist/, and the guides for agents into agents/, which has the
// form of a plugin for Cursor.
//
//   node esbuild.mjs [--production | --watch]

import { copyFileSync, cpSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build as buildOnce, context } from 'esbuild';

const production = process.argv.includes('--production');
const here = path => fileURLToPath(new URL(path, import.meta.url));

copyFileSync(here('../textmate/mosaic.tmLanguage.json'), here('syntaxes/mosaic.tmLanguage.json'));

const guides = here('../../skills/');
rmSync(here('agents/mosaic/skills'), { recursive: true, force: true });
for (const name of readdirSync(guides).filter(name => existsSync(join(guides, name, 'SKILL.md')))) {
  cpSync(join(guides, name), here(`agents/mosaic/skills/${name}`), { recursive: true });
}

/** Runs programs in the panel. It is made of Rust, which takes minutes, so this only takes what is there. */
const module = here('../../playground/show.wasm');
const missing = 'There is no playground/show.wasm, which runs programs in the preview. `node playground/build.mjs --show --fast` makes it.';
rmSync(here('dist/show.wasm'), { force: true });
if (!existsSync(module) && production) {
  console.error(missing);
  process.exit(1);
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

/** `thread:player` is the thread of the playground in which programs run, as one text: pages of extensions can't begin threads from files. */
const thread = {
  name: 'thread',
  setup: build => {
    build.onResolve({ filter: /^thread:player$/ }, () => ({ path: here('../../playground/compiler/player.js'), namespace: 'thread' }));
    build.onLoad({ filter: /.*/, namespace: 'thread' }, async ({ path }) => {
      const { outputFiles, metafile } = await buildOnce({
        entryPoints: [path], absWorkingDir: here('.'), bundle: true, write: false, format: 'iife', target: 'es2023', minify: production, metafile: true,
      });
      return { contents: outputFiles[0].text, loader: 'text', watchFiles: Object.keys(metafile.inputs).map(here) };
    });
  },
};

const shared = {
  absWorkingDir: here('.'),
  bundle: true,
  minify: production,
  sourcemap: !production,
  logLevel: 'info',
};
const builds = await Promise.all([
  context({
    ...shared,
    entryPoints: ['src/extension.ts'],
    outfile: 'dist/extension.js',
    // Given by the editor.
    external: ['vscode'],
    format: 'cjs',
    platform: 'node',
    target: 'node20',
    // The packages come both as CommonJS and as modules, and bundle to half the size as modules.
    mainFields: ['module', 'main'],
    metafile: true,
    plugins: [licenses],
  }),
  context({
    ...shared,
    entryPoints: [{ in: 'panel/main.ts', out: 'panel' }, { in: 'panel/panel.css', out: 'panel' }],
    outdir: 'dist',
    format: 'esm',
    // The Chromium of the oldest editor that is supported.
    target: 'chrome122',
    plugins: [thread],
  }),
]);

for (const build of builds) {
  if (process.argv.includes('--watch')) {
    await build.watch();
  } else {
    await build.rebuild();
    await build.dispose();
  }
}
if (existsSync(module)) copyFileSync(module, here('dist/show.wasm'));
else console.warn(missing);
