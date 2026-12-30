#!/usr/bin/env node
// Looks through what `build.mjs` has made: `node site/check.mjs [folder]`. Every link has to lead somewhere, every page has to keep to its
// budget, and nothing may come from another server.

import { globSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const out = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), 'dist');
const problems = [];
const report = (file, text) => problems.push(`${file}: ${text}`);

/** The most that a page may weigh, in bytes as they are sent. */
const LANDING = 40_000;
const FONTS = 60_000;
const PAGE = 60_000;
/** Whole programs with all their files are read, not looked at. */
const PROGRAM = 90_000;

const files = new Set(globSync('**/*', { cwd: out }).filter(f => statSync(join(out, f)).isFile()));
const read = file => readFileSync(join(out, file), 'utf8');
const packed = file => gzipSync(readFileSync(join(out, file)), { level: 9 }).length;
const pages = [...files].filter(f => f.endsWith('.html'));
const ids = new Map();
const links = [];
/** The names of types that a module of the library has too, with those modules: `reference/markdown.File` beside `reference/File`. */
const shared = new Map();
for (const [, module, name] of pages.map(f => /^reference\/([\w.]+)\.(\p{Lu}\w*)\.html$/u.exec(f)).filter(Boolean)) if (files.has(`reference/${name}.html`)) shared.set(name, [...(shared.get(name) ?? []), module]);

const VOID = new Set('area base br col embed hr img input link meta source track wbr'.split(' '));
const OPTIONAL = new Set(['html', 'head', 'body']);
const unescape = text => text.replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(n)).replace(/&amp;/g, '&');

