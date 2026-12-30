// Makes pages of the language specification in `spec/`, which is written in Typst for paper.
//
// Typst can write HTML, but only of what has a meaning there. So a copy of the chapters is compiled with another notation, the one in
// `site/spec`, which writes elements in place of boxes and lines. All chapters are compiled at once, because they refer to each other,
// and the result is divided here. The rest of this file is what Typst can't know: which page something is on, and the ids.

import { execFile } from 'node:child_process';
import { cpSync, globSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { tidyFormulas } from '../spec/formulas.mjs';
import { element, is, parse, text, walk, write } from '../spec/tree.mjs';

const run = promisify(execFile);
const NOTATION = join(dirname(fileURLToPath(import.meta.url)), '../spec');
const NEEDED = [0, 15];

// Tables whose rows get an id from the code in their first cell, by the section they are in: the class of the table, and what stands before
// the code in the id.
const TABLES = {
  'appendix-properties-views': ['properties', 'property-'],
  'appendix-properties-events': ['events', 'event-'],
  'appendix-properties-types': ['types', 'type-'],
  'appendix-diagnostics-rules': ['codes', ''],
  'appendix-diagnostics-others': ['codes', ''],
  'appendix-stops': ['codes', ''],
};

// The index would have the address of a folder with the name `index`.
const SLUGS = { index: 'term-index' };

/**
 * The chapters, the appendices, the open points if there are any, and the index, in this order.
 *
 * @param {object} options
 * @param {string} options.root The folder of the repository.
 * @param {string} options.typst The program `typst`, 0.15 or later.
 * @param {string} [options.base] What stands before the slug in a link to another chapter. A link to a section of the same one is only `#id`.
 * @param {(code: string) => string | undefined} [options.codeLink] The address for the code of a diagnostic or a stop. Without it, or if it
 *   gives nothing, that is the row of the code in the appendices.
 * @returns {Promise<{ chapters: { slug: string, number: string, title: string, html: string, kind: 'chapter' | 'appendix' | 'index',
 *   headings: { level: number, id: string, number: string, text: string }[] }[], warnings: string[] }>}
 */
export async function spec({ root, typst = 'typst', base = '../', codeLink }) {
  await checkVersion(typst);
  const { html, warnings } = await compile(root, typst);
  const nodes = parse(html).find(n => is(n, 'html')).children.find(n => is(n, 'body')).children;

  walk(nodes, node => {
    if (node.attrs.style !== undefined) removeStyle(node, warnings);
  });
  tidyBlocks(nodes);
  tidyFormulas(nodes);

  const chapters = divide(nodes);
  for (const chapter of chapters) nameRows(chapter, warnings);
  const places = findIds(chapters, warnings);
  linkTypes(chapters, places);
  stackTables(chapters);
  const link = linker({ base, codeLink, places, warnings });
  for (const chapter of chapters) {
    walk(chapter.nodes, node => {
      if (is(node, 'a')) node.attrs.href = link(node.attrs.href, chapter);
      if (is(node, 'span', 'missing')) warnings.push(`A reference in ${chapter.slug} leads nowhere: ${text(node)}`);
    });
  }
  return { chapters: chapters.map(finish), warnings };
}

// ---- Typst

async function checkVersion(typst) {
  const help = 'The specification needs Typst 0.15 or later (https://typst.app)';
  const { stdout } = await run(typst, ['--version']).catch(error => {
    throw new Error(`${help}: ${error.code === 'ENOENT' ? `there is no program ${typst}` : error.message}`);
  });
  const [, major, minor] = /(\d+)\.(\d+)/.exec(stdout) ?? [];
  if (!(major > NEEDED[0] || (major == NEEDED[0] && minor >= NEEDED[1]))) throw new Error(`${help}, but ${typst} is ${stdout.trim()}`);
}

async function compile(root, typst) {
  const folder = mkdtempSync(join(tmpdir(), 'spec-'));
  try {
    cpSync(join(root, 'spec/src'), join(folder, 'src'), { recursive: true });
    // Nothing of the old folder stays, so a file that has no counterpart here can't be used by accident.
    rmSync(join(folder, 'src/lib'), { recursive: true });
    for (const file of globSync(join(NOTATION, '*.typ'))) cpSync(file, join(folder, 'src/lib', basename(file)));
    const args = ['compile', '--features', 'html', '--format', 'html', '--root', '.', '--ignore-system-fonts', '--diagnostic-format', 'short', 'src/index.typ', 'out.html'];
    const { stderr } = await run(typst, args, { cwd: folder }).catch(error => {
      throw new Error(explain(error.stderr || error.message));
    });
    const warnings = messages(stderr).filter(line => !line.includes('html export is under active development'));
    return { html: readFileSync(join(folder, 'out.html'), 'utf8'), warnings };
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

/** What Typst reports, one message in a line, with the files where they really are. */
const messages = output =>
  output
    .split('\n')
    .filter(Boolean)
    .map(line => line.replaceAll('\\', '/').replace(/^src\/lib\//, 'site/spec/').replace(/^src\//, 'spec/src/'));

function explain(output) {
  const lines = messages(output).filter(line => !line.includes('warning: '));
  const helper = lines.join('\n').match(/unknown variable: ([\w-]+)|unexpected argument/);
  const hint = helper
    ? `\nThe chapters use the notation of spec/src/lib, and the site has its own version of it in site/spec. ${helper[1] ? `\`${helper[1]}\` seems to be new and missing there.` : 'The arguments of a helper seem to be different there.'}`
    : '';
  return `The specification can't be made into pages:\n${lines.map(line => `  ${line}`).join('\n')}${hint}`;
}

// ---- Blocks

const BLOCKS = new Set(['aside', 'div', 'dl', 'figure', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'ol', 'p', 'pre', 'table', 'ul']);
const isBlock = node => BLOCKS.has(node.tag);

/** Typst marks space that would be lost with a style. The style sheet keeps all space in code, and nowhere else is any. */
function removeStyle(node, warnings) {
  if (node.attrs.style !== 'white-space: pre-wrap') warnings.push(`Typst has written a style: ${node.attrs.style}`);
  delete node.attrs.style;
}

/** Makes paragraphs, lists and tables the way a person would write them. */
function tidyBlocks(nodes) {
  joinRules(nodes);
  walk(nodes, node => {
    // A span without attributes is left where a style was.
    node.children = node.children.flatMap(child => (is(child, 'span') && Object.keys(child.attrs).length === 0 ? child.children : [child]));
    joinRules(node.children);
    if (is(node, 'aside') || is(node, 'div', 'choice') || is(node, 'div', 'open')) node.children = paragraphs(node.children);
    if (is(node, 'li') || is(node, 'dd') || is(node, 'td')) {
      // Typst makes a paragraph of the text of an item if a list follows. Only an item with more than one needs them.
      const several = node.children.filter(child => is(child, 'p')).length > 1;
      if (several) node.children = paragraphs(node.children);
      else node.children = node.children.flatMap(child => (is(child, 'p') && !child.attrs.class ? child.children : [child]));
    }
    // An empty cell isn't the header of anything. The others in its row then have to say what they are the headers of.
    if (is(node, 'tr') && node.children.some(cell => is(cell, 'th') && cell.children.length === 0)) {
      for (const cell of node.children) {
        if (cell.children.length === 0) cell.tag = 'td';
        else cell.attrs.scope = 'col';
      }
    }
  });
}

/** Joins the lists with one entry each that stand next to each other. */
function joinRules(nodes) {
  for (let i = nodes.length - 1; i > 0; i--) {
    if (is(nodes[i], 'dl', 'rules') && is(nodes[i - 1], 'dl', 'rules')) nodes[i - 1].children.push(...nodes.splice(i, 1)[0].children);
  }
}

/** Puts text that stands next to blocks into paragraphs. */
function paragraphs(nodes) {
  const out = [];
  for (const node of nodes) {
    if (isBlock(node)) out.push(node);
    else if (out.length && !isBlock(out.at(-1))) out.push(node);
    else if (typeof node !== 'string' || node.trim()) out.push(node);
  }
  const grouped = [];
  for (const node of out) {
    if (isBlock(node)) grouped.push(node);
    else if (grouped.at(-1)?.open) grouped.at(-1).children.push(node);
    else grouped.push({ ...element('p', {}, node), open: true });
  }
  return grouped;
}

// ---- Chapters

const cleanId = id =>
  id
    .normalize('NFC')
    .replace(/[^\p{L}\p{N}._-]+/gu, '-')
    .replace(/^-+|-+$/g, '');

/** Divides the document at its titles. */
function divide(nodes) {
  const chapters = [];
  for (const node of nodes) {
    if (is(node, 'h1')) {
      const number = text(node.children.filter(child => is(child, 'span', 'number')));
      const slug = SLUGS[node.attrs.id] ?? cleanId(node.attrs.id);
      const kind = slug === SLUGS.index ? 'index' : number.startsWith('Chapter') ? 'chapter' : 'appendix';
      node.attrs.id = slug;
      chapters.push({ slug, kind, nodes: [] });
    }
    if (chapters.length) chapters.at(-1).nodes.push(node);
    else if (typeof node !== 'string' || node.trim()) throw new Error(`The specification has something before its first chapter: ${text(node).slice(0, 60)}`);
  }
  return chapters;
}

/** Gives some tables a class, and their rows an id. */
function nameRows(chapter, warnings) {
  let table;
  for (const node of chapter.nodes) {
    if (/^h[1-6]$/.test(node.tag)) table = TABLES[node.attrs.id];
    if (!table) continue;
    const [name, prefix] = table;
    walk([node], row => {
      if (is(row, 'table')) row.attrs.class = name;
      const [cell] = row.children;
      if (!is(row, 'tr') || !is(cell, 'td')) return;
      const code = cell.children.find(child => is(child, 'code'));
      if (code) row.attrs = { id: prefix + text(code), ...row.attrs };
      else warnings.push(`A row without a code in ${chapter.slug}: ${text(row).slice(0, 60)}`);
    });
  }
}

/**
 * Whether a row can have the same name as one before it. A property can stand in the table twice, with one default for a few views and another one for the others,
 * and an event too, with another value for each view. A code can be both an error and a stop. Links lead to the first one.
 */
function mayRepeat(id, node, first, chapter) {
  if (/^(property|event)-/.test(id)) return true;
  return is(node, 'tr') && first.slug === 'appendix-diagnostics' && chapter.slug === 'appendix-stops';
}

/** Makes good ids of what Typst wrote, such as `term:tree order`. Gives the chapter for each of them. */
function findIds(chapters, warnings) {
  const places = new Map();
  for (const chapter of chapters) {
    walk(chapter.nodes, node => {
      if (node.attrs.id === undefined) return;
      const id = cleanId(node.attrs.id);
      let free = id;
      for (let n = 2; places.has(free); n++) free = `${id}-${n}`;
      if (free !== id && !mayRepeat(id, node, places.get(id), chapter)) warnings.push(`Two things have the id ${id}: one in ${places.get(id).slug}, one in ${chapter.slug}`);
      node.attrs.id = free;
      places.set(free, chapter);
    });
  }
  return places;
}

/** In the tables of properties and events, the name of a type leads to its row in the table of types. */
function linkTypes(chapters, places) {
  const tables = chapters.flatMap(c => c.nodes).filter(node => is(node, 'div', 'scroll'));
  walk(tables, row => {
    if (!is(row, 'tr') || !/^(property|event)-/.test(row.attrs.id)) return;
    const code = row.children[1].children.find(child => is(child, 'code'));
    if (!code) return;
    code.children = text(code)
      .split(/(\b[A-Z]\w*)/)
      .filter(Boolean)
      .map(word => (places.has(`type-${word}`) ? element('a', { href: `#type-${word}` }, word) : word));
  });
}

/** Tables with much text in three or four columns stand below each other on phones, as those of the guide do. They say what they are, because not all browsers take something for a table that isn't laid out as one. */
function stackTables(chapters) {
  const role = { table: 'table', thead: 'rowgroup', tbody: 'rowgroup', tr: 'row', th: 'columnheader', td: 'cell' };
  walk(chapters.flatMap(c => c.nodes), node => {
    if (!is(node, 'div', 'scroll')) return;
    const cells = [];
    walk([node], child => is(child, 'tr') && cells.push(child.children.filter(c => is(c, 'td'))));
    if (!cells.some(row => row.length > 2 && row.length < 5 && row.some(cell => text(cell).length > 60))) return;
    node.attrs.class += ' long';
    walk([node], child => { if (role[child.tag]) child.attrs.role = role[child.tag]; });
  });
}

/** The address for a link that Typst wrote: `#term:cell`, or `#code:type.mismatch` for what the code means. */
function linker({ base, codeLink, places, warnings }) {
  return (href, from) => {
    if (!href.startsWith('#')) return href;
    let id = href.slice(1);
    if (id.startsWith('code:')) {
      id = id.slice('code:'.length);
      const other = codeLink?.(id);
      if (other) return other;
    }
    id = cleanId(id);
    const chapter = places.get(id);
    if (!chapter) warnings.push(`A link in ${from.slug} leads nowhere: ${href}`);
    if (!chapter || chapter === from) return `#${id}`;
    return base + chapter.slug + (id === chapter.slug ? '' : `#${id}`);
  };
}

function finish({ slug, kind, nodes }) {
  const headings = [];
  walk(nodes, node => {
    if (!/^h[1-6]$/.test(node.tag)) return;
    const number = text(node.children.filter(child => is(child, 'span', 'number')));
    const words = text(node).slice(number.length).trim();
    headings.push({ level: Number(node.tag[1]), id: node.attrs.id, number: number.replace(/^\w+ /, ''), text: words });
  });
  const [{ number, text: title }] = headings;
  return { slug, number, title, html: nodes.map(write).join('\n'), headings, kind };
}
