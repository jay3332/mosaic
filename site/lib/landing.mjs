// The first page: what Mosaic is and how to get it, and then one topic in each `section`. Its programs are the files
// in `site/programs`, and what the command says about one of them is asked for while building.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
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

  const answer = spawnSync(command, ['check', 'save.mos'], { cwd: folder, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } }).stdout.trimEnd();
  if (!answer.includes('error[syntax.handler]')) throw new Error(`\`mosaic check\` says something else about site/programs/save.mos:\n${answer}`);
  const message = answer.split('\n\n')[0].split('\n').map(text => {
    const marked = /^((?:error|warning)\[[\w.]+\])(.*)$/.exec(text) ?? /^(\s*\|\s*)(\^+)(.*)$/.exec(text);
    if (/^(maybe|fix):|^\d+ [+]/.test(text)) return line(`<i class=good>${escape(text)}</i>`, 2);
    if (/^\s*\|/.test(text)) return line(escape(marked[1]) + `<i class=bad>${marked[2]}</i>` + escape(marked[3]), 0);
    return line(marked ? `<i class=bad>${escape(marked[1])}</i>${escape(marked[2])}` : escape(text), 2);
  });

  const count = readFileSync(join(root, 'examples/dashboard.mos'), 'utf8').trimEnd().split('\n').length;

  const go = (path, words, quiet = '') => `<a class="go${quiet}" href="${href(path)}">${words}</a>`;
  const [unix, windows] = INSTALL.map(command => `<figure class=code><pre>${escape(command)}</pre></figure>`);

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
<pre class=answer>${message.join('')}</pre>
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
