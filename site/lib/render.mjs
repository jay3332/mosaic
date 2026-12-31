// Writes the tree of `markdown.mjs` as HTML, as Markdown, and as plain text for the search.
//
// Besides the blocks of Markdown, pages of the reference have `members`: `{ type: 'members', title?, items: [{ id?, code, docs, colors? }] }`.

import { attribute, escape, lines } from './highlight.mjs';
import { plain } from './markdown.mjs';
import { shelf, table } from './packages.mjs';

/**
 * Each topic becomes one part, with its text, programs and tables, and there are joints only between topics.
 *
 * @param {object} context `link(href)` gives the address of a link, `code(text, language)` the HTML of a program, `inlineCode(text)` that of
 *   code in a line, `image(block)` the HTML of a picture or nothing, and `shots(name)` that of the pictures of a program.
 */
export function html(blocks, context) {
  const line = inlines => inlines.map(item).join('');
  const item = i => {
    switch (i.type) {
      case 'text': return escape(i.text);
      // A browser breaks a line after the hyphens of an option, which then looks like two words.
      case 'code': return `<code>${(context.inlineCode?.(i.text) ?? escape(i.text)).replace(/--[a-z][a-z-]*/g, '<span class=whole>$&</span>')}</code>`;
      case 'strong': return `<strong>${line(i.children)}</strong>`;
      case 'em': return `<em>${line(i.children)}</em>`;
      case 'break': return '<br>';
      case 'image': return context.image?.(i) ?? '';
      case 'link': return `<a href="${attribute(context.link(i.href))}">${line(i.children)}</a>`;
    }
    throw new Error(`no HTML for ${i.type}`);
  };
  const cell = (tag, align) => (content, n) => `<${tag}${align[n] ? ` class=${align[n]}` : ''}>${line(content)}</${tag}>`;
  const block = b => {
    switch (b.type) {
      case 'heading': return `<h${b.level} id="${attribute(b.id)}">${line(b.inline)} <a class=anchor href="#${attribute(b.id)}" aria-label="${attribute(`Link to “${plain(b.inline)}”`)}">#</a></h${b.level}>`;
      case 'paragraph': return `<p${b.lead ? ' class=lead' : ''}>${line(b.inline)}</p>`;
      case 'code': return code(b);
      case 'rule': return '<hr>';
      case 'image': return context.image?.(b) ?? '';
      case 'quote': return `<div class=note role=note>${b.blocks.map(block).join('\n')}</div>`;
      case 'list': {
        const tag = b.ordered ? 'ol' : 'ul';
        const inside = blocks => (b.tight ? blocks.map(x => (x.type === 'paragraph' ? line(x.inline) : block(x))).join('\n') : blocks.map(block).join('\n'));
        return `<${tag}${b.ordered && b.start !== 1 ? ` start=${b.start}` : ''}>\n${b.items.map(i => `<li>${inside(i)}</li>`).join('\n')}\n</${tag}>`;
      }
      case 'table': {
        const head = b.head.some(c => c.length) ? `<thead><tr>${b.head.map((c, i) => cell(c.length ? 'th' : 'td', b.align)(c, i)).join('')}</tr></thead>\n` : '';
        // Tables with much text have a class, and stand below each other on phones. They say what they are, because not all browsers
        // take something for a table that isn't laid out as one.
        const long = b.head.length > 2 && b.rows.some(r => r.some(c => plain(c).length > 100));
        const table = `<table>\n${head}<tbody>\n${b.rows.map(r => `<tr>${r.map(cell('td', b.align)).join('')}</tr>`).join('\n')}\n</tbody></table>`;
        const role = { table: 'table', thead: 'rowgroup', tbody: 'rowgroup', tr: 'row', th: 'columnheader', td: 'cell' };
        return long ? `<div class="table long">${table.replace(/<(table|thead|tbody|tr|th|td)(?=[ >])/g, (tag, name) => `${tag} role=${role[name]}`)}</div>` : `<div class=table>${table}</div>`;
      }
      case 'members':
        return `<dl class=members>\n${b.items.map(m => `<div${m.id ? ` id="${attribute(m.id)}"` : ''}><dt><code>${context.code(m.code, 'mosaic')}</code>${m.colors ? swatches(m.colors) : ''}</dt>${m.docs?.length ? `<dd>${line(m.docs)}</dd>` : ''}</div>`).join('\n')}\n</dl>`;
      case 'shots': return context.shots(b.name);
      case 'preview':
        if (b.looks) return `<div class=looks>${context.looks(b.name, b.looks, b.alt)}</div>`;
        return `<div class="preview${b.window ? ' window' : ''}">${context.preview(b.name, b.alt)}</div>`;
      case 'icons': return context.icons(b.list);
      case 'packages': return shelf(b.list);
      case 'files': return `<nav class="files${b.files.some(f => f.name.length > 14) ? ' long' : ''}" aria-label=Files><ul>${b.files.map(f => `<li><a href="${f.path ? attribute(context.link(`/${f.path}`)) : `#${f.id}`}"${f.path && f.path === b.at ? ' aria-current=page' : ''}><code>${escape(f.name)}</code></a> ${f.lines}</li>`).join('')}</ul></nav>`;
      case 'html': return b.html;
    }
    throw new Error(`no HTML for ${b.type}`);
  };
  const code = b => {
    const name = b.info ? `<figcaption>${escape(b.info)}</figcaption>` : '';
    const text = context.code(b.text, b.language);
    const is_on = goes_on(b);
    return `<figure class=code>${name}<pre${is_on ? ' class=on' : ''}><code>${is_on ? lines(text) : text}</code></pre></figure>`;
  };
  return tiles(blocks.map(b => ({ html: block(b), whole: ['html', 'shots', 'icons', 'packages'].includes(b.type), alone: OWN_TILE.has(b.type), first: b.type === 'heading' && b.level === 2 })));
}

