// Writes the pages as data for the site in Mosaic: one JSON file for each page, and one with the list of all pages. The types are those of
// `src/content.mos` and `src/catalog.mos`: an enum is an object with one entry, and a field that has its default is left out.

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { named } from './content.mjs';
import { looked_for } from './layout.mjs';
import { inlines } from './markdown.mjs';
import { table } from './packages.mjs';
import { picture } from './pictures.mjs';
import { goes_on } from './render.mjs';
import { is, parse, walk } from '../spec/tree.mjs';

/** The classes of `highlight.mjs`. */
const KINDS = { k: 'keyword', h: 'name', d: 'declared', s: 'string', e: 'number', n: 'number', r: 'comment', bad: 'wrong', good: 'right' };

/** What something takes stands out where it is explained, and not in programs. */
const MEMBER_KINDS = { ...KINDS, a: 'declared' };

/** The notes in the specification that say what they are about. */
const NOTES = ['example', 'choice', 'open', 'algorithm', 'error', 'warning', 'stop', 'limit'];

/**
 * Writes all pages below `data/`.
 *
 * @param {object} site What `content` gives.
 * @param {object} options `write(path, text)` puts a file beside those of the site, `target(page, href)` is the resolver of `content.mjs`,
 *   `highlight(text, language, link)` colors a program, `command` is the `mosaic` command and `root` the folder of the repository.
 */
export function writeData(site, { write, target, highlight, command, root }) {
  write('data/catalog.json', JSON.stringify(catalog(site)));
  write('data/first.json', JSON.stringify(first({ root, command, highlight })));
  const all = [...site.pages.values()];
  for (const page of all) {
    if (page.kind === 'landing') continue;
    const context = writer(page, { site, target, highlight, root });
    const groups = lists_of(page);
    const blocks = [...page.blocks.flatMap(context.block), ...lists(groups, page, context, highlight)];
    write(`data/${file(page.path)}.json`, JSON.stringify(short({
      path: address(page),
      title: page.title,
      is_code: !!page.code,
      is_wide: page.kind === 'program' || !page.section || page.wide || groups.some(is_gallery),
      above: above(page),
      description: page.description,
      up: page.up && address(page.up),
      source: page.source ?? page.declared,
      piece: page.section ? undefined : all.indexOf(page) + 1,
      lead: page.lead && context.line(inlines(page.lead)),
      blocks,
    })));
  }
}

/** `guide/` is in `guide.json`, beside the folder `guide`. */
const file = path => path.replace(/\/$/, '');
const address = page => `/${file(page.path)}`;

/** An object without what the program assumes anyway. */
const short = object => Object.fromEntries(Object.entries(object).filter(([, value]) => value !== undefined && value !== '' && value !== false && value !== 0));

/** The list of all pages, for the bar at the side, the links to what comes next, and titles of pages that aren't loaded yet. */
function catalog(site) {
  const entry = p => short({ path: address(p), title: p.title, is_code: !!p.code, number: p.number && String(p.number) });
  return { sections: site.sections.map(s => ({ path: address(s.groups[0].pages[0]), title: s.title, groups: s.groups.map(g => ({ title: g.title, entries: g.pages.map(entry) })) })) };
}

/** The word above the title of a page. */
function above(page) {
  const { section } = page;
  const isFirst = section?.groups[0].pages[0] === page;
  const word = page.kindName ?? (page.number && page.path.startsWith('guide/') ? `Chapter ${page.number}` : page.kind === 'program' ? count(page) : (page.kind ?? page.severity ?? (isFirst || page.list ? '' : (section?.groups.find(g => g.pages.includes(page))?.title ?? ''))));
  return word && word[0].toUpperCase() + word.slice(1);
}

const count = page => `${page.lines.toLocaleString('en')} lines${page.count > 1 ? ` in ${page.count} files` : ''}`;

/** The pages that a page lists: the first one of a section has all of them, and the one of the tutorials its own. */
function lists_of(page) {
  if (page.list) return [{ title: '', pages: page.list }];
  return page.section?.groups[0].pages[0] === page && page.path !== 'guide/' ? page.section.groups.filter(g => g.title) : [];
}

const is_gallery = group => group.pages.some(p => p.shot);

