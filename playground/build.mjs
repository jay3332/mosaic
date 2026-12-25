// Builds the compiler for the page, and what the page takes from other folders: `node build.mjs [--dev] [--web] [--show] [--fast] [--parts] [--out file]`.
//
// --dev    Builds fast and keeps the names of functions. The module is large and slow.
// --show   With all that a program needs to run here, and the generator for the web: `show.wasm`, which the page loads when somebody wants to see a
//          program or what is made of it. The generator is there because it needs much that this module has already.
// --fast   For a page that has the module on the disk, as in an editor: made for speed, and larger.
// --web    With the generator for the web, and without the rest. To try it, and to see how large it is.
// --parts  Also says where the bytes are.
// --out    Where the module goes: `mosaic.wasm` or `show.wasm` next to this file, if nothing is said.
//
// Nothing but Rust and Node is needed. `wasm-opt` isn't used: it takes 7 to 10 percent off the module, but nothing off what is left with brotli.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';
import { make } from './page.mjs';
import { parts } from './parts.mjs';

const here = dirname(fileURLToPath(import.meta.url)), root = dirname(here);
const { values: options } = parseArgs({
  options: { dev: { type: 'boolean' }, web: { type: 'boolean' }, show: { type: 'boolean' }, fast: { type: 'boolean' }, parts: { type: 'boolean' }, out: { type: 'string' } },
});
const out = resolve(options.out ?? join(here, options.show ? 'show.wasm' : 'mosaic.wasm'));
// Whoever only shows programs has no questions of an editor.
const features = options.show ? ['show', 'web'] : options.web ? ['web'] : ['ask'];

/** Builds the crate and gives the path of the module. */
const cargo = () => {
  const cargoHome = process.env.CARGO_HOME ?? join(homedir(), '.cargo');
  const flags = [
    process.env.RUSTFLAGS,
    // Messages about mistakes in the compiler have paths, which are nobody's business.
    `--remap-path-prefix=${root}=.`,
    `--remap-path-prefix=${cargoHome}=cargo`,
  ];
  const text = execFileSync('cargo', [
    'build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'mosaic_play', '--message-format', 'json-render-diagnostics',
    '--features', features.join(),
    // What runs with every key is worth more bytes than the rest. And the parser needs a third less of the browser's stack this way.
    ...(options.dev || options.fast ? [] : ['mosaic_base', 'mosaic_check', 'mosaic_syntax'].flatMap(crate => ['--config', `profile.release.package.${crate}.opt-level="s"`])),
  ], {
    cwd: root,
    maxBuffer: 1 << 30,
    stdio: ['ignore', 'pipe', 'inherit'],
    env: {
      ...process.env,
      RUSTFLAGS: flags.filter(Boolean).join(' '),
      // Only this module answers what the library is, and only programs that run need the drawings of the icons.
      MOSAIC_STD_TEXT: features.includes('ask') ? 'docs' : 'code',
      // One piece of code, so that nothing is in it twice. The names are taken out after they were counted.
      CARGO_PROFILE_RELEASE_OPT_LEVEL: options.dev ? '1' : options.fast ? '3' : 'z',
      CARGO_PROFILE_RELEASE_LTO: options.dev ? 'off' : 'fat',
      CARGO_PROFILE_RELEASE_CODEGEN_UNITS: options.dev ? '16' : '1',
      CARGO_PROFILE_RELEASE_STRIP: 'debuginfo',
    },
  }).toString();
  const made = text.split('\n').filter(Boolean).map(line => JSON.parse(line)).filter(m => m.reason === 'compiler-artifact' && m.target.name === 'mosaic_play');
  const module = made.flatMap(m => m.filenames).find(name => name.endsWith('.wasm'));
  if (!module) throw Error('cargo made no module');
  return module;
};

const built = readFileSync(cargo());
if (options.parts) parts(built);
const module = options.dev ? built : withoutNames(built);
writeFileSync(out, module);
// The page wants to know what the modules can do, and whether they are there.
if ([join(here, 'mosaic.wasm'), join(here, 'show.wasm')].includes(out)) make();

const kB = bytes => `${(bytes.length / 1000).toFixed(0)} kB`;
const brotli = brotliCompressSync(module, { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 24, [constants.BROTLI_PARAM_SIZE_HINT]: module.length } });
console.log(`${options.parts ? '\n' : ''}${relative('.', out)}: ${kB(module)}, with gzip ${kB(gzipSync(module, { level: 9 }))}, with brotli ${kB(brotli)}`);

/** Takes out the sections that only people read. */
function withoutNames(module) {
  const keep = [module.subarray(0, 8)];
  for (let at = 8; at < module.length;) {
    let i = at + 1, size = 0, shift = 0, byte;
    do {
      byte = module[i++];
      size += (byte & 127) * 2 ** shift;
      shift += 7;
    } while (byte & 128);
    if (module[at] !== 0) keep.push(module.subarray(at, i + size));
    at = i + size;
  }
  return Buffer.concat(keep);
}
