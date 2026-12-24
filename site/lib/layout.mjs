// The frame around the content of each page. How it looks is in `style.css`.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { attribute, escape } from './highlight.mjs';
import { inlines, plain } from './markdown.mjs';

/** The parts of the site, in the order of the bar at the top. The specification is part of the reference there. */
const BAR = [['guide/', 'Guide'], ['reference/', 'Reference'], ['examples/', 'Examples'], ['agents/', 'Agents']];

export function layout({ site, root, address, repository, assets, commit }) {
  const logo = readFileSync(join(root, 'branding/logo.svg'), 'utf8').replace(/<\?xml[^]*?\?>|<!--[^]*?-->/g, '').replace(/>\s+</g, '><').trim();
  const mark = logo.replace('<svg', '<svg class=mark aria-hidden=true').replace(/<title>[^]*?<\/title>/, '');
  const words = source => inlines(source).map(i => (i.type === 'code' ? `<code>${escape(i.text)}</code>` : escape(plain([i])))).join('');

  /** Everything around `<main>`. */
  const frame = (page, body, { href, title, landing }) => `<!doctype html>
<html lang=en>
<head>
<meta charset=utf-8>
<title>${escape(title)}</title>
<meta name=viewport content="width=device-width,initial-scale=1">
<meta name=description content="${attribute(page.description)}">
<meta name=color-scheme content="light dark">
${page.path === undefined ? `<base href="${address}">\n<meta name=robots content=noindex>` : `<link rel=canonical href="${address}${page.path}">
<meta property=og:title content="${attribute(page.title)}">
<meta property=og:description content="${attribute(page.description)}">
<meta property=og:image content="${address}card.png">
<meta property=og:type content=${page.path ? 'article' : 'website'}>`}
<link rel=icon href="${href('icon.svg')}" type=image/svg+xml>${landing ? '' : `\n<link rel=alternate type=text/markdown href="${href(`${page.path?.replace(/\/$/, '')}.md`)}">`}
${readFonts().map(f => `<link rel=preload href="${href(`fonts/${f}`)}" as=font type=font/woff2 crossorigin>`).join('\n')}
<script>try{document.documentElement.dataset.theme=localStorage.theme||''}catch{}</script>
${landing ? `<style>${assets['style.css'].data.replaceAll('url(fonts/', `url(${href('fonts/')}`)}${assets['landing.css'].data}</style>` : `<link rel=stylesheet href="${href(assets['style.css'].address)}">`}
<script src="${href(assets['script.js'].address)}" data-root="${href('') || './'}" defer></script>
<script type=speculationrules>{"prefetch":[{"where":{"href_matches":"/*"},"eagerness":"moderate"}]}</script>
</head>
<body class=${landing ? 'landing' : 'document'}>
<a class=skip href="#the-text">Skip to the content</a>
<header class=top>
<a class=brand href="${href('')}">${mark}<span>Mosaic</span></a>
<nav class=bar aria-label=Mosaic>
${BAR.map(([path, name]) => `<a href="${href(path)}"${within(page, path) ? ' aria-current=true' : ''}>${name}</a>`).join('\n')}
<a href="${repository}">GitHub</a>
</nav>
<div class=tools></div>
</header>
${body}
</body>
</html>
`;

  const within = (page, path) => page.path?.startsWith(path) || (path === 'reference/' && page.path?.startsWith('spec/')) || (path === 'guide/' && page.path?.startsWith('tutorials/'));

  const fonts = [...readFileSync(join(root, 'site/style.css'), 'utf8').matchAll(/url\(fonts\/([\w-]+\.woff2)\)[^;]*;[^}]*\/\* preload \*\//g)].map(m => m[1]);
  function readFonts() {
    return fonts;
  }

  /** The pages beside the one that is open. Only its own group is open, when there are many. */
  const side = (page, href) => {
    const { section } = page;
    if (!section) return '';
    const many = section.groups.length > 6;
    const item = p => `<li><a href="${href(p.path)}"${p === page || p === page.up ? ` aria-current=${p === page ? 'page' : 'true'}` : ''}>${p.code ? `<code>${escape(p.title)}</code>` : escape(p.title)}</a></li>`;
    return `<nav class=side id=the-pages popover aria-label="${section.title}">
${section.groups
  .map(group => {
    const list = `<ul${group.pages[0]?.number ? ' class=numbered' : ''}>${group.pages.map(item).join('')}</ul>`;
    if (!group.title) return list;
    const open = group.pages.includes(page) || group.pages.includes(page.up);
    return many ? `<details${open ? ' open' : ''} name=side><summary>${escape(group.title)}</summary>${list}</details>` : `<h2>${escape(group.title)}</h2>${list}`;
  })
  .join('\n')}
</nav>`;
  };

  const contents = page => {
    const list = page.headings
      ? page.headings.filter(h => h.level === 2).map(h => ({ id: h.id, inline: [{ type: 'text', text: h.text }] }))
      : page.blocks.filter(b => b.type === 'heading' && b.level === 2);
    if (list.length < 2) return '';
    return `<nav class=contents aria-labelledby=the-parts><h2 id=the-parts>On this page</h2><ul>${list.map(b => `<li><a href="#${attribute(b.id)}">${b.inline.map(i => (i.type === 'code' ? `<code>${escape(i.text)}</code>` : escape(plain([i])))).join('')}</a></li>`).join('')}</ul></nav>`;
  };

  const turn = (page, href) => {
    const one = (p, rel, name) => (p ? `<a rel=${rel} href="${href(p.path)}"><small>${name}</small> <span>${escape(p.title)}</span></a>` : '<span></span>');
    return page.before || page.after ? `<nav class=turn aria-label="Before and after">${one(page.before, 'prev', 'Before')}${one(page.after, 'next', 'Next')}</nav>` : '';
  };

  const foot = (page, href) => {
    const source = page.source ?? page.declared;
    const markdown = page.path !== undefined && page.path !== '' ? `<a href="${href(`${page.path.replace(/\/$/, '')}.md`)}">This page as Markdown</a>` : '';
    return `<footer class=foot>
<p>${source ? `<a href="${repository}/blob/main/${source}">Its source</a>` : ''}${markdown}</p>
<p><a href="${href('status')}">Where things stand</a><a href="${href('spec/')}">Specification</a><a href="${repository}/blob/main/LICENSE">MIT license</a></p>
</footer>`;
  };

  /** Lists of pages with a sentence about each, on the first page of a section. */
  const lists = (page, href) =>
    page.section.groups
      .filter(g => g.title)
      .map(g => `<section class=group><h2 id="${attribute(anchor(g.title))}">${escape(g.title)}</h2><ul class=pages>${g.pages.map(p => `<li><a href="${href(p.path)}">${p.code ? `<code>${escape(p.title)}</code>` : escape(p.title)}</a> <span>${words(p.summary ?? p.description)}</span></li>`).join('\n')}</ul></section>`)
      .join('\n');
  const anchor = title => title.toLowerCase().replace(/[^a-z]+/g, '-');

  const page = (page, content, { href }) => {
    if (page.kind === 'landing') return frame(page, page.body({ href, mark, logo }), { href, title: page.title, landing: true });
    const first = page.section?.groups[0].pages[0] === page;
    const kicker = page.number && page.path.startsWith('guide/') ? `Chapter ${page.number}` : page.kindName ?? (page.kind === 'program' ? count(page) : page.kind ?? (page.severity ? page.severity : first ? '' : (page.section?.groups.find(g => g.pages.includes(page))?.title ?? '')));
    const lead = page.lead ? `<p class=lead>${words(page.lead)}</p>` : '';
    const main = `<div class=frame>
${side(page, href)}
<main id=the-text>
<article${page.kind === 'program' ? ' class=program' : ''}>
<header>${kicker ? `<p class=kicker>${escape(kicker)}</p>` : ''}<h1${page.anchor ? ` id="${page.anchor}"` : ''}>${page.code ? `<code>${escape(page.title)}</code>` : escape(page.title)}</h1>${lead}</header>
${content}
${first && page.path !== 'guide/' ? lists(page, href) : ''}
</article>
${turn(page, href)}
${foot(page, href)}
</main>
${contents(page)}
</div>`;
    return frame(page, main, { href, title: page.path === 'guide/' ? 'The guide · Mosaic' : `${page.title} · Mosaic` });
  };

  const count = page => `${page.lines.toLocaleString('en')} lines${page.files.length > 1 ? ` in ${page.files.length} files` : ''}`;

  page.missing = () => {
    const href = (path, hash = '') => path + (hash && `#${hash}`);
    const body = `<div class=frame><main id=the-text><article><header><p class=kicker>404</p><h1>There is nothing here</h1></header><p>The address has a mistake, or the page has moved. The <a href="guide/">guide</a>, the <a href="reference/">reference</a> and the <a href="examples/">examples</a> are still where they were.</p></article></main></div>`;
    return frame({ title: 'Not found', description: 'There is nothing at this address.' }, body, { href, title: 'Not found · Mosaic', landing: false }).replace(/<link rel=alternate[^>]*>\n/, '');
  };

  /** `llms.txt`: what is here, for programs that read. */
  page.list = markdown => {
    const line = p => `- [${p.code ? `\`${p.title}\`` : p.title}](${markdown(p.path)}): ${p.summary || p.description}`;
    const groups = site.sections.flatMap(s => s.groups.filter(g => g.title || g.pages.length).map(g => `## ${s.title}${g.title ? `: ${g.title}` : ''}\n\n${g.pages.map(line).join('\n')}`));
    return `# Mosaic

> A language for user interfaces. One program for the web, desktop, phones and terminals. It is being written: its command checks, corrects and formats programs, but can't run them yet.

Each address below is Markdown. Without \`.md\` it is the same page for people. If you write Mosaic, begin with the skill \`mosaic\`, and ask the command: \`mosaic docs <words>\`, \`mosaic explain <code>\`, \`mosaic check --json\`.

${groups.join('\n\n')}
`;
  };
  return page;
}
