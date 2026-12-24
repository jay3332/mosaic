// The first page. Its programs are the files in `site/programs`, what the command says about them is asked for while building, and the
// list at the end stands for the table in the README.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { escape } from './highlight.mjs';
import { laid, single } from './pieces.mjs';
import { looks } from './pictures.mjs';

const POSTER = ['web, macos, windows,', 'linux, ios, android,', 'terminal'];

export function landing({ root, command, repository, highlight, href, picture }) {
  const folder = join(root, 'site/programs');
  const program = name => readFileSync(join(folder, `${name}.mos`), 'utf8').trimEnd().split('\n');
  const color = lines => highlight(lines.join('\n'), 'mosaic').split('\n');
  /** Lines that go on under themselves where the window is too narrow for them. */
  const code = lines => lines.map(line => `<span class=l${Math.min(6, line.length - line.trimStart().length)}>${line}\n</span>`).join('');

  const invite = color(program('invite'));
  const [from, to] = ['Row(', 'spec {'].map(start => program('invite').findIndex(line => line.trim().startsWith(start)));
  const [head, body, promise] = [invite.slice(2, from - 1), invite.slice(from, to - 1), invite.slice(to)];

  const answer = spawnSync(command, ['check', 'save.mos'], { cwd: folder, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } }).stdout.trimEnd();
  if (!answer.includes('error[syntax.handler]')) throw new Error(`\`mosaic check\` says something else about site/programs/save.mos:\n${answer}`);
  const messages = answer.split('\n').map(line => {
    const marked = /^((?:error|warning)\[[\w.]+\])(.*)$/.exec(line) ?? /^(\s*\|\s*)(\^+)(.*)$/.exec(line);
    if (/^(maybe|fix):/.test(line)) return `<i class=good>${escape(line)}</i>`;
    if (/^\d+ [+]/.test(line)) return `<i class=good>${escape(line)}</i>`;
    if (/^\s*\|/.test(line)) return escape(marked[1]) + `<i class=bad>${marked[2]}</i>` + escape(marked[3]);
    return marked ? `<i class=bad>${escape(marked[1])}</i>${escape(marked[2])}` : escape(line);
  });

  const themed = readFileSync(join(root, 'site/previews/src/base.mos'), 'utf8');
  const themes = /^\/\/! themes (.*)$/m.exec(themed)[1].split(' ');
  const orchard = /^theme Orchard \{\n[^]*?^\}$/m.exec(themed)[0].split('\n');
  const lines = readFileSync(join(root, 'examples/dashboard.mos'), 'utf8').trimEnd().split('\n').length;
  const pieces = JSON.parse(readFileSync(join(root, 'site/pages/pieces.json'), 'utf8'));
  const done = pieces.filter(p => p.done).length;
  const words = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve', 'All'];

  const corner = name => `<svg class="t ${name}" viewBox="0 .24 2 2.76" preserveAspectRatio="xMidYMax slice" aria-hidden=true><path class=green d="M-1-1l2 2v1l-2-2z"/><path class=cyan d="M3-1L1 1v1l2-2zM-1 0l2 2v1l-2-2z"/><path class=indigo d="M3 0L1 2v1l2-2z"/><path class=joint d="M-1-1l2 2 2-2M-1 0l2 2 2-2M-1 1l2 2 2-2M1 1v2"/></svg>`;
  const field = (background, shape, part) => `<svg class="t p ${background}" viewBox="0 0 1 1" aria-hidden=true>${shape === 'band' ? `<path class=${part} d="M-.5-1l2 2v.5l-2-2z"/><path class=joint d="M-.5-.5l2 2M-.5-1l2 2"/>` : shape === 'corner' ? `<path class=${part} d="M-1-1l3 3h-3z"/><path class=joint d="M-1-1l3 3"/>` : ''}</svg>`;
  const same = field('', 'band', 'violet');

  return `<main id=the-text>
<section class="f hero">
<h1><span class="t word w1">A language</span> ${corner('wide')}<span class="t violet sq"></span><span class="t word w2">for user</span> <span class="t word w3">interfaces</span></h1>
${corner('slim')}
<div class="t c ends w4">
<p class=say>One program for the web, desktop, phones and terminals.</p>
<p>Today it can be checked and corrected, not yet run. <a href="#today">Where it stands</a></p>
</div>
</section>
<section class="f" aria-label="A program">
<pre class="t ink p1">${code(head)}</pre>
<div class="t c ends x1"><h2 class=say>What goes in and what comes out stands at the top.</h2>
<p>Nothing else gets in. Time, chance, files and the network are declared where they are used. That makes programs easy to test and to replay.</p></div>
<pre class="t ink p2">${code(body)}</pre>
<div class="t c ends x2"><h2 class=say>A view is what its parentheses say.</h2>
<p>No style sheet changes it from elsewhere. Space and colors come from a theme that knows light and dark.</p></div>
<pre class="t in p3">${code(promise)}</pre>
<div class="t in c x3"><h2 class=say>And this is a promise.</h2></div>
<div class="t c ends x4"><p class=claim>Nothing sticks out, and no name is cut without a sign. At every width from 320 to 7680 pixels, for every name there is.</p>
<p>The compiler proves it, or answers with an example for which it fails and a change that repairs it. This part, the prover, is being written.</p></div>
<figure class="t pic">${picture('row', 'Three rows, the first 480 pixels wide, the second 400 and the third 320. Each has a round picture with initials, a name and a blue button. In the first row the name is whole, in the others it ends in three dots.')}
<figcaption>The program above, painted by Mosaic’s own engine: one name at 480, 400 and 320 pixels. The command can’t do that for you yet.</figcaption></figure>
</section>
<section class=f aria-label="Mistakes">
<pre class="t big b1">onClick: save</pre>
<pre class="t gr big b2">on click =&gt; save()</pre>
<div class="t c ends x5"><h2 class=say>Mistakes come with their fix.</h2>
<p>Habits from other languages are recognized and translated. What is certain is called <code>fix</code>, and <code>mosaic&nbsp;fix</code> applies it. What you should look at first is called <code>maybe</code>.</p></div>
<pre class="t ink o1">${messages.join('\n')}</pre>
</section>
<section class=f aria-label="Targets">
<pre class="t cy huge">targets {
${POSTER.map(line => `  ${line}`).join('\n')}
}</pre>
<div class="t c ends x6"><h2 class=say>Written once.</h2>
<div class=ps><p>It becomes small HTML, CSS and JavaScript for browsers, native programs by way of C, and cells in a terminal.</p>
<p>What it does is defined once, by an interpreter that every compiled version is tested against.</p></div></div>
<div class="t shot wide-window">${picture('shots/dashboard', 'A dashboard with a side bar, three numbers with small curves, a chart of the revenue in two years, a ring with the seats of each plan, and the beginning of a table', 1.25)}</div>
<div class="t shot phone">${picture('shots/dashboard-phone', 'The same dashboard on a phone: the side bar has become a button, and everything stands below each other', 1.25)}</div>
<div class="t c ends x8"><p class=say>One program of ${lines} lines, in a window and on a phone.</p><p>Also painted by Mosaic’s engine. <a href="${href('examples/dashboard')}">Read the program</a></p></div>
</section>
<section class=f aria-label="Themes">
<div class="t c ends x9"><h2 class=say>Another look is one line.</h2><p>Colors, corners and room follow from a few numbers, in light and in dark. <a href="${href('reference/Base')}">What a theme can say</a></p></div>
<pre class="t ink x10">${code(color(orchard))}</pre>
${looks(join(root, 'site/files'), 'base', themes, 'The same program', href)}
</section>
<section class=f aria-label="Fidelity">
<div class="t c x7"><h2 class=say>How alike it looks is your choice.</h2></div>
${field('orchid')}${field('', 'band', 'violet')}${field('', 'corner', 'indigo')}
<div class="t c ends r3"><h3><code>.native</code></h3><p>Follows each platform: its fonts, its controls, its way of scrolling.</p></div>
${field('', 'band', 'violet lighter')}${same}${field('', 'band', 'violet darker')}
<div class="t c ends r3"><h3><code>.balanced</code></h3><p>The same look and the same layout, up to fonts and rounding. This is the default.</p></div>
${same}${same}${same}
<div class="t c ends r3"><h3><code>.exact</code></h3><p>The same down to the pixel, on the web too.</p></div>
</section>
<section class=f id=today aria-label="Where it stands">
<h2 class="t show">Programs can’t run yet.</h2>
<div class=left>
${laid(i => pieces[i].done)}
<div class="t c"><p class=say>${words[done]} of thirteen pieces are laid. The faint ones are being written or tested.</p><p><a href="${href('status')}">More about each</a></p></div>
</div>
<dl class=ledger>
${pieces.map((p, i) => `<div class=t>${single(i, p.done)}<dt>${p.name}</dt><dd>${p.says}</dd></div>`).join('\n')}
</dl>
</section>
<section class=f aria-label="How to begin">
<div class="t c y1"><h2 class=say>Begin with a check.</h2><p>You need a copy of <a href="${repository}">the repository</a> and Rust 1.90 or newer.</p></div>
<pre class="t ink y2">cargo install --path crates/mosaic_cli
mosaic new garden --template app
mosaic check garden</pre>
<a class="t in show y3" href="${href('guide/')}">Read the guide</a>
<svg class="t y4" viewBox=".24 0 2.76 2" preserveAspectRatio="xMaxYMid slice" aria-hidden=true><path class=green d="M-1 3l2-2h1l-2 2z"/><path class=cyan d="M-1-1l2 2h1l-2-2zM0 3l2-2h1l-2 2z"/><path class=indigo d="M0-1l2 2h1l-2-2z"/><path class=joint d="M-1-1l2 2-2 2M0-1l2 2-2 2M1-1l2 2-2 2M1 1h2"/></svg>
<a class="t c turn z" href="${href('tutorials/')}"><small>Tutorials</small>Build something small</a>
<a class="t c turn z" href="${href('examples/')}"><small>Examples</small>Read real programs</a>
<a class="t c turn z" href="${href('agents/')}"><small>Coding agents</small>Teach yours Mosaic</a>
</section>
</main>`;
}
