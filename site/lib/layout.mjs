// The frame around the content of each page. How it looks is in `style.css`.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { attribute, escape } from './highlight.mjs';
import { inlines, plain } from './markdown.mjs';
import { picture } from './pictures.mjs';
import { mark, piece } from './pieces.mjs';

/** The parts of the site, in the order of the bar at the top. The specification is part of the reference there. The menu of a phone has
    those that are `small` too. */
const BAR = [['install', 'Install'], ['guide/', 'Guide'], ['tutorials/', 'Tutorials'], ['reference/', 'Reference'], ['examples/', 'Examples'], ['play/', 'Playground'], ['agents/', 'Agents'], ['packages', 'Packages', true], ['status', 'What works', true]];

export function layout({ site, root, command, address, repository, assets, highlight }) {
  const logo = mark();
  const words = source => inlines(source).map(i => (i.type === 'code' ? `<code>${escape(i.text)}</code>` : escape(plain([i])))).join('');
  const name = page => (page.code ? `<code>${escape(page.title)}</code>` : escape(page.title));
  const fonts = [...readFileSync(join(root, 'site/style.css'), 'utf8').matchAll(/url\((fonts\/[\w-]+\.woff2)\)[^}]*}\/\* preload \*\//g)].map(m => m[1]);

  /** Everything around the content. */
  const frame = (page, body, { href, title, landing }) => `<!doctype html>
<html lang=en>
<head>
<meta charset=utf-8>
<title>${escape(title)}</title>
<meta name=viewport content="width=device-width,initial-scale=1">
<meta name=description content="${attribute(page.description)}">
${page.path === undefined ? `<base href="${new URL(address).pathname}">\n<meta name=robots content=noindex>` : `<link rel=canonical href="${address}${page.path}">
<meta property=og:title content="${attribute(page.title)}">
<meta property=og:description content="${attribute(page.description)}">
<meta property=og:image content="${address}card.png">`}
<link rel=icon href="${href('icon.svg')}" type=image/svg+xml>
${landing || page.path === undefined ? '' : `<link rel=alternate type=text/markdown href="${href(`${page.path.replace(/\/$/, '')}.md`)}">\n`}${(landing ? fonts.slice(0, 1) : fonts).map(f => `<link rel=preload href="${href(f)}" as=font type=font/woff2 crossorigin>`).join('\n')}
<script>try{document.documentElement.dataset.theme=localStorage.theme||''}catch{}</script>
${landing ? `<style>${assets['style.css'].data}${assets['landing.css'].data}</style>` : `<link rel=stylesheet href="${href(assets['style.css'].address)}">`}${page.path?.startsWith('spec/') ? `\n<link rel=stylesheet href="${href(assets['spec.css'].address)}">` : ''}
<script src="${href(assets['script.js'].address)}" data-root="${href('') || './'}" defer></script>${page.icons ? `\n<script src="${href(assets['icons.js'].address)}" type=module></script>` : ''}${page.packages ? `\n<script src="${href(assets['packages.js'].address)}" type=module></script>` : ''}
<script type=speculationrules>{"prefetch":[{"where":{"href_matches":"/*"},"eagerness":"moderate"}]}</script>
</head>
<body class=${landing ? 'landing' : 'document'}>
<a class=skip href="#the-text">Skip to the content</a>
<header class="t top">
<a class=brand href="${href('')}">${logo}Mosaic</a>
<nav class=links id=the-menu popover aria-label=Mosaic>
<button type=button class="go quiet shuts" popovertarget=the-menu popovertargetaction=hide>Close</button>
${BAR.map(([path, name, small]) => `<a${small ? ' class=small' : ''} href="${href(path)}"${within(page, path) ? ' aria-current=true' : ''}>${name}</a>`).join('\n')}
<a class=hub href="${repository}">GitHub</a>
</nav>
<div class=tools></div><button type=button class="go quiet opens" popovertarget=the-menu>Menu</button>
</header>
${body}
<footer class="t foot">
${foot(page, href)}
</footer>
</body>
</html>
`;

  const within = (page, path) => [path, ...(path === 'reference/' ? ['spec/'] : [])].some(p => page.path?.startsWith(p));

  const foot = (page, href) => {
    const source = page.source ?? page.declared;
    const line = [
      page.path ? `<a href="${href(`${page.path.replace(/\/$/, '')}.md`)}">This page as Markdown</a>` : `<a href="${repository}/tree/main/site/src">This site in Mosaic</a>`,
      `<a href="${repository}${source ? `/blob/main/${source}` : ''}">${source ? 'Its source on GitHub' : 'GitHub'}</a>`,
      `<a href="${href('packages')}">Packages</a>`,
      `<a href="${href('status')}">What works</a>`,
      `<a href="${repository}/blob/main/LICENSE">MIT license</a>`,
    ];
    return line.join('\n');
  };

  /** The pages beside the one that is open. Only its own group is open, when there are many. */
  const side = (page, href) => {
    const section = page.section ?? page.up?.section;
    if (!section) return '';
    const many = section.groups.length > 6;
    const item = p => `<li><a href="${href(p.path) || './'}"${p === page ? ' aria-current=page' : p === page.up ? ' aria-current=true' : ''}>${p.number ? `${p.number} ` : ''}${name(p)}</a></li>`;
    const overview = p => item({ ...p, title: 'Overview' }).replace('<a ', p === page ? '<a aria-current=page ' : '<a ');
    const groups = section.groups.map(group => {
      const first = !group.title;
      const list = `<ul>${group.pages.map(p => (p.list || (first && p === group.pages[0]) ? overview(p) : item(p))).join('')}</ul>`;
      if (first) return list;
      const open = group.pages.includes(page) || group.pages.includes(page.up);
      return many ? `<details${open ? ' open' : ''}><summary>${escape(group.title)}</summary>${list}</details>` : `<h2>${escape(group.title)}</h2>${list}`;
    });
    return `<nav class="t side" id=the-pages popover aria-label="${section.title}"><div class=stay>\n${groups.join('\n')}\n</div></nav>`;
  };

  const contents = page => {
    const list = page.headings
      ? page.headings.filter(h => h.level === 2).map(h => ({ id: h.id, inline: [{ type: 'text', text: h.text }] }))
      : page.blocks.filter(b => b.type === 'heading' && b.level === 2);
    if (list.length < 2) return '<div class="t toc"></div>';
    return `<nav class="t toc" aria-labelledby=the-parts><div class=stay><h2 id=the-parts>On this page</h2><ul>${list.map(b => `<li><a href="#${attribute(b.id)}">${b.inline.map(i => (i.type === 'code' ? `<code>${escape(i.text)}</code>` : escape(plain([i])))).join('')}</a></li>`).join('')}</ul></div></nav>`;
  };

  const turn = ({ before, after }, href) => {
    const one = (p, rel, word) => (p ? `<a class="go${rel === 'prev' ? ' quiet' : ''}" rel=${rel} href="${href(p.path)}"><small>${word}</small> <span>${name(p)}</span></a>` : '');
    return before || after ? `<nav class="t turn" aria-label="${before && after ? 'Before and next' : after ? 'Next' : 'Before'}">${one(before, 'prev', 'Before')}${one(after, 'next', 'Next')}</nav>` : '';
  };

  const gallery = group => group.pages.some(p => p.shot);

  /** Lists of pages with a few words about each. The first page of a section has all of them, and the one of the tutorials its own. Where
      there are very many, the groups open when somebody presses them. */
  const lists = (groups, href, path) => {
    const many = groups.length > 6;
    const first = many ? looked_for(path, groups).map(p => `<a class="go quiet" href="${href(p.path)}">${name(p)}</a>`) : [];
    const row = g => p => `<li><a href="${href(p.path)}">${p.shot ? picture(join(root, 'site/files'), `shots/${p.shot}-card`, '', href, 2) : gallery(g) ? `<code class=peek aria-hidden=true>${highlight(p.peek, 'mosaic')}</code>` : ''}<b>${name(p)}</b><span>${words(p.summary ?? p.description)}</span></a></li>`;
    const group = g => {
      const head = g.title ? `<h2 id="${attribute(anchor(g.title))}">${escape(g.title)}</h2>` : '';
      const list = `<ul class="pages${gallery(g) ? ' gallery' : ''}">\n${g.pages.map(row(g)).join('\n')}\n</ul>`;
      return many ? `<details class=group><summary>${head}<span>${g.pages.length}</span></summary>${list}</details>` : `<section class="t group">${head}${list}</section>`;
    };
    return `${first.length ? `<section class="t topic"><div class=c><h2>Looked for most</h2><p class=chips>${first.join('')}</p></div></section>\n` : ''}${many ? '<section class="t groups">\n' : ''}${groups.map(group).join('\n')}${many ? '\n</section>' : ''}`;
  };
  const anchor = title => title.toLowerCase().replace(/[^a-z]+/g, '-');

  const page = (page, content, { href }) => {
    if (page.kind === 'landing') return frame(page, page.body({ root, command, repository, highlight, href, picture: (name, text, scale) => picture(join(root, 'site/files'), name, text, href, scale) }), { href, title: page.title, landing: true });
    const first = page.section?.groups[0].pages[0] === page;
    const word = page.kindName ?? (page.number && page.path.startsWith('guide/') ? `Chapter ${page.number}` : page.kind === 'program' ? count(page) : (page.kind ?? page.severity ?? (first || page.list ? '' : (page.section?.groups.find(g => g.pages.includes(page))?.title ?? ''))));
    const long = page.title.length > 22;
    const groups = page.list ? [{ pages: page.list }] : first && page.path !== 'guide/' ? page.section.groups.filter(g => g.title) : [];
    const pictures = groups.some(gallery);
    const main = `<div class="f book">
${side(page, href)}
<main class="page ${tone(page)}${page.kind === 'program' ? ' program' : page.section && !pictures && !page.wide ? '' : ' wide'}" id=the-text>
<div class="t title"><div class=over>${word ? `<p class=kicker>${escape(word[0].toUpperCase() + word.slice(1))}</p>` : ''}${page.section ?? page.up?.section ? `<button class="go quiet all" type=button popovertarget=the-pages>All pages</button>` : ''}</div><h1${page.anchor ? ` id="${page.anchor}"` : ''}${long ? ' class=long' : ''}>${name(page)}</h1></div>
${piece(numberOf(page))}
<article class=text>
${page.lead ? `<section class="t topic"><div class=c><p class=lead>${words(page.lead)}</p></div></section>` : ''}${content}
${lists(groups, href, page.path)}
</article>
${page.kind === 'program' || !page.section || pictures || page.wide ? '' : contents(page)}
${turn(page, href)}
</main>
</div>`;
    return frame(page, main, { href, title: page.path === 'guide/' ? 'The guide · Mosaic' : `${page.title} · Mosaic` });
  };

  /** Each section has a color of its own. */
  const TONES = { 'guide/': 'in', 'tutorials/': 'in', 'reference/': 'cy', 'spec/': 'cy', 'examples/': 'gr', 'agents/': 'or' };
  const tone = page => `tone-${TONES[/^[^/]*\//.exec(page.path ?? '')?.[0]] ?? 'ink'}`;

  const order = [...site.pages.values()];
  const numberOf = page => (page.section ? page.section.groups.flatMap(g => g.pages).indexOf(page) : order.indexOf(page)) + 1;
  const count = page => `${page.lines.toLocaleString('en')} lines${page.count > 1 ? ` in ${page.count} files` : ''}`;

  page.missing = () => {
    const href = (path, hash = '') => path + (hash && `#${hash}`);
    const body = `<div class="f book"><main class="page tone-ink wide" id=the-text><div class="t title"><p class=kicker>404</p><h1>This piece is missing</h1></div>${piece(1)}<article class=text><section class="t topic"><div class=c><p class=lead>The address has a mistake, or the page has moved. The <a href="guide/">guide</a>, the <a href="reference/">reference</a> and the <a href="examples/">examples</a> are still where they were.</p></div></section></article></main></div>`;
    return frame({ title: 'Not found', description: 'There is nothing at this address.' }, body, { href, title: 'Not found · Mosaic' });
  };

  /** `llms.txt`: what is here, for programs that read. */
  page.list = markdown => {
    const line = p => `- [${p.code ? `\`${p.title}\`` : p.title}](${markdown(p.path)}): ${p.summary || p.description}`;
    const groups = site.sections.flatMap(s => s.groups.filter(g => g.title || g.pages.length).map(g => `## ${s.title}${g.title ? `: ${g.title}` : ''}\n\n${g.pages.map(line).join('\n')}`));
    return `# Mosaic

> A language for user interfaces. One program for the web, desktop, phones and terminals. It is new: version 0.1.0 is a preview. Its command checks, corrects and formats programs, runs them in a window, a browser or a terminal, and builds them for the web, Linux, macOS and Windows.

Each address below is Markdown. Without \`.md\` it is the same page for people. If you write Mosaic, begin with the skill \`mosaic\`, and ask the command: \`mosaic docs <words>\`, \`mosaic explain <code>\`, \`mosaic check --json\`.

${groups.join('\n\n')}
`;
  };
  return page;
}

/** What is looked for most, before the groups of a section with hundreds of pages. */
const FIRST = { 'reference/': ['Button', 'Text', 'Row', 'Column', 'Box', 'Page', 'Card', 'List', 'TextField', 'Checkbox', 'Select', 'Dialog', 'Image', 'Icon', 'Color', 'string', 'Date'] };

/** These pages of a section, for which `groups` are all. */
export const looked_for = (path, groups) => (FIRST[path] ?? []).map(title => {
  const found = groups.flatMap(g => g.pages).find(p => p.title === title);
  if (!found) throw new Error(`${path} has no page ${title}, which is said to be looked for most`);
  return found;
});
