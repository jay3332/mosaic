// Pictures that Mosaic has painted, in light and dark. The browser loads only the one that it shows.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { escape } from './highlight.mjs';

/** Reads how large a picture is, so that nothing moves when it arrives. The files are WebP without loss. */
function size(data, name) {
  if (data.toString('latin1', 12, 16) !== 'VP8L') throw new Error(`${name} has to be WebP without loss, so that letters stay sharp`);
  const bits = data.readUInt32LE(21);
  return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
}

/** `<img>` for `site/files/<name>.webp` and `<name>-dark.webp`, which have two pixels for each pixel of the page. */
export function picture(folder, name, text, address, eager = false) {
  return ['', '-dark'].map((theme, i) => {
    const file = `${name}${theme}.webp`;
    if (!existsSync(join(folder, file))) throw new Error(`site/files/${file} is missing`);
    const [width, height] = size(readFileSync(join(folder, file)), file);
    return `<img class=${i ? 'night' : 'day'} src="${address(file)}" width=${width / 2} height=${height / 2}${eager ? '' : ' loading=lazy'} alt="${escape(text)}">`;
  }).join('');
}
