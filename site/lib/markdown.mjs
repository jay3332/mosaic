// Reads the part of Markdown that the documents of this repository use, into a tree. `html.mjs` writes it out, and so can
// whatever comes later: the pages in Mosaic are made of the same tree.
//
// Blocks:  heading, paragraph, code, list, table, quote, image, rule
// Inlines: text, code, strong, em, link, image, break

const PUNCTUATION = /[!-/:-@[-`{-~]/;

/** The words of a heading as an address: `If you know *React*` is `if-you-know-react`, as on GitHub. */
export function slug(text) {
  return text.toLowerCase().trim().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-');
}

/** Only the words. */
export function plain(inlines) {
  return inlines.map(i => (i.type === 'break' ? ' ' : i.children ? plain(i.children) : (i.text ?? i.alt ?? ''))).join('');
}

/** A document: `{ title, blocks }`. Its first heading is the title and isn't among the blocks. */
export function parse(source) {
  const lines = source.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/<!--[^]*?-->/g, '').split('\n');
  const blocks = readBlocks(lines);
  const seen = new Map();
  walk(blocks, block => {
    if (block.type !== 'heading') return;
    const id = slug(plain(block.inline)) || 'part';
    const count = seen.get(id) ?? 0;
    seen.set(id, count + 1);
    block.id = count ? `${id}-${count}` : id;
  });
  const first = blocks[0]?.type === 'heading' && blocks[0].level === 1 ? blocks.shift() : undefined;
  return { title: first?.inline, id: first?.id, blocks };
}

/** Goes through all blocks, also those inside of others. */
export function walk(blocks, visit) {
  for (const block of blocks) {
    visit(block);
    if (block.type === 'list') for (const item of block.items) walk(item, visit);
    if (block.type === 'quote') walk(block.blocks, visit);
  }
}

/** Goes through all inlines of some blocks. */
export function walkInlines(blocks, visit) {
  const go = inlines => inlines.forEach(i => (visit(i), i.children && go(i.children)));
  walk(blocks, block => {
    if (block.inline) go(block.inline);
    if (block.type === 'table') [block.head, ...block.rows].forEach(row => row.forEach(go));
    if (block.type === 'image') visit(block);
  });
}

const FENCE = /^( {0,3})(`{3,}|~{3,})\s*(.*)$/;
const HEADING = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
const ITEM = /^(\s*)([-*+]|(\d{1,9})[.)])(\s+)(.*)$/;
const DELIMITERS = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
const IMAGE = /^!\[((?:\\.|[^\]\\])*)\]\(([^)\s]+)\)\s*$/;

const indent = line => line.length - line.trimStart().length;
const starts = line => FENCE.test(line) || HEADING.test(line) || RULE.test(line) || ITEM.test(line) || /^ {0,3}>/.test(line);

function readBlocks(lines) {
  const out = [];
  for (let i = 0; i < lines.length; ) {
    const line = lines[i];
    let match;
    if (!line.trim()) {
      i++;
    } else if ((match = FENCE.exec(line))) {
      const [, space, fence, info] = match;
      const body = [];
      const ends = new RegExp(`^ {0,3}${fence[0]}{${fence.length},}\\s*$`);
      for (i++; i < lines.length && !ends.test(lines[i]); i++) body.push(lines[i].slice(Math.min(space.length, indent(lines[i]))));
      i++;
      const [language = '', ...rest] = info.trim().split(/\s+/);
      out.push({ type: 'code', language, info: rest.join(' '), text: body.join('\n') });
    } else if ((match = HEADING.exec(line))) {
      out.push({ type: 'heading', level: match[1].length, inline: inlines(match[2]) });
      i++;
    } else if (RULE.test(line)) {
      out.push({ type: 'rule' });
      i++;
    } else if (/^ {0,3}>/.test(line)) {
      const body = [];
      for (; i < lines.length && (/^ {0,3}>/.test(lines[i]) || (lines[i].trim() && body.at(-1)?.trim() && !starts(lines[i]))); i++) {
        body.push(lines[i].replace(/^ {0,3}> ?/, ''));
      }
      out.push({ type: 'quote', blocks: readBlocks(body) });
    } else if ((match = ITEM.exec(line)) && match[1].length < 4) {
      i = readList(lines, i, out);
    } else if (line.includes('|') && DELIMITERS.test(lines[i + 1] ?? '') && lines[i + 1].includes('-')) {
      const align = cells(lines[i + 1]).map(c => (/^:.*:$/.test(c) ? 'center' : c.endsWith(':') ? 'end' : ''));
      const table = { type: 'table', align, head: cells(line).map(inlines), rows: [] };
      for (i += 2; i < lines.length && lines[i].trim() && lines[i].includes('|'); i++) {
        const row = cells(lines[i]).map(inlines);
        table.rows.push(align.map((_, n) => row[n] ?? []));
      }
      out.push(table);
    } else if ((match = IMAGE.exec(line.trim()))) {
      out.push({ type: 'image', alt: unescape(match[1]), src: match[2] });
      i++;
    } else {
      const body = [line.trim()];
      for (i++; i < lines.length && lines[i].trim() && !starts(lines[i]); i++) body.push(lines[i].trimStart());
      out.push({ type: 'paragraph', inline: inlines(body.join('\n').trimEnd()) });
    }
  }
  return out;
}