/** Whether lines without enough room go on in the next one. What a terminal shows has columns, and the lines of a long listing are looked at
    one below the other. */
export const goes_on = b => !b.numbered && !!b.language && !['text', 'console'].includes(b.language);

/** What a color of the theme is, light and dark, as the engine paints it. */
const swatches = ([light, dark]) =>
  `<svg class=swatches width=66 height=22 role=img aria-label="${light} in light, ${dark} in dark"><path d="M1 1h32v20H1z" fill="${light}"/><path d="M33 1h32v20H33z" fill="${dark}"/></svg>`;

/**
 * Makes one part of the floor for each topic: a heading of the second level begins one, and everything up to the next one lies in it,
 * without a joint. Inside of it stand texts (`c`) and what is `alone`, such as a program. What is `whole` brings its own parts.
 */
export function tiles(pieces) {
  const all = [];
  let topic, text;
  const close = () => {
    if (text) topic.push(`<div class=c>\n${text.join('\n')}\n</div>`);
    text = undefined;
  };
  for (const { html, alone, first, whole } of pieces) {
    if (!html) continue;
    if (first || whole || !topic) {
      close();
      all.push((topic = []));
    }
    if (whole) {
      all[all.length - 1] = html;
      topic = undefined;
    } else if (alone) {
      close();
      topic.push(html);
    } else (text ??= []).push(html);
  }
  close();
  return all.map(part => (typeof part === 'string' ? part : `<section class="t topic">\n${part.join('\n')}\n</section>`)).join('\n');
}

/** What doesn't stand among the text. */
const OWN_TILE = new Set(['code', 'table', 'members', 'quote', 'files', 'preview']);

