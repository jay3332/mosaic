// The first page. Each `section` is one topic with a ground of its own, and nothing inside of it is divided. Its programs are the files
// in `site/programs`, and what the command says about one of them is asked for while building.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { escape, lines } from './highlight.mjs';
import { strip } from './pieces.mjs';
import { looks, same } from './pictures.mjs';

const POSTER = ['web, macos, windows,', 'linux, ios, android,', 'terminal'];

export function landing({ root, command, repository, highlight, href, picture }) {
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
  const promise = colored.slice(promised, -1).map(html => html.replace(/^ {2}/, ''));

  const answer = spawnSync(command, ['check', 'save.mos'], { cwd: folder, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } }).stdout.trimEnd();
  if (!answer.includes('error[syntax.handler]')) throw new Error(`\`mosaic check\` says something else about site/programs/save.mos:\n${answer}`);
  const message = answer.split('\n\n')[0].split('\n').map(text => {
    const marked = /^((?:error|warning)\[[\w.]+\])(.*)$/.exec(text) ?? /^(\s*\|\s*)(\^+)(.*)$/.exec(text);
    if (/^(maybe|fix):|^\d+ [+]/.test(text)) return line(`<i class=good>${escape(text)}</i>`, 2);
    if (/^\s*\|/.test(text)) return line(escape(marked[1]) + `<i class=bad>${marked[2]}</i>` + escape(marked[3]), 0);
    return line(marked ? `<i class=bad>${escape(marked[1])}</i>${escape(marked[2])}` : escape(text), 2);
  });

  const themed = readFileSync(join(root, 'site/previews/src/base.mos'), 'utf8');
  const themes = /^\/\/! themes (.*)$/m.exec(themed)[1].split(' ');
  const orchard = /^(?:export )?theme Orchard: Base \{\n[^]*?^\}$/m.exec(themed)[0].replace('export ', '').split('\n');
  const count = readFileSync(join(root, 'examples/dashboard.mos'), 'utf8').trimEnd().split('\n').length;

  const corner = `<svg class="corner" viewBox="0 .24 2 2.76" preserveAspectRatio="xMidYMax slice" aria-hidden=true><path class=green d="M-1-1l2 2v1l-2-2z"/><path class=cyan d="M3-1L1 1v1l2-2zM-1 0l2 2v1l-2-2z"/><path class=indigo d="M3 0L1 2v1l2-2z"/><path class=joint d="M-1-1l2 2 2-2M-1 0l2 2 2-2M-1 1l2 2 2-2M1 1v2"/></svg>`;
  const go = (path, words, quiet = '') => `<a class="go${quiet}" href="${href(path)}">${words}</a>`;

  return `<main id=the-text>
<section class="t hero">
<h1><span class="word w1">A language</span> <span class="word w2">for user</span> <span class="word w3">interfaces</span></h1>
${corner}
<div class=says>
<p class=say>One program for the web, desktop, phones and terminals.</p>
<p class=acts>${go('guide/', 'Read the guide')}${go('play/', 'Try it in your browser', ' quiet')}${go('tutorials/', 'Build something small', ' quiet')}</p>
</div>
${strip()}
</section>
<section class="ink program">
<div class=says><h2>This is all of it.</h2>
<p>What goes in and what comes out stands at the top, and below it what it looks like. No style sheet changes it from elsewhere. Space and colors come from a theme that knows light and dark.</p></div>
<pre>${code(row)}</pre>
<figure>${picture('one-row', 'A white row with a round picture with initials, a long name, and a blue button that says Invite')}<figcaption>A picture of it, painted by Mosaic</figcaption></figure>
</section>
<section class="in promise">
<div class=says><h2>And this is a promise.</h2>
<p>Nothing sticks out of the row, at any width from 320 to 7680 pixels, for every name there is. The compiler proves it, or shows you a name for which it isn’t true. This part of it is being tested.</p></div>
<pre>${code(promise)}</pre>
<figure>${picture('row', 'The same row 480, 400 and 320 pixels wide. In the first the name is whole, in the others it ends in three dots.')}<figcaption>480, 400 and 320 pixels wide</figcaption></figure>
</section>
<section class="t mistakes">
<div class=says><h2>Mistakes come with their fix.</h2>
<p>Habits from other languages are recognized and translated. What is certain, <code>mosaic&nbsp;fix</code> changes by itself.</p></div>
<pre class=big><del>onClick: save</del>
<ins>on click =&gt; save()</ins></pre>
<pre class=answer>${message.join('')}</pre>
</section>
<section class="cy targets">
<h2>Written once.</h2>
<pre class=poster>targets {
${POSTER.map(text => `  ${text}`).join('\n')}
}</pre>
<div class=says>
<p>These are pictures of one program with ${count} lines, in a window, on a phone and in a terminal. How alike it looks is your choice: <code>.native</code> follows each system, <code>.balanced</code> keeps your look, and <code>.exact</code> keeps every pixel.</p>
<p class=acts>${go('examples/dashboard', 'Read this program')}</p></div>
<figure class=window>${picture('shots/dashboard', 'A dashboard with a side bar, three numbers with small curves, a chart of the revenue in two years, a ring with the seats of each plan, and the beginning of a table', 1.25)}</figure>
<figure class=phone>${picture('shots/dashboard-phone', 'The same dashboard on a phone: the side bar has become a button, and everything stands below each other', 1.25)}</figure>
<figure class=terminal>${same(join(root, 'site/files'), 'terminal', 'The same dashboard in a terminal: the numbers stand in frames made of lines, and the curves are made of dots', href)}</figure>
</section>
<section class="t themes">
<div class=says><h2>Another look is one line.</h2>
<p>Colors, corners and room follow from a few numbers, in light and in dark. <a href="${href('reference/Base')}">What a theme can say</a></p></div>
<pre class=answer>${code(color(orchard))}</pre>
<div class=four>${looks(join(root, 'site/files'), 'base', themes, 'The same program', href)}</div>
</section>
<section class="ink today" id=today>
<div class=says><h2>It runs today.</h2>
<p>Change the program while it runs, and it goes on where it was: in a window, in a browser or in a terminal. This is for Linux and macOS, and for Windows it is in <a href="${repository}">the repository</a>.</p>
<p class=acts>${go('status', 'What works and what doesn’t', ' quiet')}</p></div>
<pre>${['curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh', 'mosaic new garden --template app', 'mosaic run garden'].map(text => line(text, 2)).join('')}</pre>
</section>
<section class="t doors" aria-label="How to go on">
${go('guide/', 'Read the guide')}${go('examples/', 'See real programs', ' quiet')}${go('agents/', 'Teach your coding agent', ' quiet')}
</section>
</main>`;
}