for (const file of pages) {
  const source = read(file);
  const own = new Set();
  const open = [];
  const text = source.replace(/<!--[^]*?-->/g, '').replace(/(<(script|style)\b[^>]*>)[^]*?(<\/\2>)/g, '$1$3');
  for (const [, close, tag, rest] of text.matchAll(/<(\/?)([a-zA-Z][\w-]*)((?:\s+[^\s=>"']+(?:=(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>/g)) {
    const name = tag.toLowerCase();
    if (close) {
      if (open.at(-1) === name) open.pop();
      else {
        report(file, `</${tag}> closes nothing; open is ${open.slice(-3).join(' › ') || 'nothing'}`);
        break;
      }
      continue;
    }
    const attributes = new Map([...rest.matchAll(/([^\s=>"']+)(?:=(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)].map(m => [m[1].toLowerCase(), unescape(m[2] ?? m[3] ?? m[4] ?? '')]));
    if (attributes.has('id')) {
      const id = attributes.get('id');
      if (own.has(id)) report(file, `two elements have the name ${id}`);
      own.add(id);
    }
    for (const at of ['href', 'src']) if (attributes.has(at) && name !== 'base') links.push({ file, href: attributes.get(at), loads: at === 'src' || (name === 'link' && !/canonical|alternate/.test(attributes.get('rel'))) });
    if (name === 'img' && (!attributes.has('alt') || !attributes.has('width') || !attributes.has('height'))) report(file, `a picture without its size or a description: ${attributes.get('src')}`);
    if (attributes.has('onclick') || attributes.has('style')) report(file, `<${tag}> has its look or its script in an attribute`);
    if (!VOID.has(name) && !/\/>$/.test(`${rest}>`) && !(source.includes(`<${tag}${rest}/>`) || source.includes(`<${tag}${rest} />`))) open.push(name);
  }
  if (open.length && !open.every(tag => OPTIONAL.has(tag))) report(file, `not closed: ${open.join(' › ')}`);
  ids.set(file, own);
  // Bars and lists of pages have the name that a page has as its title.
  if (shared.size) meanings(file, text.replace(/<(nav|dialog)\b[^]*?<\/\1>/g, ''));
  if ((source.match(/<h1\b/g) ?? []).length !== 1) report(file, 'a page has one <h1>');
  if (!/<title>[^<]+<\/title>/.test(source)) report(file, 'there is no title');
  if (!/<meta name=description content="[^"]{10,}"/.test(source)) report(file, 'there is no description');
  // The levels of headings don't skip one on the way down.
  let last = 0;
  for (const [, level] of text.replace(/<(nav|dialog)\b[^]*?<\/\1>/g, '').matchAll(/<h([1-6])\b/g)) {
    if (Number(level) > last + 1) report(file, `a heading of level ${level} follows one of level ${last}`);
    last = Number(level);
  }
}

for (const file of [...files].filter(f => f.endsWith('.css'))) {
  for (const [, address] of read(file).matchAll(/url\(["']?([^)"']+)/g)) if (!files.has(join(dirname(file), address))) report(file, `${address} isn't there`);
}

// `a` could be `a.html` or `a/`, and servers don't agree on which.
for (const file of pages) if ([...files].some(f => f.startsWith(file.replace(/html$/, '').slice(0, -1) + '/'))) report(file, 'there is a folder with the same name');

for (const { file, href, loads } of links) {
  if (/^(https?:|data:|mailto:)/.test(href)) {
    if (loads) report(file, `${href} is loaded from another server`);
    continue;
  }
  const base = file === '404.html' ? 'http://x/' : `http://x/${file.replace(/(^|\/)index\.html$/, '$1')}`;
  const url = new URL(href, base);
  const path = decodeURIComponent(url.pathname.slice(1));
  const target = path === '' || path.endsWith('/') ? `${path}index.html` : files.has(path) ? path : `${path}.html`;
  // `playground/page.mjs` puts the playground there after this has looked.
  if (target === 'play/index.html' && !files.has(target)) continue;
  if (!files.has(target)) report(file, `${href} leads nowhere`);
  else if (url.hash && target.endsWith('.html') && !ids.get(target).has(decodeURIComponent(url.hash.slice(1)))) report(file, `${href}: that page has no such place`);
}

/** Links from a name that two types have must lead to the one that the text means. Where the text doesn't say it, a person has to. */
function meanings(file, source) {
  const bare = module => module.replace(/^std\./, '');
  const plain = html => unescape(html.replace(/<[^>]*>/g, ''));
  const programs = [...source.matchAll(/<pre\b[^>]*>([^]*?)<\/pre>/g)].map(m => ({ start: m.index, end: m.index + m[0].length, text: plain(m[1]) }));
  const imports = (text, name) => [...text.matchAll(/^\s*import ([\w.]+)\.\{([^}]*)\}/gm)].filter(m => m[2].split(',').some(n => n.trim() === name)).map(m => bare(m[1]));
  for (const link of source.matchAll(/<a\b[^>]*?href=(?:"([^"]*)"|([^\s>]+))[^>]*>([^]*?)<\/a>/g)) {
    const [, module, name] = /^(?:([\w.]+)\.)?(\w+)$/.exec(plain(link[3]).trim()) ?? [];
    const target = /(?:^|\/)(?:([a-z][\w.]*)\.)?(\w+)$/.exec((link[1] ?? link[2]).replace(/#.*/, ''));
    if (!shared.has(name) || target?.[2] !== name) continue;
    const modules = shared.get(name).map(bare);
    const leads = target[1] ? bare(target[1]) : '';
    const program = programs.find(p => p.start < link.index && link.index < p.end);
    const front = module ?? /([\w.]+)\.$/.exec(plain(source.slice(program?.start ?? link.index, link.index)))?.[1];
    const page = /^reference\/(?:([\w.]+)\.)?\w+\.html$/.exec(file);
    const here = front ? [bare(front)] : program ? imports(program.text, name) : [];
    const all = here.length ? here : [...new Set(programs.flatMap(p => imports(p.text, name)))];
    const says = `${name} leads to ${leads ? `that of ${leads}` : 'the one that needs no import'}`;
    if (all.length > 1) report(file, `${says}, but the page has it from ${all.join(' and from ')}`);
    else if (all.length) {
      const means = modules.includes(all[0]) ? all[0] : '';
      if (means !== leads) report(file, `${says}, and the text means that of ${all[0]}`);
    } else if (page) {
      const means = modules.includes(bare(page[1] ?? '')) ? bare(page[1]) : '';
      if (means !== leads) report(file, `${says}, and the page is about ${page[1] ? `something in ${page[1]}` : 'what is known without an import'}`);
    } else {
      const near = modules.find(m => programs.some(p => new RegExp(`^\\s*import (?:std\\.)?${m}\\b|\\b${m}\\.\\w`, 'm').test(p.text)));
      if (near || leads) report(file, `${says}, and nothing says which one is meant: import it in a program of the page`);
    }
  }
}

const css = packed('style.css');
const js = packed('script.js');
const fonts = [...files].filter(f => f.endsWith('.woff2')).reduce((sum, f) => sum + statSync(join(out, f)).size, 0);
const sizes = pages.map(file => ({ file, size: packed(file) + (file === 'index.html' ? 0 : css) + js })).sort((a, b) => b.size - a.size);
for (const { file, size } of sizes) if (size > (file === 'index.html' ? LANDING : file.startsWith('examples/') ? PROGRAM : PAGE)) report(file, `weighs ${size} bytes`);
if (fonts > FONTS) report('fonts', `weigh ${fonts} bytes together`);

const kilo = bytes => `${(bytes / 1000).toFixed(1)} kB`;
console.log(`${pages.length} pages, ${links.length} links. HTML, style and script as they are sent:`);
console.log(`  first page ${kilo(sizes.find(s => s.file === 'index.html').size)}, in the middle ${kilo(sizes[sizes.length >> 1].size)}, largest ${kilo(sizes[0].size)} (${sizes[0].file})`);
console.log(`  style ${kilo(css)}, script ${kilo(js)}, fonts ${kilo(fonts)}, list for the search ${kilo(packed('search.json'))}`);
if (problems.length) {
  console.error(problems.slice(0, 60).join('\n'));
  if (problems.length > 60) console.error(`… and ${problems.length - 60} more`);
  console.error(`${problems.length} problems`);
  process.exit(1);
}
console.log('No problems.');