/** The same blocks as Markdown, for programs that read. `link(href)` gives the address of a link. */
export function markdown(blocks, context) {
  const line = inlines => inlines.map(item).join('');
  const safe = text => text.replace(/([\\`*[\]<])/g, '\\$1').replace(/(^|\s)_|_(?=\s|$)/g, match => match.replace('_', '\\_'));
  const fence = text => (text.includes('`') ? ['`` ', ' ``'] : ['`', '`']);
  const item = i => {
    switch (i.type) {
      case 'text': return safe(i.text);
      case 'code': return fence(i.text).join(i.text);
      case 'strong': return `**${line(i.children)}**`;
      case 'em': return `*${line(i.children)}*`;
      case 'break': return '  \n';
      case 'image': return '';
      case 'link': return `[${line(i.children)}](${context.link(i.href)})`;
    }
    throw new Error(`no Markdown for ${i.type}`);
  };
  const row = cells => `| ${cells.map(c => line(c).replace(/\|/g, '\\|')).join(' | ')} |`;
  const block = b => {
    switch (b.type) {
      case 'heading': return `${'#'.repeat(b.level)} ${line(b.inline)}`;
      case 'paragraph': return line(b.inline);
      case 'code': {
        const marks = /^```/m.test(b.text) ? '````' : '```';
        return `${marks}${[b.language, b.info].filter(Boolean).join(' ')}\n${b.text}\n${marks}`;
      }
      case 'rule': return '---';
      case 'image': return '';
      case 'quote': return all(b.blocks).replace(/^/gm, '> ').replace(/^> $/gm, '>');
      case 'list':
        return b.items
          .map((blocks, n) => {
            const mark = b.ordered ? `${b.start + n}. ` : '- ';
            return mark + blocks.map(block).filter(Boolean).join(b.tight ? '\n' : '\n\n').replace(/\n(?=[^\n])/g, `\n${' '.repeat(mark.length)}`);
          })
          .join(b.tight ? '\n' : '\n\n');
      case 'table': return [row(b.head), `| ${b.align.map(a => ({ center: ':-:', end: '--:' })[a] ?? '---').join(' | ')} |`, ...b.rows.map(row)].join('\n');
      case 'members': return b.items.map(m => `- ${fence(m.code).join(m.code.replace(/\s*\n\s*/g, ' '))}${m.docs?.length ? `: ${line(m.docs)}` : ''}`).join('\n');
      case 'shots': case 'preview': return '';
      case 'icons': return b.list.map(i => `- \`.${i.name}\`${i.words && `: ${i.words}`}`).join('\n');
      case 'packages': return block(table(b.list));
      case 'files': return b.files.map(f => `- ${f.path ? `[\`${f.name}\`](${context.link(`/${f.path}`)})` : `\`${f.name}\``}, ${f.lines} lines`).join('\n');
      case 'html': return b.markdown ?? '';
    }
    throw new Error(`no Markdown for ${b.type}`);
  };
  const all = blocks => blocks.map(block).filter(Boolean).join('\n\n');
  return all(blocks);
}

/** The parts of a page for the search: `[{ id, title, text }]`. The first part is what stands before the first heading. */
export function parts(blocks) {
  const out = [{ id: '', title: '', text: '' }];
  const add = text => text && (out.at(-1).text += (out.at(-1).text ? ' ' : '') + text.replace(/\s+/g, ' ').trim());
  const block = b => {
    if (b.type === 'heading') out.push({ id: b.id, title: plain(b.inline), text: '' });
    else if (b.type === 'paragraph') add(plain(b.inline));
    else if (b.type === 'quote') b.blocks.forEach(block);
    else if (b.type === 'list') b.items.forEach(i => i.forEach(block));
    else if (b.type === 'table') [b.head, ...b.rows].forEach(r => r.forEach(c => add(plain(c))));
    else if (b.type === 'members') b.items.forEach(m => add(`${m.code} ${plain(m.docs ?? [])}`));
    else if (b.type === 'html') add(b.text ?? '');
  };
  blocks.forEach(block);
  return out;
}
