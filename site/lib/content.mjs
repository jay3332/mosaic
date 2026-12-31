// Everything that the site shows, as pages without a look. Nothing is kept here twice: chapters come from `docs/guide`, the
// reference from the `mosaic` command, the programs from `examples`. Only what stands nowhere else is written in `site/pages` and
// `site/tutorials`.
//
// A page: { path, source?, title, heading?, number?, description, blocks, sections, kind }. A section of the site has a list of groups,
// each with a title and pages in the order in which they are read.

import { existsSync, globSync, readFileSync, statSync } from 'node:fs';
import { basename, dirname, join, normalize, posix, relative } from 'node:path';
import { icons } from './icons.mjs';
import { landing } from './landing.mjs';
import { inlines, parse, plain, slug, walk, walkInlines } from './markdown.mjs';
import { mosaic, parallel } from './mosaic.mjs';
import { packages, state } from './packages.mjs';

/** A program with more lines than this has a page for each of its files, and not all of them on one. */
const LARGE = 2000;

export const REPOSITORY = 'https://github.com/jay3332/mosaic';

const text = value => ({ type: 'text', text: value });
const code = value => ({ type: 'code', text: value });
const paragraph = source => ({ type: 'paragraph', inline: inlines(source) });
const heading = (level, value, id = slug(value)) => ({ type: 'heading', level, id, inline: inlines(value) });
const program = (value, language = 'mosaic', info = '') => ({ type: 'code', language, info, text: value.replace(/\n+$/, '') });
const link = (href, ...children) => ({ type: 'link', href, children });

/** The first sentences of a page, for search engines and lists. */
export function describe(blocks, most = 170) {
  const first = blocks.find(b => b.type === 'paragraph');
  return first ? shorten(plain(first.inline), most) : '';
}

export function shorten(value, most) {
  const flat = value.replace(/\s+/g, ' ').trim();
  if (flat.length <= most) return flat;
  const sentence = flat.slice(0, most + 1).match(/^.*[.!?](?=\s)/);
  if (sentence && sentence[0].length > 50) return sentence[0];
  return flat.slice(0, most).replace(/[\s,;:]+\S*$/, '') + ' …';
}

/** Which commands the text uses that `mosaic` doesn't have. */
export function missing(blocks, commands) {
  const used = new Set();
  const look = (source, pattern) => [...source.matchAll(pattern)].forEach(([, name]) => used.add(name));
  walk(blocks, b => b.type === 'code' && ['sh', 'console'].includes(b.language) && look(b.text, /^(?:\$ )?mosaic ([a-z]+)/gm));
  walkInlines(blocks, i => i.type === 'code' && look(i.text, /^mosaic ([a-z]+)/g));
  return [...used].filter(name => !commands.includes(name));
}