function readList(lines, from, out) {
  const [, , marker, number] = ITEM.exec(lines[from]);
  const list = { type: 'list', ordered: number !== undefined, start: Number(number ?? 1), tight: true, items: [] };
  const same = m => m && (m[3] !== undefined) === list.ordered && m[2].at(-1) === marker.at(-1);
  let i = from;
  while (i < lines.length) {
    const match = ITEM.exec(lines[i]);
    if (!same(match) || RULE.test(lines[i])) break;
    const inside = match[1].length + match[2].length + Math.min(match[4].length, 4);
    const body = [match[5]];
    let blank = false;
    for (i++; i < lines.length; i++) {
      const line = lines[i];
      if (!line.trim()) {
        blank = true;
        body.push('');
      } else if (indent(line) >= inside) {
        if (blank) list.tight = false;
        blank = false;
        body.push(line.slice(inside));
      } else if (blank || starts(line)) {
        break;
      } else {
        body.push(line.trimStart());
      }
    }
    if (blank && same(ITEM.exec(lines[i] ?? ''))) list.tight = false;
    while (body.length && !body.at(-1)) body.pop();
    list.items.push(readBlocks(body));
  }
  out.push(list);
  return i;
}

/** The cells of a row. A `|` in code or after a backslash belongs to its cell. */
function cells(line) {
  const out = [''];
  const text = line.trim().replace(/^\|/, '').replace(/(^|[^\\])\|$/, '$1');
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\' && text[i + 1] === '|') out[out.length - 1] += text[++i];
    else if (text[i] === '|') out.push('');
    else out[out.length - 1] += text[i];
  }
  return out.map(cell => cell.trim());
}

const unescape = text => text.replace(/\\([!-/:-@[-`{-~])/g, '$1');

/** Text with its emphasis, code and links. */
export function inlines(source) {
  const out = [];
  let text = '';
  const push = item => {
    if (text) out.push({ type: 'text', text });
    text = '';
    if (item) out.push(item);
  };
  for (let i = 0; i < source.length; ) {
    const rest = source.slice(i);
    const c = source[i];
    let match;
    if (c === '\\' && PUNCTUATION.test(source[i + 1] ?? '')) {
      text += source[i + 1];
      i += 2;
    } else if (c === '`' && (match = /^(`+)([^]*?[^`])\1(?!`)/.exec(rest))) {
      const code = match[2].replace(/\n/g, ' ');
      push({ type: 'code', text: /^ .*[^ ].* $/.test(code) ? code.slice(1, -1) : code });
      i += match[0].length;
    } else if (c === '!' && (match = /^!\[((?:\\.|[^\]\\])*)\]\(([^)\s]+)\)/.exec(rest))) {
      push({ type: 'image', alt: unescape(match[1]), src: match[2] });
      i += match[0].length;
    } else if (c === '[' && (match = link(rest))) {
      push({ type: 'link', href: match.href, children: inlines(match.label) });
      i += match.length;
    } else if (c === '<' && (match = /^<(https?:\/\/[^>\s]+)>/.exec(rest))) {
      push({ type: 'link', href: match[1], children: [{ type: 'text', text: match[1] }] });
      i += match[0].length;
    } else if ((match = /^(\*\*|__)(?=\S)([^]*?\S)\1/.exec(rest)) && (c === '*' || !/\w/.test(source[i - 1] ?? ''))) {
      push({ type: 'strong', children: inlines(match[2]) });
      i += match[0].length;
    } else if (
      (match = /^\*(?=[^\s*])((?:`[^`]*`|\*\*[^]*?\*\*|[^*])*?[^\s])\*(?!\*)/.exec(rest) ?? /^_(?=[^\s_])((?:`[^`]*`|[^_`])*?[^\s])_(?!\w)/.exec(rest)) &&
      (c === '*' || !/\w/.test(source[i - 1] ?? ''))
    ) {
      push({ type: 'em', children: inlines(match[1]) });
      i += match[0].length;
    } else if (c === '\n') {
      if (/ {2}$/.test(text)) {
        text = text.trimEnd();
        push({ type: 'break' });
      } else {
        text = text.trimEnd() + ' ';
      }
      i++;
    } else {
      text += c;
      i++;
    }
  }
  push();
  return out;
}

/** A link at the start of a text. Its label can hold brackets, also in code. */
function link(text) {
  let depth = 0;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '`') {
      const end = text.indexOf('`', i + 1);
      if (end > 0) i = end;
    } else if (text[i] === '[') depth++;
    else if (text[i] === ']' && --depth === 0) {
      const target = /^\(\s*(<[^>]*>|[^\s()]*(?:\([^\s()]*\)[^\s()]*)*)(?:\s+"[^"]*")?\s*\)/.exec(text.slice(i + 1));
      return target && { label: text.slice(1, i), href: target[1].replace(/^<|>$/g, ''), length: i + 1 + target[0].length };
    }
  }
  return undefined;
}
