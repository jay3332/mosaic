// Documentation, which is written in Markdown, as elements of the page. Only what documentation of Mosaic uses, and whatever is in it, nothing of it is ever HTML.
import { color } from './colors.js';
import { make } from './dom.js';

/** Code in its colors. @param {string} text @returns {(string | HTMLElement)[]} */
export const colored = text => {
  const nodes = [];
  let at = 0;
  for (const { kind, from, to } of color(text)) {
    if (from > at) nodes.push(text.slice(at, from));
    nodes.push(kind ? make('span', { className: kind }, text.slice(from, to)) : text.slice(from, to));
    at = to;
  }
  return [...nodes, text.slice(at)];
};

/** What pictures of icons and colors are made of. */
const PARTS = new Set(['svg', 'g', 'path', 'rect', 'circle', 'ellipse', 'line', 'polyline', 'polygon']);
const LOOKS = /^(viewBox|width|height|d|x|y|r|rx|ry|cx|cy|x1|x2|y1|y2|points|transform|fill|fill-opacity|stroke|stroke-opacity|stroke-width|stroke-linecap|stroke-linejoin|opacity)$/;

/**
 * A picture that the server has put into the text itself. It becomes a part of the page and no `img`, so it can have the colors of the page, and the page can go on
 * forbidding all other pictures.
 * @param {string} address
 */
export const picture = address => {
  const [, encoded] = /^data:image\/svg\+xml;base64,([\w+/=]+)$/.exec(address) ?? [];
  if (!encoded) return;
  let root;
  try {
    root = new DOMParser().parseFromString(atob(encoded), 'image/svg+xml').documentElement;
  } catch {
    return;
  }
  /** @param {Element} from @returns {SVGElement | undefined} */
  const copy = from => {
    if (!PARTS.has(from.localName)) return;
    const to = document.createElementNS('http://www.w3.org/2000/svg', from.localName);
    for (const { name, value } of from.attributes) if (LOOKS.test(name) && !/url|:/i.test(value)) to.setAttribute(name, value);
    for (const child of from.children) to.append(copy(child) ?? '');
    return to;
  };
  if (root.localName !== 'svg') return;
  const made = copy(root);
  made?.setAttribute('class', 'picture');
  if (made) made.ariaHidden = 'true';
  return made;
};

/** What is in one line: code, a picture, an address, and words that are said louder. @param {string} text @returns {(string | Node)[]} */
const inline = text => {
  const nodes = [], pattern = /(`+)(.+?)\1(?!`)|!\[([^\]]*)\]\(([^)\s]*)\)|\[([^\]]+)\]\(([^)\s]+)\)|\*\*(.+?)\*\*|\*([^\s*](?:.*?[^\s*])?)\*|\\([!-/:-@[-`{-~])/g;
  let at = 0;
  for (const match of text.matchAll(pattern)) {
    const [all, , code, name, address, words, to, strong, soft, sign] = match;
    nodes.push(text.slice(at, match.index));
    at = match.index + all.length;
    if (code) nodes.push(make('code', {}, colored(code)));
    else if (address !== undefined) nodes.push(picture(address) ?? name);
    else if (words) nodes.push(/^https:\/\//.test(to) ? make('a', { href: to, target: '_blank', rel: 'noopener' }, inline(words)) : make('span', {}, inline(words)));
    else if (strong) nodes.push(make('strong', {}, inline(strong)));
    else if (soft) nodes.push(make('em', {}, inline(soft)));
    else nodes.push(sign);
  }
  return [...nodes, text.slice(at)].filter(node => node !== '');
};

/** @param {string} text @returns {HTMLElement[]} */
export const written = text => {
  const blocks = [], lines = text.replaceAll('\r\n', '\n').split('\n');
  for (let i = 0; i < lines.length;) {
    const line = lines[i], [, fence] = /^\s*(`{3,}|~{3,})/.exec(line) ?? [];
    if (!line.trim()) i++;
    else if (fence) {
      const from = ++i;
      while (i < lines.length && !lines[i].trim().startsWith(fence)) i++;
      blocks.push(make('pre', {}, colored(lines.slice(from, i++).join('\n'))));
    } else if (/^#{1,6} /.test(line)) blocks.push(make('h4', {}, inline(lines[i++].replace(/^#+ /, ''))));
    else if (/^\s*([-*]|\d+[.)]) /.test(line)) {
      const items = /** @type {string[]} */ ([]), isOrdered = /^\s*\d/.test(line);
      for (; i < lines.length && lines[i].trim(); i++) {
        const [, item] = /^\s*(?:[-*]|\d+[.)]) (.*)/.exec(lines[i]) ?? [];
        if (item === undefined) items[items.length - 1] += ` ${lines[i].trim()}`;
        else items.push(item);
      }
      blocks.push(make(isOrdered ? 'ol' : 'ul', {}, items.map(item => make('li', {}, inline(item)))));
    } else {
      const from = i;
      while (i < lines.length && lines[i].trim() && !/^\s*(`{3}|~{3}|[-*] )|^#{1,6} /.test(lines[i])) i++;
      blocks.push(make('p', {}, inline(lines.slice(from, i).join(' '))));
    }
  }
  return blocks;
};

/** What the protocol has for documentation: a text, or an object with one. @param {any} from @returns {string} */
export const textIn = from => typeof from === 'string' ? from : Array.isArray(from) ? from.map(textIn).join('\n\n') : from?.value ?? '';