/** Says before the first heading which commands of a page aren't there yet. It goes away by itself when they are. */
function admit(blocks, commands) {
  const names = missing(blocks, commands).map(name => `\`mosaic ${name}\``);
  if (!names.length || blocks.some(b => b.type === 'paragraph' && /being written/.test(plain(b.inline)))) return;
  const list = names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)} are` : `${names[0]} is`;
  const first = blocks.findIndex(b => b.type === 'heading');
  blocks.splice(first < 0 ? blocks.length : first, 0, { type: 'quote', blocks: [paragraph(`Not everything here works yet: ${list} [being written](/status).`)] });
}

/** Reads what the site is made of. */
export async function content({ root, command, cache }) {
  const read = path => readFileSync(join(root, path), 'utf8');
  const ask = await mosaic(command, cache);
  // `reference` has what a name is without an import, and `modules` what modules of the library call the same.
  const site = { pages: new Map(), sections: [], reference: new Map(), modules: new Map(), version: (await ask.text('--version')).trim() };
  const add = page => {
    const other = site.pages.get(page.path);
    if (other) throw new Error(`Two pages want to be at ${page.path}: ${other.source ?? other.declared} and ${page.source ?? page.declared}`);
    page.description ??= describe(page.blocks);
    // The first words of a chapter are larger.
    if (/^(guide|tutorials|agents|examples|reference|spec)\//.test(page.path) && page.blocks[0]?.type === 'paragraph' && !page.kind && plain(page.blocks[0].inline).length < 360) page.blocks[0].lead = true;
    site.pages.set(page.path, page);
    return page;
  };
  const document = (source, page) => {
    const { matter, body } = frontMatter(read(source));
    const parsed = parse(body);
    // A chapter ends with links to the ones beside it, for those who read it on GitHub. Here buttons lead there.
    const last = parsed.blocks.at(-1);
    if (last?.type === 'paragraph' && last.inline.some(i => i.type === 'link' && plain(i.children) === 'Contents')) parsed.blocks.splice(parsed.blocks.at(-2)?.type === 'rule' ? -2 : -1);
    const name = plain(parsed.title ?? []);
    const [, number, title] = /^(?:(\d+) )?(.*)$/.exec(name);
    return add({ source, title, number: number && Number(number), blocks: parsed.blocks, description: matter.description, ...page });
  };

  site.sections.push(await learn(), await reference(), examples(), agents());
  add({ path: '', kind: 'landing', title: 'Mosaic, a language for user interfaces', description: 'One program for the web, desktop, phones and terminals. What it promises is code that the compiler can check.', blocks: [], body: context => landing(context) });
  document('site/pages/install.md', { path: 'install' });
  const status = document('site/pages/status.md', { path: 'status', base: 'README.md' });
  const readme = parse(read('README.md')).blocks;
  const from = readme.findIndex(b => b.id === 'where-things-stand');
  status.blocks.push(...readme.slice(from + 1, from + 1 + readme.slice(from + 1).findIndex(b => b.type === 'heading')).flatMap(states));
  const list = await packages(command);
  const shelf = document('site/pages/packages.md', { path: 'packages', packages: true });
  shelf.blocks.push({ type: 'paragraph', inline: state(list, new Date()) });
  if (list?.length) shelf.blocks.push({ type: 'packages', list });
  for (const section of site.sections) {
    const all = section.groups.flatMap(g => g.pages);
    all.forEach((page, i) => Object.assign(page, { section, before: all[i - 1], after: all[i + 1] }));
  }
  const { commands } = site.pages.get('reference/command');
  for (const page of site.pages.values()) if (/^(guide|tutorials|agents)\/./.test(page.path)) admit(page.blocks, commands.map(c => c.name));
  return site;

  /** The table with the state of each part, which its second cell begins with in bold, as one part of the page for each state. */
  function states(block) {
    if (block.type !== 'table') return [block];
    const found = new Map();
    for (const [name, [state, ...rest]] of block.rows) {
      if (state?.type !== 'strong') throw new Error(`README.md doesn't say first how far ${plain(name)} is`);
      const word = plain(state.children).replace(/\W+$/, '');
      const says = rest.map((i, n) => (n === 0 && i.type === 'text' ? { ...i, text: i.text.replace(/^[,\s]+/, '').replace(/^./, c => c.toUpperCase()) } : i));
      found.set(word, [...(found.get(word) ?? []), { type: 'paragraph', inline: [{ type: 'strong', children: name }, { type: 'break' }, ...says] }]);
    }
    return [...found].flatMap(([word, list]) => [{ type: 'heading', level: 2, id: word.toLowerCase().replace(/ /g, '-'), inline: [{ type: 'text', text: word }] }, ...list]);
  }

  // --- The guide and the tutorials

  function learn() {
    const overview = document('docs/guide/README.md', { path: 'guide/' });
    const chapters = new Map();
    for (const file of globSync('docs/guide/*.md', { cwd: root }).sort()) {
      if (file.endsWith('README.md')) continue;
      const path = `guide/${basename(file, '.md').replace(/^\d+-/, '')}`;
      chapters.set(basename(file), document(file, { path }));
    }
    // The overview has the parts of the guide, each with its list of chapters.
    const groups = [];
    let current;
    for (const block of overview.blocks) {
      if (block.type === 'heading' && block.level === 2) current = { title: plain(block.inline), pages: [] };
      if (block.type !== 'list' || !block.ordered || !current) continue;
      for (const [first] of block.items) {
        const target = first.inline.find(i => i.type === 'link')?.href;
        const page = chapters.get(target);
        if (!page) throw new Error(`docs/guide/README.md has ${target} in its list, which isn't there`);
        page.summary = plain(first.inline.slice(first.inline.findIndex(i => i.type === 'link') + 1)).replace(/^:\s*/, '');
        current.pages.push(page);
        chapters.delete(target);
      }
      groups.push(current);
    }
    const from = [...chapters.values()].filter(p => p.path.startsWith('guide/from-'));
    const rest = [...chapters.values()].filter(p => !from.includes(p));
    if (rest.length) throw new Error(`docs/guide/README.md doesn't have ${rest.map(p => p.source).join(', ')} in its lists`);
    if (from.length) groups.splice(1, 0, { title: 'If you come from somewhere else', pages: from });
    const tutorials = globSync('site/tutorials/*.md', { cwd: root }).sort();
    if (tutorials.length) {
      const pages = tutorials.map(file => {
        const name = basename(file, '.md').replace(/^\d+-/, '');
        const page = document(file, { path: `tutorials/${name}` });
        // What it will look like comes after the first words.
        if (existsSync(join(root, `site/files/previews/tutorial-${name}.webp`))) {
          page.blocks.splice(1, 0, { type: 'preview', name: `tutorial-${name}`, alt: `${page.title}, as it is at the end`, window: true });
          page.shot = `tutorials-${name}`;
        }
        return page;
      });
      groups.push({ title: 'Tutorials', pages: [document('site/pages/tutorials.md', { path: 'tutorials/', list: pages }), ...pages] });
    }
    // What the person who changes the guide has to know isn't for the one who reads it.
    const end = overview.blocks.findLastIndex(b => b.type === 'rule');
    if (end > 0) overview.blocks.length = end;
    return { id: 'guide', title: 'Guide', groups: [{ title: '', pages: [overview] }, ...groups] };
  }

  // --- The reference: the library, the language, the command and its messages

  async function reference() {
    const groups = [];
    const intro = document('site/pages/reference.md', { path: 'reference/' });
    groups.push({ title: '', pages: [intro] });

    // The rules of the language, one page for each part.
    const language = parse(read('docs/design/language.md'));
    const about = JSON.parse(read('site/pages/language.json'));
    const parts = [];
    for (const block of language.blocks) {
      if (block.type === 'heading' && block.level === 2) parts.push({ head: block, blocks: [] });
      else parts.at(-1)?.blocks.push(block);
    }
    groups.push({
      title: 'Language',
      pages: parts.map(({ head, blocks }) => {
        const [, number, title] = /^(\d+) (.*)$/.exec(plain(head.inline));
        const page = { path: `reference/language/${slug(title.split(':')[0])}`, source: 'docs/design/language.md', title, number: Number(number), ids: [head.id], blocks: raise(blocks) };
        page.description = about[title.split(':')[0]];
        if (!page.description) {
          page.description = shorten(plain(blocks.find(b => b.type === 'paragraph')?.inline ?? head.inline), 150);
          console.warn(`site/pages/language.json has nothing about ${title}, so its first sentences stand there`);
        }
        return add(page);
      }),
    });

    // The words of the language, all on one page, and the library, in the order of its files. What the language itself has of a type,
    // such as `int`, stands on the page of what the library adds to it.
    const { found } = await ask.ask('docs');
    const answers = await parallel(found, async ({ name, kind, signature, import: module }) => {
      const shown = (await ask.ask('docs', name)).shown.find(s => s.name === name && s.kind === kind && !s.declarations === !signature && s.import === module);
      if (!shown) throw new Error(`mosaic docs knows ${kind} ${name}, but doesn't show it`);
      return shown;
    });
    const library = answers.filter(s => s.declarations);
    const inside = new Map(answers.filter(s => !s.declarations).map(s => [s.name, s]));
    const components = new Set(library.filter(s => s.kind === 'component').map(s => s.name.toLowerCase()));
    const areas = new Map();
    // Of two with one name, the one that is known without an import has the name as its address, and the other one has its module in front.
    const known = new Set(library.filter(s => !s.import).map(s => s.name));
    for (const shown of library) {
      // Some systems take `Image` and `image` for the same file.
      let name = shown.name === 'T?' ? 'optional' : shown.name;
      if (shown.kind !== 'component' && components.has(name.toLowerCase())) name += `-${shown.kind}`;
      const { file } = shown.declarations[0];
      if (!areas.has(file)) areas.set(file, []);
      const own = shown.kind === 'type' && !shown.import ? inside.get(name) : undefined;
      if (own) inside.delete(name);
      const isSecond = shown.import && (known.has(shown.name) || site.reference.has(shown.name));
      const page = add(entry(shown, `reference/${isSecond ? `${shown.import}.` : ''}${name}`, own));
      areas.get(file).push(page);
      if (isSecond) {
        page.title = `${shown.import}.${shown.name}`;
        site.modules.set(shown.name, [...(site.modules.get(shown.name) ?? []), { page, hash: '' }]);
      } else site.reference.set(shown.name, { page, hash: '' });
    }
    // Who comes with the name alone finds the other one from here.
    for (const [name, others] of site.modules) {
      const { blocks } = site.reference.get(name).page;
      const end = blocks.findIndex(b => b.type === 'heading');
      const lead = ({ page }) => ({ type: 'paragraph', inline: [text('The module '), code(page.module), text(' has something with this name, too: '), link(`/${page.path}`, code(page.title)), text('.')] });
      blocks.splice(end < 0 ? blocks.length : end, 0, ...others.map(lead));
    }
    const words = document('site/pages/words.md', { path: 'reference/words' });
    for (const [title, kinds] of [['Words', ['word']], ['Types that are always there', ['type', 'trait']], ['On every enum and struct', ['member']]]) {
      const list = [...inside.values()].filter(s => kinds.includes(s.kind));
      if (!list.length) continue;
      words.blocks.push(heading(2, title));
      for (const { names, docs, example, kind } of list) {
        const id = names.join('-').replace(/[^\w-]/g, '');
        words.blocks.push({ type: 'heading', level: 3, id, inline: names.flatMap((n, i) => (i ? [text(', '), code(n)] : [code(n)])) }, ...parse(docs).blocks);
        if (example) words.blocks.push(program(example.text));
        for (const n of names) if (!site.reference.has(n)) site.reference.set(n, { page: words, hash: id, word: kind === 'word' });
      }
    }
    const list = icons(read('std/icons/lucide.mos'));
    const all = document('site/pages/icons.md', { path: 'reference/icons', wide: true, icons: list });
    all.blocks.push({ type: 'icons', list });
    groups[0].pages.push(words, all);
    const names = JSON.parse(read('site/pages/areas.json'));
    // A new file of the library has its own name until somebody gives it a better one and a place.
    for (const file of areas.keys()) {
      if (file in names) continue;
      const own = file.replace(/^.*\//, '').replace('.mos', '').replaceAll('_', ' ');
      names[file] = own[0].toUpperCase() + own.slice(1);
      console.warn(`site/pages/areas.json has no name for ${file}, so it is called “${names[file]}”`);
    }
    for (const [file, title] of Object.entries(names)) if (areas.has(file)) groups.push({ title, pages: areas.get(file), file });

    // The command.
    const help = await ask.text('help');
    const commands = [...help.matchAll(/^ {2}([a-z]+) {2,}(\S.*)$/gm)].map(([, name, docs]) => ({ name, docs }));
    const overview = document('site/pages/command.md', { path: 'reference/command' });
    for (const { name, docs } of commands) overview.blocks.push(heading(2, `mosaic ${name}`), paragraph(`${docs}.`), program((await ask.text('help', name)).split('\n').slice(2).join('\n'), 'text'));
    overview.commands = commands;

    // Its messages.
    const codes = (await ask.ask('explain')).codes;
    const explained = await parallel(codes, c => ask.ask('explain', c.code));
    const messages = document('site/pages/messages.md', { path: 'reference/messages/' });
    const families = Map.groupBy(explained, c => c.code.split('.')[0]);
    const pages = [];
    for (const [family, list] of families) {
      messages.blocks.push(heading(2, family), {
        type: 'table',
        align: ['', ''],
        head: [],
        rows: list.map(c => [[link(`/reference/messages/${c.code}`, code(c.code))], inlines(c.title)]),
      });
      for (const c of list) {
        const blocks = [paragraph(c.text)];
        if (c.wrong) blocks.push(heading(2, 'Wrong'), program(c.wrong));
        if (c.right) blocks.push(heading(2, 'Right'), program(c.right));
        pages.push(add({ path: `reference/messages/${c.code}`, title: c.code, code: true, lead: `${c.title}.`, severity: c.severity, blocks, description: `${c.title}. ${shorten(c.text, 120)}`, up: messages }));
      }
    }
    messages.children = pages;
    groups.push({ title: 'Command', pages: [overview, messages] });
    return { id: 'reference', title: 'Reference', groups };
  }

  /** The page of one name of the library. */
  function entry(shown, path, own) {
    const colors = JSON.parse(read('site/shots/tokens.json'));
    const blocks = [];
    const [first] = shown.declarations;
    blocks.push(program(shown.declarations.length === 1 ? first.signature : [...new Set(shown.declarations.filter(d => d.kind !== 'extend').map(d => d.signature))].join('\n') || first.signature));
    const docs = shown.declarations.filter(d => d.docs).map(d => d.docs);
    if (own) docs.unshift(own.docs);
    // What a theme is for stands at the head of its file.
    if (shown.kind === 'theme' && !docs.length) docs.push(/^(\/\/!.*\n)+/.exec(read(first.file))[0].replace(/^\/\/! ?/gm, ''));
    for (const d of docs) blocks.push(...parse(d).blocks);
    const seen_as = ['component', 'theme'].includes(shown.kind) && preview(shown.name);
    if (seen_as) {
      // The picture and its program say more than the first line of the declaration.
      if (!first.signature.includes('<')) blocks.shift();
      const after = blocks.findIndex((b, i) => i && b.type !== 'paragraph' && b.type !== 'list');
      blocks.splice(after < 0 ? blocks.length : after, 0, { type: 'preview', ...seen_as, alt: seen_as.looks ? 'The program below' : `${shown.name}, painted from the program below` }, program(seen_as.text));
    }
    if (own?.example) blocks.push(program(own.example.text));
    if (shown.example) {
      const { file, line, text: source } = shown.example;
      if (file) blocks.push(heading(2, 'In a program'));
      blocks.push(program(source));
      if (file) blocks.push({ type: 'paragraph', inline: [text('From '), link(`/${file}#L${line}`, code(file.replace(/^examples\//, ''))), text('.')] });
    }
    const titles = { property: 'Properties', event: 'Events', field: 'Fields', state: 'State', case: 'Cases', token: 'Tokens', const: 'Constants', computed: 'Values', func: 'Functions' };
    for (const declaration of shown.declarations) {
      const groups = Map.groupBy(declaration.parts ?? [], p => p.kind);
      const suffix = shown.declarations.length > 1 && declaration.kind === 'extend' && /[<:]/.test(declaration.signature) ? declaration.signature.replace(/^extend\s*/, '') : '';
      for (const [kind, title] of Object.entries(titles)) {
        const parts = groups.get(kind);
        if (!parts) continue;
        const full = suffix && suffix !== 'List<T>' && !/^<\w+> [\w<>]+$/.test(suffix) ? `${title} of \`${suffix}\`` : title;
        const last = blocks.findLast(b => b.type === 'heading');
        if (!(last && plain(last.inline) === plain(inlines(full)))) blocks.push(heading(2, full));
        if (shown.name === 'Base' && kind === 'token') blocks.push({ type: 'paragraph', inline: [text('The two squares at a color are what it is in light and in dark.')] });
        blocks.push({ type: 'members', items: parts.map(p => ({ id: `${p.kind === 'event' ? 'on-' : ''}${p.name}`, code: p.signature, docs: p.docs ? inlines(p.docs) : [], colors: kind === 'token' && shown.name === 'Base' ? colors[p.name] ?? colors[p.signature.split(':')[0]] : undefined })) });
      }
    }
    if (shown.kind === 'component' && shown.name !== 'View') blocks.push({ type: 'paragraph', inline: [text('It also takes everything that '), link('/reference/View', text('all views')), text(' take.')] });
    const seen = new Map();
    walk(blocks, b => {
      const items = b.type === 'heading' ? [b] : b.type === 'members' ? b.items : [];
      for (const item of items) {
        const count = seen.get(item.id) ?? 0;
        seen.set(item.id, count + 1);
        if (count) item.id += `-${count + 1}`;
      }
    });
    const summary = docs[0] ? plain(parse(docs[0]).blocks[0].inline) : '';
    return { path, title: shown.name, module: shown.import, code: true, kind: shown.kind, blocks, description: summary ? shorten(summary, 170) : `${first.signature.replace(/^extend(<[^>]*>)? /, `${shown.kind} `)} of Mosaic's library${first.parts ? `, with ${shorten(first.parts.map(p => p.name).join(', '), 120)}` : ''}.`, summary: shorten(summary, 90), declared: `${first.file}#L${first.line}` };
  }

  /** The small program in `site/previews` that shows a component. Its first lines say how it is painted. */
  function preview(component) {
    const name = component.replace(/(?<=[a-z])(?=[A-Z])/g, '_').toLowerCase();
    const file = `site/previews/src/${name}.mos`;
    if (!existsSync(join(root, file)) || !existsSync(join(root, `site/files/previews/${name}.webp`))) return;
    const text = read(file);
    const looks = /^\/\/! themes (.*)$/m.exec(text)?.[1].split(' ');
    return { name, text: text.replace(/^(\/\/! .*\n)+\n*/, ''), window: /^\/\/! window$/m.test(text), looks };
  }

  // --- Programs

  function examples() {
    const intro = document('site/pages/examples.md', { path: 'examples/' });
    const single = globSync('examples/*.mos', { cwd: root }).sort().map(file => add(listing([file], `examples/${basename(file, '.mos')}`)));
    const packages = folder =>
      globSync(`${folder}/mosaic.toml`, { cwd: root }).sort().map(file => {
        const at = dirname(file);
        const files = globSync('**/*.{mos,md}', { cwd: join(root, at) }).filter(f => f.endsWith('.mos')).sort((a, b) => (basename(b) === 'main.mos') - (basename(a) === 'main.mos') || a.localeCompare(b));
        return add(listing(files.map(f => `${at}/${f}`), at, at));
      });
    const groups = [
      { title: 'In one file', pages: single },
      { title: 'Apps', pages: packages('examples/{mail,apps/*}') },
      { title: 'Translated from other languages', pages: packages('examples/ports/*') },
    ];
    return { id: 'examples', title: 'Examples', groups: [{ title: '', pages: [intro] }, ...groups.filter(g => g.pages.length)] };
  }

  /** The beginning of a program without what it says about itself, for one that has no picture. */
  function peek(text) {
    const lines = text.split('\n').filter(line => !/^\s*\/\//.test(line));
    return lines.slice(lines.findIndex(line => line && !/^import\b/.test(line))).slice(0, 14).join('\n');
  }

  /** A program with its files, read from the first line to the last. A large one begins with its first file, and the others have their own pages. */
  function listing(files, path, folder) {
    const sources = files.map(file => ({ file, text: read(file) }));
    const about = sources.map(({ text }) => [...text.matchAll(/^\/\/! ?(.*)$/gm)].map(m => m[1]).join('\n'));
    const name = folder ? basename(folder) : basename(files[0], '.mos');
    const title = name[0].toUpperCase() + name.slice(1).replace(/[_-]/g, ' ');
    const readme = folder && existsSync(join(root, folder, 'README.md')) ? parse(read(`${folder}/README.md`)) : undefined;
    const blocks = readme ? raise(readme.blocks, 0) : parse(about[0]).blocks;
    const lines = sources.map(s => s.text.trimEnd().split('\n').length);
    // What the program looks like comes before the first heading, and before the program.
    const shot = path.replace(/^examples\//, '').replace(/\/$/, '').replaceAll('/', '-');
    const shown = existsSync(join(root, `site/files/shots/${shot}.webp`)) ? shot : undefined;
    const parts = sources.map(({ file }, i) => {
      const name = folder ? relative(folder, file).replace(/^src\//, '') : basename(file);
      return { name, id: slug(name), lines: lines[i] };
    });
    const total = lines.reduce((a, b) => a + b, 0);
    const alone = total > LARGE ? parts.slice(1) : [];
    // The first page is `puzzles/` then, because a page and a folder can't have the same name.
    if (alone.length) parts[0].path = path = `${path}/`;
    for (const part of alone) part.path = `${path}${part.name.replace(/\.mos$/, '').replaceAll('/', '-')}`;
    const end = blocks.findIndex(b => b.type !== 'paragraph');
    blocks.splice(end < 0 ? blocks.length : end, 0, ...(shown ? [{ type: 'shots', name: shown }] : existsSync(join(root, `site/files/previews/example-${shot}.webp`)) ? [{ type: 'preview', name: `example-${shot}`, alt: `${title}, painted from the program below`, window: true }] : []), ...(parts.length > 1 ? [{ type: 'files', files: parts }] : []));
    const code = ({ file, text }) => ({ ...program(text.replace(/^(\/\/!.*\n)+\n*/, '')), numbered: true, file, info: '' });
    const together = alone.length ? sources.slice(0, 1) : sources;
    for (const [i, source] of together.entries()) {
      if (sources.length > 1) {
        blocks.push(heading(2, parts[i].name));
        const words = i || readme ? about[i] : '';
        if (words) blocks.push(...parse(words).blocks);
      }
      blocks.push(code(source));
    }
    const page = { path, source: folder ?? files[0], base: readme && `${folder}/README.md`, title: readme ? plain(readme.title ?? [text(title)]) : title, blocks, kind: 'program', peek: peek(sources[0].text), shot: existsSync(join(root, `site/files/shots/${shot}-card.webp`)) ? shot : undefined, files: together.map((s, i) => ({ file: s.file, lines: lines[i] })), count: sources.length, lines: total, description: describe(blocks) };
    const own = alone.map((part, i) => {
      const [source, words] = [sources[i + 1], about[i + 1]];
      const list = { type: 'files', files: parts, at: part.path };
      const kindName = `${title}, ${part.lines.toLocaleString('en')} line${part.lines === 1 ? '' : 's'}`;
      return add({ path: part.path, source: source.file, title: part.name, code: true, up: page, kind: 'program', kindName, files: [{ file: source.file, lines: part.lines }], count: 1, lines: part.lines, blocks: [...(words ? parse(words).blocks : []), code(source), list], description: shorten(`${part.name} of ${title}. ${words.split('\n')[0]}`, 170), quiet: true });
    });
    own.forEach((one, i) => Object.assign(one, { before: own[i - 1] ?? page, after: own[i + 1] }));
    return page;
  }

  // --- For programs that write programs

  function agents() {
    const intro = document('site/pages/agents.md', { path: 'agents/' });
    const skills = globSync('skills/*/SKILL.md', { cwd: root }).sort((a, b) => (dirname(a) < dirname(b) ? -1 : 1)).map(file => {
      const at = dirname(file);
      const parts = globSync('references/*.md', { cwd: join(root, at) }).sort();
      const page = document(file, { path: `agents/${basename(at)}${parts.length ? '/' : ''}`, title: basename(at), code: true });
      page.references = parts.map(f => document(`${at}/${f}`, { path: `agents/${basename(at)}/${basename(f, '.md')}`, up: page }));
      return page;
    });
    const groups = [{ title: '', pages: [intro] }, { title: 'Skills', pages: skills }];
    for (const skill of skills) if (skill.references.length) groups.push({ title: `Part of ${skill.title}`, pages: skill.references });
    return { id: 'agents', title: 'Agents', groups };
  }
}

/** The headings of a part that becomes a page of its own, one level higher. */
function raise(blocks, by = 1) {
  walk(blocks, b => b.type === 'heading' && (b.level = Math.max(2, b.level - by)));
  return blocks;
}

function frontMatter(source) {
  const match = /^---\n([^]*?)\n---\n/.exec(source);
  if (!match) return { matter: {}, body: source };
  return { matter: Object.fromEntries([...match[1].matchAll(/^(\w+):\s*(.*)$/gm)].map(m => [m[1], m[2].replace(/^"(.*)"$/, '$1')])), body: source.slice(match[0].length) };
}

/** The module that a program imports a name from: `std.binary` in `import std.binary.{Reader}`. */
const importOf = (source, name) => [...source.matchAll(/^import ([\w.]+)\.\{([^}]*)\}/gm)].find(([, , names]) => names.split(',').some(n => n.trim() === name))?.[1];

/**
 * The page of a type in a program, which a module of the library can call the same as another one that is known without an import. What says
 * which of them it is, the first of these counts: the module in front of the name, the import in the program, an import in another program on
 * the page, the module that the page itself is from. Nothing if the program has a type of its own with this name.
 * @param before What stands in front of the name in `source`.
 */
export function named(site, page, name, source, before) {
  const known = site.reference.get(name);
  const others = site.modules.get(name);
  if (!others) return known;
  const bare = module => module.replace(/^std\./, '');
  const of = module => others.find(one => bare(one.page.module) === bare(module)) ?? (module.startsWith('std.') ? known : undefined);
  const programs = [];
  if (!page.path.startsWith('reference/')) walk(page.blocks, b => b.type === 'code' && programs.push(b.text));
  const declares = new RegExp(`^\\s*(?:export )?(?:struct|enum|component|trait|type|service|theme) ${name}\\b`, 'm');
  const front = /([\w.]+)\.$/.exec(before)?.[1];
  const module = front ?? importOf(source, name);
  if (module) return of(module);
  if (programs.length && declares.test(source)) return;
  const elsewhere = programs.map(text => importOf(text, name)).find(Boolean);
  if (elsewhere) return of(elsewhere);
  if (programs.some(text => declares.test(text))) return;
  return page.module ? (of(page.module) ?? known) : known;
}

/**
 * Finds where links lead. Links in documents are paths in the repository, as on GitHub. What has a page here leads to it, and everything
 * else to GitHub.
 */
export function resolver(site, root) {
  const bySource = new Map();
  for (const page of site.pages.values()) {
    if (!page.source) continue;
    if (!bySource.has(page.source)) bySource.set(page.source, []);
    bySource.get(page.source).push(page);
  }
  for (const page of site.pages.values()) for (const f of page.files ?? []) if (!bySource.has(f.file)) bySource.set(f.file, [page]);
  bySource.set('spec', [site.pages.get('spec/')]).set('spec/README.md', [site.pages.get('spec/')]);
  bySource.set('examples', [site.pages.get('examples/')]).set('skills', [site.pages.get('agents/')]);

  /** The heading of a file on the page of its program. */
  const place = (page, file) => (page.files.length > 1 ? slug(file.slice(page.source.length + 1).replace(/^src\//, '')) : '');

  /** Gives `{ page, hash }`, or `{ href }` for what is elsewhere. */
  return (page, href) => {
    if (/^[a-z]+:/.test(href)) return { href };
    const [path, hash = ''] = href.split('#');
    if (href.startsWith('/')) {
      const inside = path.slice(1);
      const target = site.pages.get(inside) ?? bySource.get(inside)?.[0];
      if (target) return { page: target, hash: target.files ? place(target, inside) : hash };
      if (inside === 'llms.txt') return { page: { path: inside }, hash };
      if (existsSync(join(root, inside))) return { href: `${REPOSITORY}/blob/main/${inside}${hash && `#${hash}`}` };
      throw new Error(`${page.source ?? page.path}: there is no page ${href}`);
    }
    const file = path ? posix.normalize(posix.join(posix.dirname(page.base ?? page.source ?? ''), path)).replace(/\/$/, '') : page.source;
    const pages = bySource.get(file)?.filter(Boolean);
    if (pages?.length) {
      if (!hash) return { page: pages[0], hash: pages[0].files ? place(pages[0], file) : hash };
      for (const p of pages) {
        if (p.ids?.includes(hash)) return { page: p, hash: '' };
        let found = false;
        walk(p.blocks, b => (found ||= b.id === hash || b.items?.some?.(i => i.id === hash)));
        if (found) return { page: p, hash };
      }
      throw new Error(`${page.source}: ${href} leads to a heading that isn't there`);
    }
    if (!existsSync(join(root, file))) throw new Error(`${page.source}: ${href} leads nowhere`);
    return { href: `${REPOSITORY}/${statSync(join(root, file)).isDirectory() ? 'tree' : 'blob'}/main/${file}${hash && `#${hash}`}` };
  };
}
