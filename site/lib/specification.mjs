// Puts the chapters of the specification among the pages. `spec.mjs` makes their HTML.

import { globSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { describe } from './content.mjs';
import { parse, plain } from './markdown.mjs';
import { tiles } from './render.mjs';
import { spec } from './spec.mjs';

export async function addSpecification(site, { root, typst, highlight }) {
  const messages = code => (site.pages.has(`reference/messages/${code}`) ? `../reference/messages/${code}` : undefined);
  const { chapters, warnings } = await spec({ root, typst, base: '', codeLink: messages });
  if (warnings.length) throw new Error(`The specification has problems:\n${warnings.join('\n')}`);
  const sources = new Map(globSync('spec/src/chapters/*.typ', { cwd: root }).map(f => [basename(f, '.typ').replace(/^\w+-/, ''), f]));

  const source = 'site/pages/specification.md';
  const parsed = parse(readFileSync(join(root, source), 'utf8'));
  const intro = { path: 'spec/', source, title: plain(parsed.title), blocks: parsed.blocks, description: describe(parsed.blocks) };
  const pages = chapters.map(chapter => {
    const [first = '', anchor] = /<h1\b[^>]*?(?:id="?([^">\s]+)"?)?[^>]*>[^]*?<\/h1>/.exec(chapter.html) ?? [];
    chapter.html = chapter.html.replace(first, '');
    const from = sources.get(chapter.slug.replace(/^appendix-/, ''));
    const words = chapter.html.replace(/<h\d[^]*?<\/h\d>|<math[^]*?<\/math>|<pre[^]*?<\/pre>/g, ' ').replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
    return {
      path: `spec/${chapter.slug}`,
      source: from ?? 'spec/src/index.typ',
      title: chapter.title,
      anchor,
      number: chapter.number,
      kindName: chapter.kind === 'index' ? 'Specification' : `${chapter.kind === 'appendix' ? 'Appendix' : 'Chapter'} ${chapter.number}`,
      description: chapter.kind === 'index' ? 'Where each term of the specification is defined.' : `${chapter.title}, as the specification of Mosaic defines it: ${chapter.headings.filter(h => h.level === 2).slice(0, 5).map(h => h.text).join(', ')}.`,
      summary: chapter.headings.filter(h => h.level === 2).map(h => h.text).join(', '),
      blocks: [{ type: 'html', html: laid(colored(chapter.html, highlight)), text: words, markdown: from ? `The text is written in Typst:\n\n\`\`\`\`typ\n${readFileSync(join(root, from), 'utf8').trimEnd()}\n\`\`\`\`` : 'The index is only on the page for people.' }],
      headings: chapter.headings,
      search: [{ id: '', title: '', text: '' }, ...chapter.headings.filter(h => h.level > 1).map(h => ({ id: h.id, title: h.text, text: '' }))],
      kind: chapter.kind,
    };
  });
  for (const page of [intro, ...pages]) site.pages.set(page.path, page);
  const groups = [
    { title: '', pages: [intro] },
    { title: 'Chapters', pages: pages.filter(p => p.kind === 'chapter') },
    { title: 'Appendices', pages: pages.filter(p => p.kind !== 'chapter') },
  ];
  const section = { id: 'spec', title: 'Specification', groups };
  const all = groups.flatMap(g => g.pages);
  all.forEach((page, i) => Object.assign(page, { section, before: all[i - 1], after: all[i + 1] }));
  site.sections.splice(2, 0, section);
}

/** Gives programs, tables, rules, algorithms and notes tiles of their own. */
function laid(html) {
  const pieces = [];
  let depth = 0;
  let from = 0;
  for (const { 0: tag, 1: close, 2: name, index } of html.matchAll(/<(\/?)([a-z][\w-]*)(?:"[^"]*"|[^">])*>/g)) {
    if (/^(br|hr|img|wbr|col|input)$/.test(name) || tag.endsWith('/>')) continue;
    if (!close) {
      if (depth++ === 0) from = index;
    } else if (--depth === 0) {
      const piece = html.slice(from, index + tag.length);
      pieces.push({ html: piece, alone: /^<(pre|aside|dl)\b|^<\w+ class="?(scroll|algorithm|choice|code)\b/.test(piece), first: /^<h2\b/.test(piece) });
    }
  }
  return tiles(pieces);
}

/** Gives programs their colors, and a figure like those of all other pages. */
function colored(html, highlight) {
  return html.replace(/<pre\b[^>]*><code class="language-(\w+)">([^<]*)<\/code><\/pre>/g, (_, language, text) => {
    const source = text.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(n)).replace(/&amp;/g, '&');
    return `<figure class=code><pre><code>${highlight(source, language)}</code></pre></figure>`;
  });
}
