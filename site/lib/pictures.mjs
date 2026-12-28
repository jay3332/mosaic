// Pictures that Mosaic has painted, in light and dark. The browser loads only the one that it shows.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { escape } from './highlight.mjs';

/** Reads how large a picture is, so that nothing moves when it arrives. The files are WebP, without loss unless they are full of noise. */
function size(data, name) {
  const kind = data.toString('latin1', 12, 16);
  if (kind === 'VP8 ') return [data.readUInt16LE(26) & 0x3fff, data.readUInt16LE(28) & 0x3fff];
  if (kind !== 'VP8L') throw new Error(`${name} has to be WebP, as \`paint.py\` writes it`);
  const bits = data.readUInt32LE(21);
  return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
}

/** `<img>` for `site/files/<name>.webp` and `<name>-dark.webp`. They have `scale` pixels for each pixel of the page. */
export function picture(folder, name, text, address, scale = 2) {
  return ['', '-dark'].map((theme, i) => {
    const file = `${name}${theme}.webp`;
    if (!existsSync(join(folder, file))) throw new Error(`site/files/${file} is missing`);
    const [width, height] = size(readFileSync(join(folder, file)), file);
    return `<img class=${i ? 'night' : 'day'} src="${address(file)}" width=${Math.round(width / scale)} height=${Math.round(height / scale)} loading=lazy alt="${escape(text)}">`;
  }).join('');
}

/** `<img>` for a picture that is the same in light and dark. */
export function same(folder, name, text, address, scale = 2) {
  const [width, height] = size(readFileSync(join(folder, `${name}.webp`)), name);
  return `<img src="${address(`${name}.webp`)}" width=${Math.round(width / scale)} height=${Math.round(height / scale)} loading=lazy alt="${escape(text)}">`;
}

/** What a component or a small program looks like. Some have a second picture for pages with more room. */
export function preview(folder, name, text, address) {
  const one = (part, size) => `<div${size}>${picture(folder, `previews/${name}${part}`, text, address)}</div>`;
  return existsSync(join(folder, `previews/${name}-wide.webp`)) ? one('', ' class=narrow') + one('-wide', ' class=wide') : one('', '');
}

/** The same program with several themes. The first one has no name in its file. */
export function looks(folder, name, looks, text, address) {
  return looks.map((look, i) => `<div class=look>${picture(folder, `previews/${name}${i ? `-${look.toLowerCase()}` : ''}`, `${text} with the theme ${look}`, address)}</div>`).join('');
}

/** A program in a large window and in one as wide as a phone. */
export function shots(folder, name, title, address) {
  const one = (part, words) => `<div class=t>${picture(folder, `shots/${name}${part}`, `${title} in a window ${words}`, address, 1.25)}</div>`;
  return `<figure class=shots>${one('', '1280 pixels wide')}${one('-phone', '390 pixels wide, like a phone')}<figcaption class=t>Painted by Mosaic’s own engine from the program below, in windows 1280 and 390 pixels wide.</figcaption></figure>`;
}
