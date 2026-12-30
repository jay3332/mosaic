#!/usr/bin/env node
// Builds the site into `site/dist`.
//
//     node site/build.mjs [--mosaic path/to/mosaic] [--typst path/to/typst] [--out folder] [--no-spec] [--data]
//
// It needs the `mosaic` command for the reference, and Typst 0.15 or newer for the specification. Nothing else is installed.

import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { content, named, REPOSITORY, resolver } from './lib/content.mjs';
import { highlighter } from './lib/highlight.mjs';
import { looks as looks_of, preview, shots } from './lib/pictures.mjs';
import { writeData } from './lib/data.mjs';
import { grid, sprite } from './lib/icons.mjs';
import { layout } from './lib/layout.mjs';
import { html, markdown } from './lib/render.mjs';
import { searchIndex } from './lib/search.mjs';
import { addSpecification } from './lib/specification.mjs';

/** Where the site will be. This is the only place that knows it. */
export const ADDRESS = 'https://jay3332.github.io/mosaic/';

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);
const { values: options } = parseArgs({
  options: { mosaic: { type: 'string' }, typst: { type: 'string', default: 'typst' }, out: { type: 'string', default: join(here, 'dist') }, 'no-spec': { type: 'boolean' }, data: { type: 'boolean' } },
});
const started = performance.now();
const out = resolve(options.out);
const command = options.mosaic ? resolve(options.mosaic) : ['release', 'debug'].map(kind => join(root, 'target', kind, 'mosaic')).find(existsSync);
if (!command) fail('There is no `mosaic` command in `target`. Build it with `cargo build --release -p mosaic_cli`, or name one with `--mosaic`.');

const site = await content({ root, command, cache: join(here, '.cache') });
const highlight = highlighter(root);
if (!options['no-spec']) await addSpecification(site, { root, typst: options.typst, highlight });

const target = resolver(site, root);

rmSync(out, { recursive: true, force: true });
const written = new Map();
const write = (path, data) => {
  mkdirSync(dirname(join(out, path)), { recursive: true });
  writeFileSync(join(out, path), data);
  written.set(path, data);
};

// Files that are used by every page have a sign of their content in the address, because browsers keep them.
const assets = {};
for (const name of ['style.css', 'landing.css', 'spec.css', 'script.js', 'icons.js', 'packages.js']) {
  const data = shrink(readFileSync(join(here, name), 'utf8'), name);
  assets[name] = { data, address: `${name}?${createHash('sha256').update(data).digest('hex').slice(0, 8)}` };
  if (name !== 'landing.css') write(name, data);
}
cpSync(join(here, 'fonts'), join(out, 'fonts'), { recursive: true });
cpSync(join(here, 'files'), out, { recursive: true });

const render = layout({ site, root, command, address: ADDRESS, repository: REPOSITORY, assets, highlight });
for (const page of site.pages.values()) {
  // Links between pages are relative, so the site works at any address.
  const up = '../'.repeat(page.path.split('/').length - 1);
  const href = (path, hash = '') => (path === page.path && hash ? '' : path === '' ? up || './' : up + path) + (hash && `#${hash}`);
  const link = value => {
    const found = target(page, value);
    return found.href ?? (href(found.page.path, found.hash) || './');
  };
  const typeLink = source => (name, before) => {
    const found = named(site, page, name, source, before);
    return found && found.page !== page && !found.word ? href(found.page.path, found.hash) : undefined;
  };
  const context = {
    link,
    href,
    code: (text, language) => highlight(text, language, typeLink(text)),
    inlineCode: text => highlight(text, 'mosaic'),
    preview: (name, alt) => preview(join(here, 'files'), name, alt, href),
    looks: (name, looks, alt) => looks_of(join(here, 'files'), name, looks, alt, href),
    icons: list => grid(list, href('icons-all.svg')),
    shots: name => shots(join(here, 'files'), name, page.title, href),
  };
  write(file(page.path, '.html'), render(page, html(page.blocks, context), context));

  const absolute = value => {
    const found = target(page, value);
    return found.href ?? ADDRESS + (/\.\w+$/.test(found.page.path) && !found.page.blocks ? found.page.path : file(found.page.path, '.md')) + (found.hash && `#${found.hash}`);
  };
  const lead = page.lead ? `${page.lead}\n\n` : '';
  if (page.kind !== 'landing') write(file(page.path, '.md'), `# ${page.code ? `\`${page.title}\`` : page.title}\n\n${lead}${markdown(page.blocks, { link: absolute })}\n`);
}

write('icons-all.svg', sprite([...site.pages.values()].find(p => p.icons).icons));
write('404.html', render.missing());
// What the site in Mosaic reads, see `src/`. Nobody needs it in a browser yet.
if (options.data) writeData(site, { write, target, highlight, command, root });
write('search.json', JSON.stringify(searchIndex(site)));
write('llms.txt', render.list(path => ADDRESS + file(path, '.md')));
write('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${[...site.pages.keys()].map(path => `<url><loc>${ADDRESS}${path}</loc></url>`).join('\n')}\n</urlset>\n`);
write('.nojekyll', '');
console.log(`${site.pages.size} pages in ${((performance.now() - started) / 1000).toFixed(1)} s, from ${site.version}`);

/** The file of a page: `guide/` is in `guide/index.html` and `guide.md`, and the first page in `index.html`. */
function file(path, extension) {
  if (path === '' || (path.endsWith('/') && extension === '.html')) return `${path}index${extension}`;
  return path.replace(/\/$/, '') + extension;
}

/** Leaves out comments and space. Short enough for what is written here, and nothing that could change what it does. */
function shrink(text, name) {
  if (name.endsWith('.css')) return text.replace(/\/\*[^]*?\*\//g, '').replace(/\s+/g, ' ').replace(/ ?([{};,>]) ?/g, '$1').replace(/: /g, ':').replace(/;}/g, '}').trim();
  return text.replace(/^\s*\/\/.*$/gm, '').replace(/^\s*\/\*\*[^]*?\*\/\s*$/gm, '').replace(/\n\s+/g, '\n').replace(/\n+/g, '\n').trim();
}

function fail(message) {
  console.error(message);
  process.exit(1);
}