/** Pages with a few words about each. */
function lists(groups, page, { line }, highlight) {
  const is_folded = groups.length > 6;
  const link = p => short({ title: p.title, to: `/${p.path}`, is_code: !!p.code });
  const first = is_folded ? looked_for(page.path, groups) : [];
  return [...(first.length ? [{ chips: { title: 'Looked for most', cards: first.map(link) } }] : []), ...groups.map(g => ({
    cards: {
      title: g.title,
      id: g.title.toLowerCase().replace(/[^a-z]+/g, '-'),
      is_gallery: is_gallery(g),
      is_folded,
      cards: g.pages.map(p => short({ ...link(p), about: line(inlines(p.summary ?? p.description)), picture: p.shot, peek: is_gallery(g) && !p.shot && p.peek ? colored(highlight(p.peek, 'mosaic')) : undefined })),
    },
  }))];
}

/** What turns the blocks of `markdown.mjs` into those of `content.mos`. */
function writer(page, { site, target, highlight, root }) {
  const place = (path, hash) => (path === page.path && hash ? `/${path}` : `/${path}`).replace(/(.)\/$/, '$1') + (hash ? `#${hash}` : '');
  const lead = href => {
    const found = target(page, href);
    return found.href ?? place(found.page.path, found.hash);
  };
  const typeLink = source => (name, before) => {
    const found = named(site, page, name, source, before);
    return found && found.page !== page && !found.word ? place(found.page.path, found.hash) : undefined;
  };
  const program = (source, language, kinds) => colored(highlight(source, language, typeLink(source)), kinds);

  /** Nested looks become a flat list, because a `Span` holds no other. */
  const line = (items, look = {}) => join_words(items.flatMap(i => {
    switch (i.type) {
      case 'text': return short({ text: i.text, ...look });
      case 'code': return colored(highlight(i.text, 'mosaic')).map(w => ({ ...w, ...look, style: code_in(look) }));
      case 'strong': return line(i.children, { ...look, style: 'strong' });
      case 'em': return line(i.children, { ...look, style: 'slanted' });
      case 'break': return { text: '\n' };
      case 'image': return [];
      case 'link': return line(i.children, { ...look, to: lead(i.href) });
    }
    throw new Error(`no data for ${i.type}`);
  }));
  const block = b => {
    switch (b.type) {
      case 'heading': return { heading: { level: b.level, id: b.id, words: line(b.inline) } };
      case 'paragraph': return b.inline.every(i => i.type === 'image') ? [] : { text: { words: line(b.inline), is_lead: !!b.lead } };
      case 'code': return { program: { name: b.info ?? '', code: program(b.text, b.language), goes_on: goes_on(b) } };
      case 'rule': return 'line';
      case 'image': return [];
      case 'quote': return { note: { kind: 'plain', blocks: b.blocks.flatMap(block) } };
      case 'list': return { list: { marks: b.ordered ? b.items.map((_, i) => `${b.start + i}.`) : [], items: b.items.map(i => i.flatMap(block)) } };
      case 'table': return { table: { head: b.head.some(c => c.length) ? b.head.map(c => line(c)) : [], at_end: b.align.map(a => a === 'end'), is_long: b.head.length > 2 && b.rows.some(r => r.some(c => join_words(line(c)).map(w => w.text).join('').length > 100)), rows: b.rows.map(r => r.map(c => line(c))) } };
      case 'members': return { members: b.items.map(m => short({ id: m.id, code: program(m.code, 'mosaic', MEMBER_KINDS), docs: m.docs?.length ? line(m.docs) : undefined, colors: m.colors })) };
      case 'files': return { files: b.files.map(f => ({ name: f.name, to: f.path ? place(f.path, '') : place(page.path, f.id), lines: f.lines })) };
      case 'preview': return b.looks ? { looks: { says: b.alt, all: looks(join(root, 'site/files'), b) } } : { preview: preview(join(root, 'site/files'), b) };
      case 'icons': return { icons: b.list };
      case 'packages': return block(table(b.list));
      case 'shots': return { shots: { name: b.name, title: page.title } };
      case 'html': return blocksOf(parse(b.html.replace(/(<[a-z][^>]*?) class=([\w-]+)/g, '$1 class="$2"')), href => (/^[a-z]+:/.test(href) ? href : at(href, page.path)));
    }
    throw new Error(`no data for ${b.type}`);
  };
  return { line, block };
}

