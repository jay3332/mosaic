// What the search looks through. The page loads it when somebody begins to search, and the script does the rest without a server.

import { place } from './packages.mjs';
import { parts } from './render.mjs';

/**
 * `{ sections: [title], pages: [[path, title, section, parts]] }`, where each part is `[id, title, text]`. What a page is about stands in the
 * first part. Texts are there in full, except for programs, which would make it ten times as large.
 */
export function searchIndex(site) {
  const sections = [];
  const number = title => (sections.includes(title) ? sections.indexOf(title) : sections.push(title) - 1);
  const pages = [];
  for (const page of site.pages.values()) {
    // The files of a large program are found through its first page.
    if (page.kind === 'landing' || page.quiet) continue;
    const inside = page.search ?? parts(page.blocks);
    if (page.kind === 'program') inside.forEach(p => (p.text = p.text.slice(0, 300)));
    if (page.lead) inside[0].text = `${page.lead} ${inside[0].text}`;
    pages.push([page.path, page.title, number(page.severity ? 'Messages' : (page.section?.title ?? '')), inside.filter(p => p.id || p.text).map(p => [p.id, p.title, p.text])]);
  }
  // Each package has a place on its page, and is found by its name, what it is for and its other words.
  const list = site.pages.get('packages')?.blocks.find(b => b.type === 'packages')?.list ?? [];
  for (const one of list) pages.push([`packages#${place(one)}`, one.name, number('Packages'), [['', '', [one.about, ...one.words].join(' · ')]]]);
  return { sections, pages };
}
