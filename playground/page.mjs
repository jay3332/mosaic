// Puts together what the page needs besides its own files: `node page.mjs [--out folder]`.
//
// made/grammar.js   the colors, out of `editors/prism`
// made/icons.js     the pictures, out of `std/icons`
// made/drawings.js  all pictures of `std/icons`, which the page loads when somebody looks at an icon
// made/programs.js  the programs to begin with, out of `programs/` and `examples/`
// made/about.js     how large the modules are, out of `mosaic.wasm` and `show.wasm`
// made/logo.svg     out of `branding`
//
// They are not in the repository, so they are never older than what they come from.
//
// --out  Also copies everything that a server needs into this folder, and nothing else.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { brotliCompressSync, gzipSync } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url)), root = dirname(here), made = join(here, 'made');
/** @param {string} path */
const read = path => readFileSync(join(root, path), 'utf8');

/** The larger programs, from the easiest to the hardest. `hello` isn't one of them, because the first small one shows the same. */
const larger = ['counter', 'invite_row', 'todo', 'pomodoro', 'checkout', 'files', 'album', 'chat', 'settings', 'dashboard', 'sketch', 'kernels'];
const icons = [
  'arrow_down', 'arrow_left', 'arrow_up', 'check', 'chevron_down', 'chevron_up', 'circle_question_mark', 'link', 'monitor', 'moon', 'play', 'rotate_cw', 'square', 'sun', 'trash', 'x',
  // The kinds of what can be written: `complete.js` says which is for what.
  'blocks', 'braces', 'circle_dot', 'component', 'diamond', 'folder', 'hash', 'key', 'list', 'package', 'parentheses', 'tag', 'variable', 'zap',
];

/** `invite_row` is called "Invite row". @param {string} name */
const titleOf = name => (name[0].toUpperCase() + name.slice(1)).replaceAll('_', ' ');
/** A program says in its first line what it is about. @param {string} name @param {string} text @param {boolean} isSmall */
const program = (name, text, isSmall) => {
  const [, about] = /^\/\/! (.+)$/m.exec(text.split('\n', 1)[0]) ?? [];
  if (!about) throw Error(`${name}: the first line has to say what the program is about, after //!`);
  return { name, title: titleOf(name), about: about.replace(/\.$/, ''), text, isSmall };
};

export const make = () => {
  mkdirSync(made, { recursive: true });
  /** @param {string} name @param {string} from @param {string} text */
  const write = (name, from, text) => writeFileSync(join(made, name), `// Made by page.mjs out of ${from}. Change that, not this.\n${text}`);

  write('grammar.js', 'editors/prism/mosaic.js', `// @ts-nocheck\n/** @type {any} */\nconst Prism = { languages: {} };\n${read('editors/prism/mosaic.js')}export default Prism.languages.mosaic;\n`);

  const all = read('std/icons/lucide.mos');
  const drawings = new Map([...all.matchAll(/const (\w+): IconData =\s+IconData\(\s*"[^"]*",\s*path: "([^"]*)"/g)].map(([, name, path]) => [name, path])), license = `/*\n${read('std/icons/LICENSE').trim()}\n*/\n/** @type {Record<string, string>} */\n`;
  write('icons.js', 'std/icons/lucide.mos', `${license}export const icons = {\n${icons.map(name => {
    if (!drawings.has(name)) throw Error(`std/icons has no ${name}`);
    return `  ${name}: '${drawings.get(name)}',\n`;
  }).join('')}};\n`);
  write('drawings.js', 'std/icons/lucide.mos', `${license}export const drawings = ${JSON.stringify(Object.fromEntries(drawings))};\n`);

  const small = readdirSync(join(here, 'programs')).filter(name => name.endsWith('.mos')).sort();
  const programs = [
    // Their numbers are only for the order.
    ...small.map(file => program(file.slice(0, -4).replace(/^\d+_/, ''), read(`playground/programs/${file}`), true)),
    ...larger.map(name => program(name, read(`examples/${name}.mos`), false)),
  ];
  const twice = programs.find(({ name }, i) => programs.findIndex(other => other.name === name) !== i);
  if (twice) throw Error(`two programs are called ${twice.name}`);
  write('programs.js', 'playground/programs and examples', `/** @type {{ name: string, title: string, about: string, text: string, isSmall: boolean }[]} */\nexport const examples = ${JSON.stringify(programs, null, 1)};\n`);

  /** @param {string} name */
  const sizeOf = name => existsSync(join(here, name)) ? statSync(join(here, name)).size : 0;
  const bytes = sizeOf('mosaic.wasm'), show = sizeOf('show.wasm');
  if (!bytes) console.warn('There is no mosaic.wasm yet: node build.mjs makes it.');
  if (!show) console.warn("There is no show.wasm yet, so the page can't run programs: node build.mjs --show makes it.");
  write('about.js', 'the modules', `/** The size of the module without compression. */\nexport const bytes = ${bytes || 6_000_000};\n/** The size of the module that shows programs and makes web pages, or 0 if there is none here. */\nexport const show = ${show};\n/** What comes of it over the network, or less if the server packs it better. */\nexport const showPacked = ${show && gzipSync(readFileSync(join(here, 'show.wasm'))).length};\n`);

  cpSync(join(root, 'branding/logo.svg'), join(made, 'logo.svg'));
};

/** What a server needs. */
const site = ['index.html', 'style.css', 'mosaic.wasm', 'show.wasm', 'page', 'compiler', 'made'];

/** @param {string} out */
const copy = out => {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const name of site) if (name !== 'show.wasm' || existsSync(join(here, name))) cpSync(join(here, name), join(out, name), { recursive: true });
};

/** The sizes of everything but the modules. */
export const sizes = () => {
  const files = site.filter(name => !name.endsWith('.wasm')).flatMap(name => name.includes('.') ? [name] : readdirSync(join(here, name)).map(file => `${name}/${file}`));
  return files.map(file => {
    const content = readFileSync(join(here, file));
    return { file, raw: content.length, gzip: gzipSync(content, { level: 9 }).length, brotli: brotliCompressSync(content).length };
  });
};

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const { values: { out } } = parseArgs({ options: { out: { type: 'string' } } });
  make();
  // What nobody needs before looking at an icon is counted alone.
  const isLater = (/** @type {{ file: string }} */ { file }) => file === 'made/drawings.js', files = sizes(), all = files.filter(file => !isLater(file)), later = files.find(isLater), sum = (/** @type {'raw' | 'gzip' | 'brotli'} */ of) => `${(all.reduce((sum, file) => sum + file[of], 0) / 1000).toFixed(0)} kB`;
  console.log(`The page without the module: ${all.length} files, ${sum('raw')}, with gzip ${sum('gzip')}, with brotli ${sum('brotli')}. Later, for icons: ${((later?.brotli ?? 0) / 1000).toFixed(0)} kB with brotli`);
  if (out) {
    if (resolve(out) === here || relative(resolve(out), here).split('/').every(part => part === '..')) throw Error(`${out} has the playground in it, and would be emptied`);
    copy(resolve(out));
    console.log(`Everything that a server needs is in ${out}`);
  }
}