/** A picture and its size, which comes first so that nothing moves when the picture arrives. */
function painted(folder, name) {
  const [, width, height] = /width=(\d+) height=(\d+)/.exec(picture(folder, name, '', file => file)).map(Number);
  return { name, width, height };
}

/** What a component or a small program looks like, on a phone and with more room. */
function preview(folder, { name, alt, window }) {
  const wide = `previews/${name}-wide`;
  return { label: alt, is_window: !!window, narrow: painted(folder, `previews/${name}`), wide: painted(folder, existsSync(join(folder, `${wide}.webp`)) ? wide : `previews/${name}`) };
}

/** The same program with several themes. The first one has no name in its file. */
function looks(folder, { name, looks }) {
  return looks.map((theme, i) => ({ theme, picture: painted(folder, `previews/${name}${i ? `-${theme.toLowerCase()}` : ''}`) }));
}

const code_in = look => (look.style === 'strong' ? 'strong_code' : 'code');

/** Neighbors that look alike become one. */
function join_words(words) {
  const out = [];
  for (const word of words) {
    const last = out.at(-1);
    if (last && ['kind', 'style', 'to'].every(name => last[name] === word[name])) last.text += word.text;
    else out.push({ ...word });
  }
  return out;
}

/** A formula can end with a space where the words after it begin with one. */
const one_space = words => words.map((w, i) => (w.style === 'formula' && words[i + 1]?.text.startsWith(' ') ? { ...w, text: w.text.trimEnd() } : w));

