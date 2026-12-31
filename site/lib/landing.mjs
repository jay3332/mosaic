// The first page: what Mosaic is and how to get it, and then one topic in each `section`. Its programs are the files
// in `site/programs`, and what the command says about one of them is asked for while building.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { answer, features, parts } from './features.mjs';
import { escape, lines } from './highlight.mjs';
import { mark } from './pieces.mjs';
import { same } from './pictures.mjs';

/** For macOS and Linux, and for Windows. */
export const INSTALL = ['curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh', 'irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex'];

export function landing({ root, command, highlight, href, picture }) {
  const folder = join(root, 'site/programs');
  const program = name => readFileSync(join(folder, `${name}.mos`), 'utf8').trimEnd().split('\n');
  const color = rows => highlight(rows.join('\n'), 'mosaic').split('\n');
  /** Lines that go on under their own beginning where the window is too narrow for them. */
  const line = (html, indent) => `<span class=l${Math.min(6, indent)}>${html}\n</span>`;
  const code = rows => lines(rows.join('\n'));

  const invite = program('invite');
  const promised = invite.findIndex(text => text.trim() === 'spec {');
  const colored = color(invite);
  const row = [...colored.slice(0, promised - 1), colored.at(-1)];

  /** What the command says, with colors. What a line repairs or continues goes on under its own beginning. */
  const said = text => text.split('\n').map(row => {
    const { before, marked, after, kind } = parts(row);
    return line(escape(before) + (marked ? `<i class=${kind === 'right' ? 'good' : 'bad'}>${escape(marked)}</i>` : '') + escape(after), /^\s*\|/.test(row) ? 0 : 2);
  }).join('');
  const message = said(answer({ root, command }, 'check', 'save', 'syntax.handler'));

  const count = readFileSync(join(root, 'examples/dashboard.mos'), 'utf8').trimEnd().split('\n').length;

  const go = (path, words, quiet = '') => `<a class="go${quiet}" href="${href(path)}">${words}</a>`;
  const [unix, windows] = INSTALL.map(command => `<figure class=code><pre>${escape(command)}</pre></figure>`);

  const { topics, sizes, more } = features({ root, command });
  const inline = text => escape(text).replace(/`([^`]+)`/g, '<code>$1</code>');
  const link = ([words, path]) => `<a href="${/^https:/.test(path) ? path : href(path)}">${words}</a>`;
  const says = ({ title, text, link: to }) => `<div class=says><h2>${title}</h2>\n<p>${inline(text)}</p><p>${link(to)}</p></div>`;
  const listing = ({ program, answer }) => `<pre class=answer>${program ? code(color(program.split('\n'))) : said(answer)}</pre>`;
  const largest = Math.max(...sizes.bars.map(bar => bar.size));

  return `<main id=the-text>
<section class="t hero">
<div class=says>
<h1>A language for user interfaces</h1>
<p class=say>Write one program. It runs in the browser, in a window and in a terminal.</p>
<p class=acts>${go('guide/', 'Read the guide')}${go('play/', 'Try it in your browser', ' quiet')}</p>
</div>
${mark('class=sign aria-hidden=true')}
<fieldset class=get><legend>Install Mosaic 0.1.0</legend>
<input type=radio name=system id=unix checked><label for=unix>macOS and Linux</label>
<input type=radio name=system id=windows><label for=windows>Windows</label>
<div class=unix>${unix}</div>
<div class=windows>${windows}</div>
<p>${'<span class=unix>In a terminal.</span><span class=windows>In PowerShell.</span>'} No administrator needed. <a href="${href('install')}">More about installing</a></p>
</fieldset>
</section>
<section class="t program">
<div class=says><h2>What you read is what you see.</h2>
<p>A component says what goes in, what comes out and what it looks like, in one place. Space and colors come from a theme that knows light and dark.</p>
<figure>${picture('one-row', 'A white row with a round picture with initials, a long name, and a blue button that says Invite')}<figcaption>This program, painted by Mosaic</figcaption></figure></div>
<pre class=answer>${code(row)}</pre>
</section>
<section class="t targets">
<div class=says><h2>Written once.</h2>
<p>One program with ${count} lines, in a window, on a phone and in a terminal. Programs for phones are still being tried. <a href="${href('examples/dashboard')}">Read this program</a></p></div>
<figure class=window>${picture('shots/dashboard', 'A dashboard with a side bar, three numbers with small curves, a chart of the revenue in two years, a ring with the seats of each plan, and the beginning of a table', 1.25)}</figure>
<figure class=phone>${picture('shots/dashboard-phone', 'The same dashboard on a phone: the side bar has become a button, and everything stands below each other', 1.25)}</figure>
<figure class=terminal>${same(join(root, 'site/files'), 'terminal', 'The same dashboard in a terminal: the numbers stand in frames made of lines, and the curves are made of dots', href)}</figure>
</section>
<section class="t mistakes">
<div class=says><h2>Mistakes come with their fix.</h2>
<p>Habits from other languages are recognized and translated. What is certain, <code>mosaic&nbsp;fix</code> changes by itself. That helps people, and the <a href="${href('agents/')}">coding agents</a> that work with them.</p></div>
<pre class=answer>${message}</pre>
</section>
${topics.map(topic => `<section class="t feature">
${says(topic)}
<div class=shown>${topic.shown.map(listing).join('')}</div>
</section>`).join('\n')}
<section class="t feature">
${says(sizes)}
<figure class=bars><figcaption>${sizes.caption}</figcaption><ul>${sizes.bars.map(({ name, size }) => `<li><span>${name}</span><svg width="${(size / largest * 80).toFixed(1)}%" height=14 aria-hidden=true></svg><b>${size.toFixed(1)}</b></li>`).join('')}</ul></figure>
</section>
<section class="t begin">
<div class=says><h2>And there is more.</h2></div>
<ul>
${more.map(({ title, text, link: to }) => `<li><b>${title}</b><span>${inline(text)}</span><span>${link(to)}</span></li>`).join('\n')}
</ul>
</section>
<section class="t begin" id=today>
<div class=says><h2>Begin in three steps.</h2>
<p>Change the program while it runs, and it goes on where it was. Mosaic is new: <a href="${href('status')}">what works and what doesn’t</a>.</p></div>
<ol>
<li><b>Install it</b><span>One command, for <a href="${href('install')}">macOS, Linux and Windows</a>.</span></li>
<li><b>Make a program</b><code>mosaic new garden --template app</code></li>
<li><b>Run it</b><code>cd garden</code><code>mosaic run</code></li>
</ol>
<p class=acts>${go('install', 'Install Mosaic')}${go('tutorials/', 'Build something small', ' quiet')}${go('examples/', 'See real programs', ' quiet')}</p>
</section>
</main>`;
}
