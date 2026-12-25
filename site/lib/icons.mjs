// The icons of the library, from the file that `tools/icons.py` makes.

import { attribute } from './highlight.mjs';

/** Name, words and path of each icon. */
export function icons(source) {
  // One that is mirrored where people read from right to left can take several lines.
  const list = [...source.matchAll(/(?:^ {2}\/\/\/ (.*)\n)?^ {2}const (\w+): IconData =\s+IconData\(\s*"[\w-]+",\s*path: "([^"]*)"(?:,\s*mirrored: true,?\s*)?\)$/gm)].map(([, words = '', name, path]) => ({ name, words, path }));
  const count = source.match(/^ {2}const /gm).length;
  if (list.length !== count) throw new Error(`std/icons has ${count} icons, and ${count - list.length} of them are written in a way that site/lib/icons.mjs doesn't know`);
  return list;
}

/** One file with all of them, so that a page of names stays small. */
export const sprite = list => `<svg xmlns="http://www.w3.org/2000/svg">${list.map(i => `<path id="${i.name}" d="${attribute(i.path)}"/>`).join('')}</svg>`;

/** Long names may break behind an underscore. What the icons mean is in the Markdown of the page, where `icons.js` looks for it. */
export const grid = (list, address) =>
  `<ul class=icons>\n${list.map(i => `<li><svg viewBox="0 0 24 24"><use href="${address}#${i.name}"/></svg><code>${i.name.replaceAll('_', '_<wbr>')}</code></li>`).join('\n')}\n</ul>`;
