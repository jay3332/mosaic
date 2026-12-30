// Puts a program together the way the code generator does it: only the parts of the runtime that are used, constants written in, short names, no spaces.
// Used by the examples, the tests and the measurements. `node build.mjs` builds every example into bench/web/apps/mosaic.
import { createRequire } from 'node:module';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { modules, parts, reserved, shortened, words } from './names.js';

const here = dirname(fileURLToPath(import.meta.url)), bench = resolve(here, '../../../bench/web');
const find = createRequire(join(bench, 'package.json')).resolve, load = name => import(pathToFileURL(find(name)));

/** The source of a runtime module with only these parts. */
export const source = (name, used) => {
  const flags = 1 | (used.includes('WATCH') && 2) | (used.includes('ASYNC') && 4);
  const text = readFileSync(join(here, 'src', name + '.js'), 'utf8').split('\n').filter(line => {
    const part = /\/\/\?(\w+)\s*$/.exec(line)?.[1];
    if (part && !(part in parts)) throw Error(`${name}.js: ${part} is not in names.js`);
    return !part || used.includes(part);
  }).join('\n').replace(/export const ALL = \d/, 'export const ALL = ' + flags);
  if (!used.includes('GUEST') || name === 'part') return text;
  // Imports may come twice, but not with the same names.
  const known = /import \{([^}]*)\} from '.\/part.js'/.exec(text)?.[1] ?? '', more = ['activeHere', 'atPoint', 'everywhere', 'hear', 'goesTo', 'guests', 'isOfPage', 'leavesTo', 'outerOf', 'scrollerAround', 'seenBox', 'voiceHome', 'watchRoots'].filter(name => !known.includes(name));
  return `import { ${more} } from './part.js'; ` + words.reduce((text, [from, to]) => text.replaceAll(from, to), text);
};
/** Gives properties short names, the most used first. */
export const shorten = code => {
  const count = new Map, name = /(?<![\w$])[_$][a-zA-Z]\w*/g, variable = /(?<![\w$.`'"])[_$][a-zA-Z]\w*(?=\s*[,})=])/.exec(code);
  if (variable) throw Error(`${variable[0]} is a variable, and names like this are for properties: ${code.slice(variable.index - 60, variable.index + 60)}`);
  for (const [n] of code.matchAll(name)) if (shortened.test(n)) count.set(n, (count.get(n) || 0) + 1);
  // The minifier takes the letters for variables in this order too, so that few different ones are frequent.
  const letters = 'etnriaosclufdpmhgvybxCwkDEOSATMNRIPLBFUHzjGWVKqYXZJQ', short = new Map;
  let i = 0;
  for (const [n] of [...count].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))) {
    let to;
    do to = letters[i % 52] + (letters[(i / 52 | 0) - 1] ?? ''), i++; while (reserved.includes(to));
    short.set(n, to);
  }
  return code.replace(name, n => short.get(n) ?? n);
};
/** A program as one script: a file, or `contents`. */
export const bundle = async (entry, used, { small = true, format = 'iife', contents } = {}) => {
  const { rolldown } = await load('rolldown'), { minify } = await load('rolldown/utils');
  const use = used === 'all' ? Object.keys(parts).filter(p => p !== 'GUEST') : used, src = join(here, 'src') + '/';
  const build = await rolldown({
    input: entry || 'start',
    platform: 'browser',
    treeshake: { moduleSideEffects: id => !id.startsWith(src) && id !== 'mosaic', propertyReadSideEffects: false, unknownGlobalSideEffects: false },
    onLog() {},
    plugins: [{
      name: 'runtime',
      resolveId: id => id === 'mosaic' || id === 'start' ? id : null,
      load: id => id === 'start' ? contents : id === 'mosaic' ? modules.map(m => `export * from ${JSON.stringify(src + m + '.js')};`).join('\n')
        : id.startsWith(src) ? source(id.slice(src.length, -3), use) : null,
    }],
  });
  const { output } = await build.generate({ format, comments: false, minify: false });
  await build.close();
  if (!small) return output[0].code;
  const result = await minify('app.js', shorten(output[0].code), { module: true, compress: { target: 'es2023', passes: 3 }, mangle: { toplevel: true }, codegen: { removeWhitespace: true, legalComments: 'none' } });
  if (result.errors?.length) throw Error(JSON.stringify(result.errors));
  // The function around the script is of no use in a module, where nothing is global.
  return result.code.trim().replace(/^\(function\(\)\{([^]*)\}\)\(\);?$/, '$1').replace(/^\(\(\)=>\{([^]*)\}\)\(\);?$/, '$1');
};
export const smallCss = css => css.replace(/\/\*[^]*?\*\//g, '').replace(/\s+/g, ' ').replace(/ ?([{},;>]) ?/g, '$1').replace(/: /g, ':').replaceAll(';}', '}').trim();

/** The example `name` as files: `examples/<name>/{app.js, app.css, index.html, parts.json}`. */
export const example = async (name, small = true) => {
  const folder = join(here, 'examples', name), read = file => existsSync(join(folder, file)) ? readFileSync(join(folder, file), 'utf8') : '';
  const files = { 'index.html': read('index.html') }, css = small ? smallCss(read('app.css')) : read('app.css');
  if (read('app.js')) files['app.js'] = await bundle(join(folder, 'app.js'), JSON.parse(read('parts.json')), { small });
  // Spaces between elements would be nodes, and nodes are found by their place.
  files['index.html'] = files['index.html'].replace(/>\s+</g, '><').trim().replace('/*css*/', () => css);
  return files;
};
if (process.argv[1] === fileURLToPath(import.meta.url)) for (const name of readdirSync(join(here, 'examples'))) {
  const out = join(bench, 'apps/mosaic', name);
  mkdirSync(out, { recursive: true });
  for (const [file, text] of Object.entries(await example(name))) writeFileSync(join(out, file), text);
  for (const file of readdirSync(join(here, 'examples', name))) if (/^bench\.json$|\.mos$/.test(file)) cpSync(join(here, 'examples', name, file), join(out, file));
}
