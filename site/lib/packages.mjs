// The list of packages that others have made, as `mosaic search` has it. Its words come from strangers: here they are only ever text.

import { execFile } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { attribute, escape } from './highlight.mjs';

const text = value => ({ type: 'text', text: value });

/** All packages, or nothing if the list can't be read. The site is built without it then. */
export async function packages(command) {
  // A list that the computer still has from before would be older than the page says.
  const cache = await mkdtemp(join(tmpdir(), 'mosaic-packages-'));
  try {
    const { stdout } = await promisify(execFile)(command, ['search', '--json'], { env: { ...process.env, MOSAIC_CACHE: cache }, maxBuffer: 1 << 28, timeout: 300_000 });
    return known(JSON.parse(stdout).packages);
  } catch (error) {
    console.warn(`The page of packages has no list, because it can't be read: ${`${error.stdout || error.stderr || error.message}`.trim().slice(0, 500)}`);
  } finally {
    await rm(cache, { recursive: true, force: true });
  }
}

/** A list may name repositories that only some computers reach, or by `ssh`. A page leads only to `https`. */
export function known(list) {
  const good = list.filter(({ git }) => git.startsWith('https://') && URL.canParse(git) && !new URL(git).username);
  for (const one of list) if (!good.includes(one)) console.warn(`The page of packages leaves out ${one.name}, because its address doesn't begin with https:`);
  return good;
}

/** What the page says before the list. `day` is a `Date`. */
export function state(list, day) {
  if (!list) return [text('The list couldn\'t be reached when this page was made. '), { type: 'code', text: 'mosaic search' }, text(' asks for it itself.')];
  const from = `${day.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' })}`;
  return [text(list.length ? `This is the list of ${from}.` : `There are no packages in it yet. That was so on ${from}.`)];
}

const add = one => `mosaic add ${one.name}`;
const facts = one => [one.version, one.license ?? 'No license given'].filter(Boolean).join(' · ');

/** Where a package stands on the page. Its name alone could be the `id` of something else. */
export const place = one => `package-${one.name}`;

export const shelf = list => `<ul class=packages>
${list.map(one => `<li id="${attribute(place(one))}" data-words="${attribute(JSON.stringify(one.words))}"><div><p><b>${escape(one.name)}</b> <span>${escape(facts(one))}</span></p><p class=about>${escape(one.about)}</p><p><a href="${attribute(new URL(one.git).href)}" rel="nofollow noopener">${escape(one.git.slice(8))}</a></p></div><figure class=code><pre><code>${escape(add(one))}</code></pre></figure></li>`).join('\n')}
</ul>`;

/** The same as a table, for the page as Markdown and for the site in Mosaic. */
export const table = list => ({
  type: 'table',
  align: ['', '', '', ''],
  head: ['Package', 'What it is for', 'Version and license', 'Command'].map(word => [text(word)]),
  rows: list.map(one => [[{ type: 'link', href: new URL(one.git).href, children: [text(one.name)] }], [text(one.about)], [text(facts(one))], [{ type: 'code', text: add(one) }]]),
});