/** The HTML of `highlight.mjs` as words with a kind. */
function colored(html, kinds = KINDS) {
  const bare = text => text.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
  const parts = [...html.matchAll(/<(?:i|a) class=(\w+)(?: href="([^"]*)")?>([^<]*)<\/[ia]>|([^<]+)/g)];
  return join_words(parts.map(([, kind, href, marked, rest]) => short({ text: bare(marked ?? rest), kind: kinds[kind], to: href && bare(href) })));
}

/** The place that a relative address leads to from a page. */
function at(href, path) {
  const { pathname, hash } = new URL(href, `http://site/${path}`);
  return pathname.replace(/(.)\/$/, '$1') + hash;
}

// --- The specification, whose chapters are HTML

const STYLES = { strong: 'strong', dfn: 'strong', em: 'slanted' };
const blockTags = /^(p|h\d|ul|ol|dl|div|table|figure|pre|aside|li|hr)$/;

/** Blocks from the elements that `spec.mjs` writes. What Mosaic has no view for keeps its words. */
function blocksOf(nodes, link) {
  const line = (node, look = {}) => one_space(join_words([node].flat().flatMap(n => {
    if (typeof n === 'string') return short({ text: n.replace(/[ \n]+/g, ' '), ...look });
    if (n.tag === 'raw') return { text: n.raw, ...look };
    if (n.tag === 'math') return formula(n.children).map(w => ({ ...w, ...(look.to && { to: look.to }) }));
    if (n.tag === 'code') return n.children.flatMap(c => line(c, { ...look, style: code_in(look) }));
    if (n.tag === 'a') return line(n.children, { ...look, to: link(n.attrs.href) });
    if (n.tag === 'br') return { text: '\n' };
    if (n.tag === 'wbr') return { text: ' ' };
    const kind = KINDS[n.attrs.class];
    return line(n.children, { ...look, ...(STYLES[n.tag] && { style: STYLES[n.tag] }), ...(is(n, 'span', 'label') && !look.style && { style: 'label' }), ...(n.tag === 'i' && kind && { kind }) });
  })));
  /** Texts and elements in a line beside blocks form a paragraph. */
  const inside = children => {
    const out = [];
    let open = [];
    const close = () => {
      const words = line(open);
      if (words.some(w => w.text.trim())) out.push({ text: { words, is_lead: false } });
      open = [];
    };
    for (const child of children) {
      if (typeof child !== 'string' && blockTags.test(child.tag)) {
        close();
        out.push(...block(child));
      } else open.push(child);
    }
    close();
    return out;
  };
  const block = n => {
    const names = (n.attrs.class ?? '').split(' ');
    const note = names.find(name => NOTES.includes(name)) ?? (names.includes('note') ? 'plain' : undefined);
    if (/^h\d$/.test(n.tag)) {
      const [number, title] = [true, false].map(which => line(n.children.filter(c => !!is(c, 'span', 'number') === which)));
      return [{ heading: { level: Number(n.tag[1]), id: n.attrs.id ?? '', words: title.map((w, i) => (i ? w : { ...w, text: w.text.trimStart() })), ...(number.length && { number: number[0].text.trim() }) } }];
    }
    if (is(n, 'div') && names.includes('scroll') && find(n, c => is(c, 'math') && c.attrs.display)) return [{ formula: equations(find(n, c => is(c, 'math'))) }];
    if (n.tag === 'p' || n.tag === 'figcaption') return [{ text: { words: line(n.children), is_lead: false } }];
    if (n.tag === 'hr') return ['line'];
    if (n.tag === 'ul' || n.tag === 'ol') return [list(n)];
    if (n.tag === 'pre') return [{ program: { name: '', code: line(n.children.map(keep)).map(({ style, ...word }) => word), goes_on: false } }];
    if (n.tag === 'table') return [table(n)];
    if (n.tag === 'figure' && names.includes('code')) return n.children.filter(c => c.tag).flatMap(block);
    if (names.includes('inferences')) return [{ rules: n.children.filter(c => c.tag).map(inference) }];
    if (names.includes('inference') || names.includes('transition')) return [{ rules: [(names.includes('inference') ? inference : transition)(n)] }];
    if (names.includes('judgment')) return [{ judgment: { form: terms(part(n, 'form').children), says: line(n.children.filter(c => is(c, 'figcaption')).flatMap(c => c.children)) } }];
    // What an algorithm takes and gives is a line for each, close together.
    if (n.tag === 'dl' && !names.includes('rules')) return [{ text: { words: join_words(rows(n).flatMap(({ term, about }, i) => [...line(term, { style: 'label' }), { text: '\u2002' }, ...line(about), ...(i < rows(n).length - 1 ? [{ text: '\n' }] : [])])), is_lead: false } }];
    if (n.tag === 'dl') return rows(n).flatMap(({ kind, term, about }) => ({ note: { kind: NOTES.includes(kind) ? kind : 'plain', blocks: [{ text: { words: line(term).map(w => (w.style === 'code' ? { ...w, style: 'title' } : w)), is_lead: false } }, ...inside(about)] } }));
    if (note) return [{ note: { kind: note, blocks: inside(n.children) } }];
    return inside(n.children);
  };
  /** The steps inside a step have letters. */
  let depth = 0;
  const list = n => {
    const all = n.children.filter(c => is(c, 'li'));
    const marks = n.tag === 'ul' ? [] : all.map((_, i) => (depth ? `${String.fromCharCode(97 + i)}.` : `${Number(n.attrs.start ?? 1) + i}.`));
    depth++;
    const items = all.map(c => inside(c.children));
    depth--;
    return { list: { marks, items } };
  };
  const part = (n, name) => find(n, c => is(c, c.tag, name)) ?? { children: [] };
  const named = n => ({ id: n.attrs.id, name: line(n.children.filter(c => is(c, 'figcaption')).flatMap(c => c.children)).map(w => w.text).join('') });
  /** What has to hold stands above the line, and what follows from it below. */
  const inference = n => {
    const fraction = find(n, c => is(c, 'mfrac'));
    if (!fraction) return short({ ...named(n), below: terms(find(n, c => is(c, 'math')).children) });
    const [above, below] = fraction.children;
    const premises = above.children.filter(c => is(c, 'mrow', 'premise'));
    return short({ ...named(n), above: (premises.length ? premises : [above]).map(p => terms(p.children)), below: terms(below.children) });
  };
  const transition = n => short({ ...named(n), below: terms([...part(n, 'before').children, ' ', ...part(n, 'after').children]), says: line(part(n, 'when').children) });
  /** A program keeps its line breaks and spaces. */
  const keep = n => (typeof n === 'string' ? { tag: 'raw', attrs: {}, raw: n } : { ...n, children: n.children.map(keep) });
  const table = n => {
    const all = all_of(n, c => is(c, 'tr'));
    const cells = row => row.children.filter(c => is(c, 'td') || is(c, 'th')).map(c => line(c.children));
    const [head, ...rest] = all;
    const hasHead = is(head?.children.find(c => c.tag), 'th');
    return { table: { head: hasHead ? cells(head) : [], at_end: [], is_long: false, rows: (hasHead ? rest : all).map(cells) } };
  };
  const rows = n => n.children.filter(c => c.tag).flatMap(c => (is(c, 'div') ? [{ kind: c.attrs.class, term: c.children.filter(x => is(x, 'dt')).flatMap(x => x.children), about: c.children.filter(x => is(x, 'dd')).flatMap(x => x.children) }] : []));
  return nodes.filter(n => typeof n !== 'string').flatMap(block);
}

/** All elements in a tree for which this is true. */
function all_of(node, test) {
  const found = [];
  walk([node], n => test(n) && found.push(n));
  return found;
}
const find = (node, test) => all_of(node, test)[0];

// --- Formulas

/** These have space on both sides, unless they stand first. */
const RELATIONS = /^[=⊢⊣⊨⇒⇐⇓⟶⇝↦≤⩽≥<>≠≅≃∼∈:+−·∧∨⊕]$/;
const RAISED = { 0: '⁰', 1: '¹', 2: '²', 3: '³', 4: '⁴', 5: '⁵', 6: '⁶', 7: '⁷', 8: '⁸', 9: '⁹', '−': '⁻', 𝑛: 'ⁿ' };
const LOWERED = { 0: '₀', 1: '₁', 2: '₂', 3: '₃', 4: '₄', 5: '₅', 6: '₆', 7: '₇', 8: '₈', 9: '₉', '.': '.', '−': '₋', 𝑖: 'ᵢ', 𝑗: 'ⱼ', 𝑚: 'ₘ', 𝑛: 'ₙ' };

/** A variable has the slanted letter that Unicode has for mathematics, so it needs no font of its own. */
const slanted = letter =>
  letter === 'h' ? 'ℎ' : letter.replace(/[a-zA-Z]/, c => String.fromCodePoint(c.charCodeAt() + (c < 'a' ? 0x1d434 - 65 : 0x1d44e - 97)));

/** A formula as the terms of `content.mos`. `space` is what is before a term, in parts of the size of its letters. */
function terms(nodes) {
  const out = [];
  let space = 0;
  const add = (first, ...rest) => {
    if (first) out.push(short({ ...first, space: Math.max(space, first.space ?? 0) }), ...rest);
    space = 0;
  };
  const flat = nodes => terms(nodes).map(t => t.text + (t.low ?? '')).join('');
  nodes.forEach((n, i) => {
    if (typeof n === 'string') return n.trim() ? add({ text: n }) : (space = Math.max(space, 0.28));
    const own = plain_text(n);
    const { form, lspace, rspace, mathvariant, width } = n.attrs;
    switch (n.tag) {
      case 'mi': return add({ text: [...own].length === 1 && mathvariant !== 'normal' ? slanted(own) : own });
      case 'mspace': space += parseFloat(width); return;
      case 'mtext': return n.children.forEach(c => add(typeof c === 'string' ? { text: c } : { text: plain_text(c), is_code: true }));
      case 'mfrac': return add({ over: terms([n.children[0]]), under: terms([n.children[1]]) });
      case 'mover': return add({ text: plain_text(n.children[0]), over: terms([n.children[1]]) });
      case 'mo': {
        // A sign before a number, or at the beginning, stands close to what follows.
        const usual = RELATIONS.test(own) && form !== 'prefix' && (i > 0 || !/[+−]/.test(own)) ? 0.28 : 0;
        add({ text: own, space: i > 0 ? parseFloat(lspace ?? usual) : 0 });
        space = parseFloat(rspace ?? (/[,;]/.test(own) ? 0.28 : usual));
        return;
      }
      case 'msub': case 'msup':
        add(...terms([n.children[0]]));
        out.push({ ...out.pop(), [n.tag === 'msub' ? 'low' : 'high']: flat([n.children[1]]) });
        return;
      case 'msqrt': return add({ text: '√(' }, ...terms(n.children), { text: ')' });
      default: return add(...terms(n.children));
    }
  });
  return out;
}

/** A formula inside a sentence is a line of words. What stands lower has the digits of Unicode for it or is only smaller, and a fraction gets a slash. */
function formula(nodes) {
  const words = all => all.flatMap(t => {
    const word = (text, style = 'formula') => ({ text, style });
    const own = t.under ? [word('('), ...words(t.over), word(') / ('), ...words(t.under), word(')')] : [word(t.text, t.is_code ? 'code' : 'formula')];
    const small = (text = '', signs, other) => (text && [...text].every(c => signs[c]) ? [word([...text].map(c => signs[c]).join(''))] : text ? other : []);
    return [
      ...(t.space ? [word(t.space >= 1 ? '\u2003' : ' ')] : []), ...own,
      ...small(t.low, LOWERED, [word(t.low, 'index')]), ...small(t.high, RAISED, [word(`^(${t.high})`)]),
    ];
  });
  // No line ends inside of it, also not after a minus. Where a long one may be divided, `spec.mjs` has done it.
  return join_words(words(terms(nodes))).map(w => ({ ...w, text: w.text.replaceAll(' ', '\u00a0').replace(/^-$/, '-\u2060') }));
}

/** A formula with a tile of its own: a line, or several with their equals signs below each other. The brace of a choice becomes lines as well. */
function equations(math) {
  const table = find(math, n => is(n, 'mtable'));
  if (!table) return [{ right: terms(math.children) }];
  const cells = table.children.map(row => row.children.filter(c => is(c, 'mtd')));
  if (table.attrs.class.includes('aligned')) return cells.map(([left, right]) => ({ left: terms(left.children), right: terms(right.children) }));
  // Before the brace stands what it is a choice for, and before that and a wide space can be another formula.
  const before = math.children.slice(0, math.children.findIndex(c => find(c, n => n === table)));
  const space = before.findLastIndex(c => parseFloat(c.attrs.width) >= 1);
  return [
    ...(space > 0 ? [{ left: terms(before.slice(0, 1)), right: terms(before.slice(1, space)) }] : []),
    ...cells.map(([value, when], i) => ({ left: i ? [] : terms(before.slice(space + 1, -1)), right: terms([before.at(-1), ...value.children, before[space], ...when.children]) })),
  ];
}

const plain_text = n => (typeof n === 'string' ? n : n.children.map(plain_text).join(''));

// --- The first page

/** Its programs and what the command says about one of them, as `landing.mjs` shows them. */
function first({ root, command, highlight }) {
  const folder = join(root, 'site/programs');
  const invite = readFileSync(join(folder, 'invite.mos'), 'utf8').trimEnd().split('\n');
  const promised = invite.findIndex(line => line.trim() === 'spec {');
  /** Each line alone, because it goes on under its own beginning where the window is too narrow. */
  const color = lines => lines.map(line => short({ indent: /^ */.exec(line)[0], words: colored(highlight(line.trimStart(), 'mosaic')) }));
  const answer = spawnSync(command, ['check', 'save.mos'], { cwd: folder, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } }).stdout.trimEnd();
  const message = line => {
    const wrong = /^((?:error|warning)\[[\w.]+\])(.*)$/.exec(line);
    const marks = /^(\s*\|\s*)(\^+)(.*)$/.exec(line);
    if (/^(maybe|fix):|^\d+ [+]/.test(line)) return [{ text: line, kind: 'right' }];
    const parts = wrong ? ['', wrong[1], wrong[2]] : marks ? marks.slice(1) : [line, '', ''];
    return parts.map((text, i) => short({ text, kind: i === 1 ? 'wrong' : undefined })).filter(w => w.text);
  };
  const themed = readFileSync(join(root, 'site/previews/src/base.mos'), 'utf8');
  return {
    program: color([...invite.slice(0, promised - 1), invite.at(-1)]),
    promise: color(invite.slice(promised, -1).map(line => line.replace(/^ {2}/, ''))),
    answer: answer.split('\n\n')[0].split('\n').flatMap(line => [...message(line), { text: '\n' }]).slice(0, -1),
    dashboard: readFileSync(join(root, 'examples/dashboard.mos'), 'utf8').trimEnd().split('\n').length,
    orchard: color(/^(?:export )?theme Orchard: Base \{\n[^]*?^\}$/m.exec(themed)[0].replace('export ', '').split('\n')),
    looks: looks(join(root, 'site/files'), { name: 'base', looks: /^\/\/! themes (.*)$/m.exec(themed)[1].split(' ') }),
  };
}
