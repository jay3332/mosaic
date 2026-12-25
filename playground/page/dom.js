// Small helpers for elements. Texts always become text, never HTML.
import { icons } from '../made/icons.js';

/** @param {string} id @returns {any} */
export const get = id => document.getElementById(id);

/** @typedef {string | number | Node | false | null | undefined | any[]} Child */

/**
 * Makes an element: `make('button.small', { onclick: … }, 'Fix')`. Names with `-` and `role` are attributes, and the rest are properties.
 * @param {string} what The element and its classes.
 * @param {Record<string, any>} [props]
 * @param {...Child} children
 * @returns {any}
 */
export const make = (what, props = {}, ...children) => {
  const [name, ...classes] = what.split('.'), element = document.createElement(name);
  if (classes.length) element.className = classes.join(' ');
  if (name === 'button') element.setAttribute('type', 'button');
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined) continue;
    if (key.includes('-') || key === 'role') element.setAttribute(key, value);
    else Object.assign(element, { [key]: value });
  }
  put(element, children);
  return element;
};

/** @param {Element} element @param {Child[]} children */
const put = (element, children) => {
  for (const child of children) {
    if (Array.isArray(child)) put(element, child);
    else if (child || child === 0) element.append(typeof child === 'number' ? String(child) : child);
  }
};

/** @param {string} name */
export const icon = name => {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.dataset.icon = name;
  return draw(svg);
};
/** Fills in the picture that `data-icon` names. @param {SVGElement} svg */
const draw = svg => {
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', icons[svg.dataset.icon ?? ''] ?? '');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.ariaHidden = 'true';
  svg.replaceChildren(path);
  return svg;
};
/** @param {ParentNode} place */
export const drawIcons = place => {
  for (const svg of place.querySelectorAll('svg[data-icon]')) draw(/** @type {SVGElement} */ (svg));
};
/** Another picture in a button. @param {Element} button @param {string} name */
export const setIcon = (button, name) => {
  const svg = /** @type {SVGElement} */ (button.querySelector('svg'));
  svg.dataset.icon = name;
  draw(svg);
};

/**
 * A choice of one of a few.
 * @param {string} name @param {{ name: string, value: string, label?: string }[]} options @param {string} now @param {(value: string) => void} choose
 */
export const segments = (name, options, now, choose) => make('div.segments', { role: 'radiogroup', 'aria-label': name }, options.map(({ name: words, value, label }) => make('label', {},
  make('input', { type: 'radio', name, value, checked: value === now, 'aria-label': label ?? words, onchange: () => choose(value) }), words)));

/** Messages of the compiler have code between backticks. @param {string} text @returns {Child[]} */
export const withCode = text => text.split(/`([^`]+)`/).map((part, i) => i % 2 ? make('code', {}, part) : part);

/** The key without its look: small, and with another alphabet the letter that is on a Latin keyboard there. So shortcuts are the same everywhere. @param {KeyboardEvent} event */
export const keyOf = ({ key, code }) => /^[^\0-\u024f]$/.test(key) ? /^Key(.)$/.exec(code)?.[1].toLowerCase() ?? key : key.length === 1 ? key.toLowerCase() : key;

/** Says something to those who listen to the page. @param {string} text */
export const say = text => {
  const place = get('said');
  // The same words again are only read if they are new.
  place.textContent = '';
  setTimeout(() => place.textContent = text, 50);
};

/** @param {number} n @param {string} one @param {string} [many] */
export const count = (n, one, many = `${one}s`) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;
/** @param {number} bytes */
export const size = bytes => bytes < 1000 ? `${bytes} bytes` : `${(bytes / 1000).toFixed(bytes < 10_000 ? 1 : 0)} kB`;
