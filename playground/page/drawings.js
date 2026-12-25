// The pictures of all icons. They are many, so the page loads them when somebody looks at the first one.

import { make } from './dom.js';

/** @type {Promise<Record<string, string>> | undefined} */
let all;

/** The picture of an icon of the library, such as `arrow_up`. @param {string} name @returns {Promise<SVGElement | undefined>} */
export const drawing = async name => {
  all ??= import('../made/drawings.js').then(({ drawings }) => drawings, () => {
    all = undefined;
    return {};
  });
  const drawings = await all;
  if (!Object.hasOwn(drawings, name)) return;
  const [svg, path] = ['svg', 'path'].map(name => document.createElementNS('http://www.w3.org/2000/svg', name));
  path.setAttribute('d', drawings[name]);
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', 'picture drawing');
  svg.ariaHidden = 'true';
  svg.append(path);
  return /** @type {SVGElement} */ (svg);
};
/** The same for a card, which doesn't wait for it: the picture comes into its place, and nothing moves. @param {string} name @returns {HTMLElement} */
export const placeOfDrawing = name => {
  const place = make('p.drawn');
  drawing(name).then(svg => svg ? place.append(svg) : place.remove());
  return place;
};

/** The icon of the library that documentation is about. @param {string} text */
export const iconIn = text => /^```\w*\nconst (\w+): IconData = [^]*\n\*In `IconData`\*$/.exec(text.trim())?.[1];
/** The compiler of this page has no drawings, and an empty one would only be a riddle. @param {string} text */
export const withoutDrawing = text => text.replace(/^(const \w+: IconData = )IconData\(.*\)$/m, '$1…');
